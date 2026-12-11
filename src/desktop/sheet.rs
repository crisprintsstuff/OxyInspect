use std::time::Duration;

use eframe::egui::{
    self, Color32, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use oxyinspect::atlas::{Atlas, Frame};

use super::style;

pub struct SheetView {
    pub name: String,
    pub atlas: Atlas,
    texture: egui::TextureHandle,
    reduced: bool,
    selected: usize,
    tag: usize,
    playback: Option<Playback>,
}

impl SheetView {
    pub fn new(
        ctx: &egui::Context,
        name: String,
        atlas: Atlas,
        image: egui::ColorImage,
        reduced: bool,
    ) -> Self {
        let texture = ctx.load_texture("sprite-atlas", image, egui::TextureOptions::NEAREST);
        Self {
            name,
            atlas,
            texture,
            reduced,
            selected: 0,
            tag: 0,
            playback: None,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, frame_boxes: &mut bool) {
        ui.label(RichText::new(&self.name).size(25.0).strong());
        let [w, h] = self.atlas.size;
        let exporter = self.atlas.exporter.as_deref().unwrap_or("Sprite sheet");
        ui.label(
            RichText::new(format!(
                "{exporter}   ·   {w} × {h} px   ·   {} frames",
                self.atlas.frames.len()
            ))
            .color(style::MUTED),
        );
        ui.add_space(14.0);
        if let Some(playback) = &mut self.playback {
            let time = ui.input(|input| input.time);
            self.selected = playback.frame_at(time, &self.atlas.frames);
            if let Some(deadline) = playback.deadline {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64((deadline - time).max(0.0)));
            } else {
                self.playback = None;
            }
        }
        let gap = 12.0;
        if ui.available_width() < 760.0 {
            self.atlas_panel(ui, frame_boxes, 255.0);
            ui.add_space(gap);
            self.frame_panel(ui);
            ui.add_space(gap);
            self.checks(ui);
        } else {
            let sidebar = (ui.available_width() * 0.31).clamp(220.0, 330.0);
            let left = ui.available_width() - sidebar - gap;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.vertical(|ui| {
                    ui.set_width(left);
                    self.atlas_panel(ui, frame_boxes, 338.0);
                    ui.add_space(gap);
                    self.checks(ui);
                });
                ui.vertical(|ui| {
                    ui.set_width(sidebar);
                    self.frame_panel(ui);
                });
            });
        }
    }

    fn atlas_panel(&mut self, ui: &mut Ui, frame_boxes: &mut bool, height: f32) {
        style::well().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.heading("Atlas");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.checkbox(frame_boxes, "Frame boxes");
                });
            });
            ui.add_space(6.0);
            self.draw_atlas(ui, *frame_boxes, height);
            if self.reduced {
                ui.label(RichText::new("Preview scaled to fit the graphics texture limit. Checks use the original dimensions.").color(style::MUTED));
            }
        });
    }

    fn frame_panel(&mut self, ui: &mut Ui) {
        style::well().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading("Frame preview");
            self.draw_selected(ui);
            self.playback_controls(ui);
            ui.separator();
            self.frame_list(ui);
        });
    }

    fn checks(&self, ui: &mut Ui) {
        super::findings(
            ui,
            "Sheet checks",
            &self.atlas.findings,
            self.atlas.omitted_findings,
        );
    }

    fn draw_atlas(&mut self, ui: &mut Ui, frame_boxes: bool, height: f32) {
        let (area, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
        ui.painter().rect_filled(area, 6, style::BG);
        let size = vec2(self.atlas.size[0] as f32, self.atlas.size[1] as f32);
        let drawn = fitted(area.shrink(12.0), size);
        let painter = ui.painter().with_clip_rect(drawn);
        checker(&painter, drawn, 11.0);
        painter.image(
            self.texture.id(),
            drawn,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let scale = drawn.size() / size;
        let frame_rect = |frame: &Frame| {
            let rect = frame.rect;
            Rect::from_min_size(
                drawn.min + vec2(rect.x as f32, rect.y as f32) * scale,
                vec2(rect.w as f32, rect.h as f32) * scale,
            )
        };
        if response.clicked()
            && let Some(point) = response.interact_pointer_pos()
            && let Some(index) = self
                .atlas
                .frames
                .iter()
                .position(|frame| frame.previewable && frame_rect(frame).contains(point))
        {
            self.selected = index;
            self.playback = None;
        }
        if frame_boxes {
            let outlines = Stroke::new(1.0, Color32::from_rgba_unmultiplied(155, 210, 190, 150));
            for frame in self.atlas.frames.iter().filter(|frame| frame.previewable) {
                painter.rect_stroke(frame_rect(frame), 0, outlines, StrokeKind::Inside);
            }
        }
        if let Some(frame) = self
            .atlas
            .frames
            .get(self.selected)
            .filter(|frame| frame.previewable)
        {
            painter.rect_stroke(
                frame_rect(frame),
                0,
                Stroke::new(2.0, style::ACCENT),
                StrokeKind::Inside,
            );
        }
    }

    fn draw_selected(&self, ui: &mut Ui) {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 166.0), Sense::hover());
        ui.painter().rect_filled(area, 6, style::BG);
        let Some(frame) = self.atlas.frames.get(self.selected) else {
            ui.label("No frames to preview.");
            return;
        };
        if frame.previewable {
            let source = vec2(frame.source_size[0] as f32, frame.source_size[1] as f32);
            let drawn = fitted(area.shrink(10.0), source);
            let painter = ui.painter().with_clip_rect(drawn);
            checker(&painter, drawn, 8.0);
            let scale = drawn.size() / source;
            let placement = frame.placement;
            let dest = Rect::from_min_size(
                drawn.min + vec2(placement.x as f32, placement.y as f32) * scale,
                vec2(placement.w as f32, placement.h as f32) * scale,
            );
            let [width, height] = self.atlas.size;
            let scale_uv = vec2(width as f32, height as f32);
            let frame = frame.rect;
            let uv_min = vec2(frame.x as f32, frame.y as f32) / scale_uv;
            let uv_max = uv_min + vec2(frame.w as f32, frame.h as f32) / scale_uv;
            painter.image(
                self.texture.id(),
                dest,
                Rect::from_min_max(uv_min.to_pos2(), uv_max.to_pos2()),
                Color32::WHITE,
            );
        }
        ui.label(RichText::new(&frame.name).strong());
        if frame.previewable {
            ui.label(
                RichText::new(format!(
                    "{} × {} px   ·   {} ms",
                    frame.source_size[0], frame.source_size[1], frame.duration_ms
                ))
                .color(style::MUTED),
            );
        } else {
            ui.colored_label(
                style::RED,
                "This frame cannot be previewed. See sheet checks.",
            );
        }
    }

    fn playback_controls(&mut self, ui: &mut Ui) {
        let Some(tag) = self.atlas.tags.get(self.tag) else {
            return;
        };
        let label = tag.name.clone();
        ui.horizontal(|ui| {
            ui.label("Animation");
            egui::ComboBox::from_id_salt("atlas-tags")
                .selected_text(label)
                .width((ui.available_width() - 5.0).max(45.0))
                .show_ui(ui, |ui| {
                    for (index, tag) in self.atlas.tags.iter().enumerate() {
                        if ui
                            .selectable_value(&mut self.tag, index, &tag.name)
                            .changed()
                        {
                            self.selected = tag.sequence().first().copied().unwrap_or(tag.from);
                            self.playback = None;
                        }
                    }
                });
        });
        if self.playback.is_some() {
            if ui
                .add(egui::Button::new("Stop").min_size(vec2(110.0, 30.0)))
                .clicked()
            {
                self.playback = None;
            }
        } else if ui.add(style::primary("Play")).clicked()
            && let Some(tag) = self.atlas.tags.get(self.tag)
        {
            let time = ui.input(|input| input.time);
            self.playback = Playback::new(tag.sequence(), &self.atlas.frames, tag.repeat, time);
            if let Some(playback) = &self.playback {
                self.selected = playback.sequence[0];
            }
            ui.ctx().request_repaint();
        }
    }

    fn frame_list(&mut self, ui: &mut Ui) {
        ui.heading("Frames");
        egui::ScrollArea::vertical()
            .id_salt("sheet-frames")
            .max_height(140.0)
            .show_rows(ui, 21.0, self.atlas.frames.len(), |ui, range| {
                for index in range {
                    let frame = &self.atlas.frames[index];
                    let label = if frame.previewable {
                        frame.name.clone()
                    } else {
                        format!("{} (invalid)", frame.name)
                    };
                    let active = self.selected == index;
                    let caption = if active {
                        format!("✓ {label}")
                    } else {
                        label.clone()
                    };
                    let response = ui
                        .add(egui::Button::selectable(active, caption).truncate())
                        .on_hover_text(&label);
                    style::focus(ui, &response);
                    if response.clicked() {
                        self.selected = index;
                        self.playback = None;
                    }
                }
            });
    }
}

