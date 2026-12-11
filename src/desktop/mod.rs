#[cfg(target_os = "macos")]
mod macos;
mod sheet;
mod style;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use eframe::egui::{self, Align, Button, Color32, Layout, RichText, Ui};
use oxyinspect::atlas::Atlas;
use oxyinspect::glb::{Profile, Report};
use oxyinspect::{Finding, Severity, mesh};
use serde::{Deserialize, Serialize};

const DEMO_SHEET: &[u8] = include_bytes!("../../assets/hover-atlas.png");
const DEMO_JSON: &[u8] = include_bytes!("../../assets/hover-atlas.json");
const DEMO_GLB: &[u8] = include_bytes!("../../assets/triangle.glb");

enum ModelReport {
    Glb(Report),
    Mesh(mesh::Report),
}

impl ModelReport {
    fn open(path: &Path, extension: &str) -> Result<Self, String> {
        match extension {
            "obj" => Ok(Self::Mesh(mesh::Report::open(path, mesh::Format::Obj)?)),
            "stl" => Ok(Self::Mesh(mesh::Report::open(path, mesh::Format::Stl)?)),
            _ => Ok(Self::Glb(Report::open(path)?)),
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Glb(_) => "GLB",
            Self::Mesh(report) => report.format.label(),
        }
    }

    fn findings(&self) -> (&[Finding], usize) {
        match self {
            Self::Glb(report) => (&report.findings, report.omitted_findings),
            Self::Mesh(report) => (&report.findings, report.omitted_findings),
        }
    }
}

enum Loaded {
    Model {
        name: String,
        report: Box<ModelReport>,
    },
    Sheet {
        name: String,
        atlas: Atlas,
        image: egui::ColorImage,
        reduced: bool,
    },
}

#[derive(Default)]
enum View {
    #[default]
    Empty,
    Model {
        name: String,
        report: Box<ModelReport>,
    },
    Sheet(Box<sheet::SheetView>),
}

const WORKSPACE_KEY: &str = "inspection-workspace";

#[derive(Deserialize, Serialize)]
#[serde(default)]
struct Workspace {
    frame_boxes: bool,
    glb_preset: Profile,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            frame_boxes: true,
            glb_preset: Profile::General,
        }
    }
}

#[derive(Default)]
pub struct Inspector {
    view: View,
    pending: Option<PathBuf>,
    job: Option<Receiver<Result<Loaded, String>>>,
    message: Option<String>,
    copied_at: Option<f64>,
    workspace: Workspace,
    #[cfg(target_os = "macos")]
    system_menu: Option<macos::SystemMenu>,
}

impl Inspector {
    pub fn new(cc: &eframe::CreationContext<'_>, paths: Vec<PathBuf>) -> Self {
        let ctx = &cc.egui_ctx;
        style::apply(ctx);
        let mut inspector = Self {
            #[cfg(target_os = "macos")]
            system_menu: macos::SystemMenu::new(ctx).ok(),
            workspace: cc
                .storage
                .and_then(|storage| storage.get_string(WORKSPACE_KEY))
                .and_then(|saved| serde_json::from_str(&saved).ok())
                .unwrap_or_default(),
            ..Self::default()
        };
        if !paths.is_empty() {
            inspector.open(ctx, paths);
        }
        inspector
    }

    fn start(
        &mut self,
        ctx: &egui::Context,
        run: impl FnOnce() -> Result<Loaded, String> + Send + 'static,
    ) {
        self.message = None;
        self.copied_at = None;
        let (send, receive) = mpsc::channel();
        let wake = ctx.clone();
        match std::thread::Builder::new()
            .name("asset-inspection".into())
            .spawn(move || {
                let _ = send.send(run());
                wake.request_repaint();
            }) {
            Ok(_) => self.job = Some(receive),
            Err(err) => self.message = Some(format!("Could not start inspection: {err}")),
        }
    }