fn fitted(area: Rect, size: Vec2) -> Rect {
    let scale = (area.width() / size.x).min(area.height() / size.y);
    let scale = if scale >= 1.0 { scale.floor() } else { scale };
    Rect::from_center_size(area.center(), size * scale)
}

fn checker(painter: &egui::Painter, rect: Rect, tile: f32) {
    painter.rect_filled(rect, 0, Color32::from_rgb(38, 41, 48));
    let rows = (rect.height() / tile).ceil() as usize;
    let columns = (rect.width() / tile).ceil() as usize;
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            let p = rect.min + vec2(column as f32, row as f32) * tile;
            painter.rect_filled(
                Rect::from_min_size(p, Vec2::splat(tile)),
                0,
                Color32::from_rgb(48, 52, 61),
            );
        }
    }
}

struct Playback {
    sequence: Vec<usize>,
    /// End of each frame, in seconds from the start of one cycle.
    ends: Vec<f64>,
    repeat: u16,
    start: f64,
    deadline: Option<f64>,
}

impl Playback {
    fn new(sequence: Vec<usize>, frames: &[Frame], repeat: u16, start: f64) -> Option<Self> {
        let mut elapsed = 0.0;
        let ends: Vec<_> = sequence
            .iter()
            .map(|&index| {
                elapsed += f64::from(frames[index].duration_ms) / 1000.0;
                elapsed
            })
            .collect();
        let first = ends.first()?;
        let deadline = Some(start + first);
        Some(Self {
            sequence,
            ends,
            repeat,
            start,
            deadline,
        })
    }