    fn finish_job(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.job else { return };
        let result = match job.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err("Inspection ended before returning a result.".into())
            }
        };
        self.job = None;
        match result {
            Ok(Loaded::Model { name, report }) => {
                self.view = View::Model { name, report };
            }
            Ok(Loaded::Sheet {
                name,
                atlas,
                image,
                reduced,
            }) => {
                self.view = View::Sheet(Box::new(sheet::SheetView::new(
                    ctx, name, atlas, image, reduced,
                )));
            }
            Err(err) => self.message = Some(err),
        }
    }

    fn open(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        if self.job.is_some() {
            self.message = Some(
                "Wait for the current inspection to finish, then open these files again.".into(),
            );
            return;
        }
        self.message = None;
        match paths.as_slice() {
            [path] if matches!(extension(path).as_str(), "glb" | "obj" | "stl") => {
                self.pending = None;
                let path = path.clone();
                self.start(ctx, move || {
                    Ok(Loaded::Model {
                        name: file_name(&path),
                        report: Box::new(ModelReport::open(&path, &extension(&path))?),
                    })
                });
            }
            [one, two] if atlas_pair(one, two).is_some() => {
                if let Some((png, json)) = atlas_pair(one, two) {
                    self.open_sheet(ctx, png.to_path_buf(), json.to_path_buf());
                }
            }
            [path] if matches!(extension(path).as_str(), "png" | "json") => {
                let kind = extension(path);
                let counterpart = if kind == "png" { "json" } else { "png" };
                let pair = self
                    .pending
                    .as_ref()
                    .filter(|other| extension(other) == counterpart)
                    .cloned()
                    .or_else(|| {
                        let sibling = path.with_extension(counterpart);
                        sibling.is_file().then_some(sibling)
                    });
                if let Some(other) = pair {
                    if kind == "png" {
                        self.open_sheet(ctx, path.clone(), other);
                    } else {
                        self.open_sheet(ctx, other, path.clone());
                    }
                } else {
                    self.pending = Some(path.clone());
                }
            }
            _ => {
                self.message = Some(
                    "Open one GLB, OBJ, or STL, or select an atlas PNG and its JSON together."
                        .into(),
                )
            }
        }
    }

    fn open_sheet(&mut self, ctx: &egui::Context, png: PathBuf, json: PathBuf) {
        self.pending = None;
        let limit = texture_limit(ctx);
        self.start(ctx, move || {
            prep_sheet(file_name(&png), Atlas::open(&png, &json)?, limit)
        });
    }

    fn sample_sheet(&mut self, ctx: &egui::Context) {
        self.pending = None;
        let limit = texture_limit(ctx);
        self.start(ctx, move || {
            prep_sheet(
                "hover-atlas.png".into(),
                Atlas::decode(DEMO_SHEET, DEMO_JSON, Some("hover-atlas.png"))?,
                limit,
            )
        });
    }

    fn sample_model(&mut self, ctx: &egui::Context) {
        self.pending = None;
        self.start(ctx, || {
            Ok(Loaded::Model {
                name: "triangle.glb".into(),
                report: Box::new(ModelReport::Glb(Report::inspect(DEMO_GLB)?)),
            })
        });
    }

    fn choose_files(&mut self, ctx: &egui::Context) {
        if let Some(paths) = rfd::FileDialog::new()
            .set_title("Open asset")
            .add_filter(
                "Models and sprite sheets",
                &["glb", "obj", "stl", "png", "json"],
            )
            .pick_files()
        {
            self.open(ctx, paths);
        }
    }

    fn report_text(&self) -> Option<String> {
        let mut text = String::from("OxyInspect report\n");
        match &self.view {
            View::Empty => return None,
            View::Model { name, report } => {
                let profile = self.workspace.glb_preset;
                let _ = write!(text, "{name} · {}", report.label());
                if matches!(report.as_ref(), ModelReport::Glb(_)) {
                    let _ = write!(text, " · {}", profile.label());
                }
                text.push('\n');
                for (label, value) in model_metrics(report) {
                    let _ = writeln!(text, "{label}: {value}");
                }
                let _ = writeln!(text, "\nFile checks");
                let (items, omitted) = report.findings();
                write_findings(&mut text, items, omitted);
                if let ModelReport::Glb(report) = report.as_ref()
                    && profile != Profile::General
                {
                    let _ = writeln!(text, "\nWorkflow checks");
                    write_findings(&mut text, &report.profile_findings(profile), 0);
                }
            }
            View::Sheet(sheet) => {
                let _ = writeln!(text, "{} · Sprite sheet", sheet.name);
                let _ = writeln!(
                    text,
                    "{} × {} px · {} frames · {} playable tags",
                    sheet.atlas.size[0],
                    sheet.atlas.size[1],
                    sheet.atlas.frames.len(),
                    sheet.atlas.tags.len()
                );
                write_findings(
                    &mut text,
                    &sheet.atlas.findings,
                    sheet.atlas.omitted_findings,
                );
            }
        }
        Some(text)
    }

    fn reset_workspace(&mut self, ctx: &egui::Context) {
        self.workspace = Workspace::default();
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(1100.0, 760.0)));
    }

    fn has_system_menu(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.system_menu.is_some()
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }

    fn menus(&mut self, ui: &mut Ui) {
        if self.has_system_menu() {
            return;
        }
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                let open_key = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::O);
                if ui
                    .add_enabled(
                        self.job.is_none(),
                        Button::new("Open files…")
                            .shortcut_text(ui.ctx().format_shortcut(&open_key)),
                    )
                    .clicked()
                {
                    ui.close();
                    self.choose_files(ui.ctx());
                }
            });
            ui.menu_button("View", |ui| {
                if ui.button("Reset layout").clicked() {
                    ui.close();
                    self.reset_workspace(ui.ctx());
                }
            });
        });
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            style::brand(ui);
            ui.add_space(7.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("OxyInspect").size(22.0).strong());
                ui.label(
                    RichText::new("Asset preflight")
                        .color(style::MUTED)
                        .size(12.0),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(self.job.is_none(), style::primary("Open files…"))
                    .clicked()
                {
                    self.choose_files(ui.ctx());
                }
                if !matches!(self.view, View::Empty)
                    && ui.button("Copy report").clicked()
                    && let Some(text) = self.report_text()
                {
                    ui.ctx().copy_text(text);
                    self.copied_at = Some(ui.input(|input| input.time));
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_secs(2));
                }
                if !matches!(self.view, View::Empty) {
                    let copied = self
                        .copied_at
                        .is_some_and(|then| ui.input(|input| input.time) - then < 2.0);
                    ui.add_sized(
                        [52.0, 18.0],
                        egui::Label::new(
                            RichText::new(if copied { "Copied" } else { "" }).color(style::GREEN),
                        ),
                    );
                }
            });
        });
        ui.add_space(12.0);
        ui.separator();
        ui.add_space(12.0);
    }

    fn notices(&mut self, ui: &mut Ui) {
        if let Some(message) = self.message.clone() {
            style::well().show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(style::RED, message);
                    if ui.small_button("Dismiss").clicked() {
                        self.message = None;
                    }
                });
            });
            ui.add_space(8.0);
        }
        if let Some(path) = &self.pending {
            let counterpart = if extension(path) == "png" {
                "JSON metadata"
            } else {
                "atlas PNG"
            };
            let title = format!(
                "Selected {}. Choose the matching {counterpart}.",
                file_name(path)
            );
            style::well().show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(title);
                    if ui.button("Choose matching file…").clicked() {
                        self.choose_files(ui.ctx());
                    }
                    if ui.small_button("Clear").clicked() {
                        self.pending = None;
                    }
                });
            });
            ui.add_space(8.0);
        }
        if self.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading export…");
            });
            ui.add_space(8.0);
        }
    }

    fn welcome(&mut self, ui: &mut Ui) {
        style::well().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add_space(26.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Check an exported asset").size(32.0).strong());
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Drop a GLB, OBJ, or STL model, or an atlas PNG with its JSON metadata.",
                    )
                    .size(16.0)
                    .color(style::MUTED),
                );
                ui.add_space(18.0);
                ui.add_space(27.0);
            });
        });
        ui.add_space(18.0);
        ui.columns(2, |columns| {
            style::well().show(&mut columns[0], |ui| {
                ui.set_min_width(ui.available_width());
                ui.heading("Model checks");
                ui.label("Inspect model geometry in GLB, OBJ, and STL exports.");
                ui.add_space(10.0);
                if ui
                    .add_enabled(self.job.is_none(), Button::new("Open sample GLB"))
                    .clicked()
                {
                    self.sample_model(ui.ctx());
                }
            });
            style::well().show(&mut columns[1], |ui| {
                ui.set_min_width(ui.available_width());
                ui.heading("Sprite sheet preview");
                ui.label(
                    "Check frame bounds and play tagged animations from OxyPixel and OxyPack.",
                );
                ui.add_space(10.0);
                if ui
                    .add_enabled(self.job.is_none(), Button::new("Open sample atlas"))
                    .clicked()
                {
                    self.sample_sheet(ui.ctx());
                }
            });
        });
    }
}

impl eframe::App for Inspector {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if let Ok(saved) = serde_json::to_string(&self.workspace) {
            storage.set_string(WORKSPACE_KEY, saved);
        }
    }

    fn ui(&mut self, root: &mut Ui, _frame: &mut eframe::Frame) {
        self.finish_job(root.ctx());
        let dropped = root.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect::<Vec<_>>()
        });
        if !dropped.is_empty() {
            self.open(root.ctx(), dropped);
        }
        #[cfg(target_os = "macos")]
        if let Some(action) = self
            .system_menu
            .as_ref()
            .and_then(|menu| menu.poll(self.job.is_none()))
        {
            match action {
                macos::Action::Open if self.job.is_none() => self.choose_files(root.ctx()),
                macos::Action::Open => {}
                macos::Action::Reset => self.reset_workspace(root.ctx()),
            }
        }
        let open_shortcut = !self.has_system_menu()
            && root.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::O));
        if open_shortcut && self.job.is_none() {
            self.choose_files(root.ctx());
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(style::BG).inner_margin(22))
            .show(root, |ui| {
                self.menus(ui);
                self.header(ui);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.notices(ui);
                    match &mut self.view {
                        View::Empty => self.welcome(ui),
                        View::Model { name, report } => {
                            model_view(ui, name, report, &mut self.workspace.glb_preset);
                        }
                        View::Sheet(sheet) => sheet.show(ui, &mut self.workspace.frame_boxes),
                    }
                });
            });
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn atlas_pair<'a>(one: &'a Path, two: &'a Path) -> Option<(&'a Path, &'a Path)> {
    match (extension(one).as_str(), extension(two).as_str()) {
        ("png", "json") => Some((one, two)),
        ("json", "png") => Some((two, one)),
        _ => None,
    }
}