    fn frame_at(&mut self, time: f64, frames: &[Frame]) -> usize {
        let cycle = self.ends.last().copied().unwrap_or(1.0);
        let elapsed = (time - self.start).max(0.0);
        if self.repeat > 0 && elapsed >= cycle * f64::from(self.repeat) {
            self.deadline = None;
            return self.sequence.last().copied().unwrap_or_default();
        }
        let offset = elapsed % cycle;
        let index = self
            .ends
            .partition_point(|&end| end <= offset)
            .min(self.sequence.len() - 1);
        let frame = self.sequence[index];
        self.deadline = Some(
            time + (self.ends[index] - offset)
                .max(0.001)
                .min(f64::from(frames[frame].duration_ms) / 1000.0),
        );
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_respects_durations_and_finite_repeats() {
        let atlas = Atlas::decode(super::super::DEMO_SHEET, super::super::DEMO_JSON, None).unwrap();
        let mut playback = Playback::new(vec![1, 0], &atlas.frames, 2, 10.0).unwrap();
        assert_eq!(playback.frame_at(10.02, &atlas.frames), 1);
        assert_eq!(playback.frame_at(10.15, &atlas.frames), 0);
        assert_eq!(playback.frame_at(10.27, &atlas.frames), 1);
        assert_eq!(playback.frame_at(10.55, &atlas.frames), 0);
        assert!(playback.deadline.is_none());
    }
}