fn texture_limit(ctx: &egui::Context) -> u32 {
    ctx.input(|input| input.max_texture_side).min(8192) as u32
}

fn prep_sheet(name: String, mut atlas: Atlas, limit: u32) -> Result<Loaded, String> {
    let mut pixels = std::mem::take(&mut atlas.image);
    let limit = limit.max(1);
    let reduced = pixels.width().max(pixels.height()) > limit;
    if reduced {
        let factor = f64::from(limit) / f64::from(pixels.width().max(pixels.height()));
        let width = (f64::from(pixels.width()) * factor).round().max(1.0) as u32;
        let height = (f64::from(pixels.height()) * factor).round().max(1.0) as u32;
        pixels =
            image::imageops::resize(&pixels, width, height, image::imageops::FilterType::Nearest);
    }
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [pixels.width() as usize, pixels.height() as usize],
        pixels.as_raw(),
    );
    Ok(Loaded::Sheet {
        name,
        atlas,
        image,
        reduced,
    })
}

fn model_view(ui: &mut Ui, name: &str, report: &ModelReport, profile: &mut Profile) {
    ui.label(RichText::new(name).size(25.0).strong());
    ui.label(RichText::new(format!("{} model", report.label())).color(style::MUTED));
    ui.add_space(14.0);
    style::well().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.heading("Export summary");
            if matches!(report, ModelReport::Glb(_)) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("profile")
                        .selected_text(profile.label())
                        .show_ui(ui, |ui| {
                            for value in
                                [Profile::General, Profile::RiggedCharacter, Profile::Garment]
                            {
                                ui.selectable_value(profile, value, value.label());
                            }
                        });
                    ui.label("Check preset");
                });
            }
        });
        ui.add_space(6.0);
        let metrics = model_metrics(report);
        let count = if ui.available_width() < 540.0 {
            1
        } else if ui.available_width() < 790.0 {
            2
        } else {
            3
        };
        let per_column = metrics.len().div_ceil(count);
        ui.columns(count, |columns| {
            for (column, chunk) in columns.iter_mut().zip(metrics.chunks(per_column)) {
                egui::Grid::new(("metrics", chunk[0].0))
                    .spacing([14.0, 7.0])
                    .show(column, |ui| {
                        for (label, value) in chunk {
                            ui.label(RichText::new(*label).color(style::MUTED));
                            ui.label(value);
                            ui.end_row();
                        }
                    });
            }
        });
        if let ModelReport::Glb(report) = report
            && !report.summary.required_extensions.is_empty()
        {
            ui.add_space(8.0);
            ui.label(format!(
                "Required extensions: {}",
                report.summary.required_extensions.join(", ")
            ));
        }
    });
    ui.add_space(12.0);
    let (items, omitted) = report.findings();
    findings(ui, "File checks", items, omitted);
    if let ModelReport::Glb(report) = report
        && *profile != Profile::General
    {
        ui.add_space(12.0);
        findings(ui, "Workflow checks", &report.profile_findings(*profile), 0);
    }
}

fn model_metrics(report: &ModelReport) -> Vec<(&'static str, String)> {
    let report = match report {
        ModelReport::Glb(report) => report,
        ModelReport::Mesh(report) => {
            let mut metrics = vec![
                ("Encoding", report.encoding.into()),
                ("Faces", report.faces.to_string()),
                ("Triangles", report.triangles.to_string()),
                ("Size", dimensions(report.dimensions, "file units")),
            ];
            if let Some(vertices) = report.vertices {
                metrics.push(("Vertices", vertices.to_string()));
            }
            if let Some(uvs) = report.faces_with_uvs {
                metrics.push(("UVs", format!("{uvs} / {} faces", report.faces)));
            }
            return metrics;
        }
    };
    let s = &report.summary;
    vec![
        ("Meshes", s.meshes.to_string()),
        ("Triangles", s.triangles.to_string()),
        ("Primitives", s.primitives.to_string()),
        (
            "UVs",
            format!("{} / {} primitives", s.primitives_with_uvs, s.primitives),
        ),
        ("Materials", s.materials.to_string()),
        ("Textures", s.textures.to_string()),
        ("Skins", s.skins.to_string()),
        ("Joints", s.joints.to_string()),
        ("Skinned nodes", s.skinned_nodes.to_string()),
        ("Morph targets", s.morph_targets.to_string()),
        ("Animations", s.animations.to_string()),
        ("Scene size", dimensions(s.dimensions_m, "m")),
    ]
}

fn dimensions(size: Option<[f64; 3]>, units: &str) -> String {
    size.map_or_else(
        || "Unavailable".into(),
        |[x, y, z]| format!("{x:.3} × {y:.3} × {z:.3} {units}"),
    )
}

pub(super) fn findings(ui: &mut Ui, title: &str, items: &[Finding], omitted: usize) {
    style::well().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.heading(title);
        if items.is_empty() {
            ui.colored_label(style::GREEN, "No issues found by these checks.");
        }
        for finding in items {
            let (label, color) = severity(finding.severity);
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(color, label);
                ui.label(&finding.message);
            });
        }
        if omitted > 0 {
            ui.label(format!("{omitted} additional findings omitted."));
        }
    });
}

fn write_findings(text: &mut String, items: &[Finding], omitted: usize) {
    if items.is_empty() {
        let _ = writeln!(text, "No issues found by these checks.");
    }
    for finding in items {
        let _ = writeln!(
            text,
            "{}: {}",
            severity(finding.severity).0,
            finding.message
        );
    }
    if omitted > 0 {
        let _ = writeln!(text, "{omitted} additional findings omitted.");
    }
}

fn severity(severity: Severity) -> (&'static str, Color32) {
    match severity {
        Severity::Error => ("Error", style::RED),
        Severity::Warning => ("Warning", style::AMBER),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_preferences_round_trip_and_missing_fields_use_defaults() {
        let workspace = Workspace {
            frame_boxes: false,
            glb_preset: Profile::Garment,
        };
        let saved = serde_json::to_string(&workspace).unwrap();
        let restored: Workspace = serde_json::from_str(&saved).unwrap();
        assert!(!restored.frame_boxes);
        assert_eq!(restored.glb_preset, Profile::Garment);

        let previous: Workspace = serde_json::from_str(r#"{"frame_boxes":false}"#).unwrap();
        assert_eq!(previous.glb_preset, Profile::General);
        assert!(Workspace::default().frame_boxes);
    }
}
