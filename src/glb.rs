//! GLB container checks and an export summary derived from glTF 2.0 metadata.

use std::path::Path;

use glam::{DMat4, DQuat, DVec3};
use serde::Deserialize;
use serde_json::Value;

use crate::{Finding, read_bounded};

const MIB: u64 = 1024 * 1024;
const MAX_GLB: u64 = 512 * MIB;
const MAX_JSON: u64 = 32 * MIB;
const JSON_CHUNK: u32 = 0x4e4f_534a;
const BIN_CHUNK: u32 = 0x004e_4942;

/// Additional requirements selected by the artist.
#[derive(Clone, Copy, Debug, Default, Deserialize, serde::Serialize, PartialEq, Eq)]
pub enum Profile {
    #[default]
    General,
    RiggedCharacter,
    Garment,
}

impl Profile {
    /// Short label used in the check selector.
    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::RiggedCharacter => "Rigged character",
            Self::Garment => "Garment",
        }
    }
}

/// Counts describe exported definitions. Dimensions describe the selected scene in metres.
#[derive(Debug, Default)]
pub struct Summary {
    pub meshes: usize,
    pub primitives: usize,
    pub triangles: u64,
    pub dimensions_m: Option<[f64; 3]>,
    pub materials: usize,
    pub textures: usize,
    pub skins: usize,
    pub joints: usize,
    pub skinned_nodes: usize,
    pub morph_targets: usize,
    pub animations: usize,
    pub primitives_with_uvs: usize,
    pub required_extensions: Vec<String>,
}

/// The file summary and findings shared by all profiles.
#[derive(Debug, Default)]
pub struct Report {
    pub summary: Summary,
    pub findings: Vec<Finding>,
    pub omitted_findings: usize,
}

impl Report {
    /// Opens a local GLB without reading external resources referenced by it.
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes =
            read_bounded(path, MAX_GLB).map_err(|err| format!("Could not read GLB: {err}"))?;
        Self::inspect(&bytes)
    }

    /// Reads a GLB container and performs targeted glTF export checks.
    pub fn inspect(bytes: &[u8]) -> Result<Self, String> {
        let (json, bin_len) = chunks(bytes)?;
        let root: Document = serde_json::from_slice(json)
            .map_err(|err| format!("Could not read glTF metadata: {err}"))?;
        if root.asset.version != "2.0"
            || root
                .asset
                .min_version
                .as_deref()
                .is_some_and(|version| version != "2.0")
        {
            return Err("This file requires a glTF version other than 2.0.".into());
        }
        let mut report = Self {
            summary: Summary {
                meshes: root.meshes.len(),
                materials: root.materials.len(),
                textures: root.textures.len(),
                skins: root.skins.len(),
                animations: root.animations.len(),
                required_extensions: root.extensions_required.clone(),
                ..Summary::default()
            },
            ..Self::default()
        };
        root.check_resources(bin_len, &mut report);
        let mesh_bounds = root.check_meshes(&mut report);
        root.check_nodes(&mut report);
        report.summary.dimensions_m = root
            .scene_bounds(&mesh_bounds, &mut report)
            .and_then(Bounds::dimensions);
        if report.summary.primitives == 0 {
            report.add(Finding::warning("No mesh primitives found in this export."));
        }
        if report.summary.primitives > 0 && report.summary.dimensions_m.is_none() {
            report.add(Finding::warning(
                "Scene dimensions are unavailable. Check the scene graph and POSITION bounds.",
            ));
        }
        let used: std::collections::HashSet<_> = root.extensions_used.iter().collect();
        for extension in &root.extensions_required {
            if !used.contains(extension) {
                report.add(Finding::error(format!(
                    "{extension} is required but missing from extensionsUsed."
                )));
            }
            report.add(Finding::warning(format!(
                "The receiving app must support {extension}."
            )));
        }
        Ok(report)
    }

    /// Evaluates only explicit workflow requirements. These are separate from file checks.
    pub fn profile_findings(&self, profile: Profile) -> Vec<Finding> {
        match profile {
            Profile::RiggedCharacter if self.summary.skinned_nodes == 0 => vec![Finding::error(
                "No skinned mesh found. In OxyCharacter, enable Skeleton and skin weights and export again.",
            )],
            Profile::Garment if self.summary.primitives == 0 => vec![Finding::error(
                "No garment geometry found. Export the draped pieces from OxyDesigner.",
            )],
            Profile::Garment if self.summary.primitives_with_uvs < self.summary.primitives => {
                vec![Finding::warning(
                    "Some garment primitives have no TEXCOORD_0 UVs. Check the export if you plan to apply textures.",
                )]
            }
            _ => Vec::new(),
        }
    }

    fn add(&mut self, finding: Finding) {
        if self.findings.len() < 100 {
            self.findings.push(finding);
        } else {
            self.omitted_findings += 1;
        }
    }
}

/// Reads only aligned, length-delimited GLB 2.0 chunks.
fn chunks(bytes: &[u8]) -> Result<(&[u8], Option<usize>), String> {
    if bytes.len() as u64 > MAX_GLB {
        return Err("GLB exceeds the 512 MiB inspection limit.".into());
    }
    if bytes.get(..4) != Some(b"glTF") || bytes.len() < 12 {
        return Err("The file does not have a GLB header.".into());
    }
    if word(&bytes[4..8]) != Some(2) {
        return Err("Expected a GLB 2.0 container.".into());
    }
    if word(&bytes[8..12]).map(|value| value as usize) != Some(bytes.len()) {
        return Err("The GLB header length does not match the file size.".into());
    }
    let mut rest = &bytes[12..];
    let mut json = None;
    let mut bin = None;
    let mut index = 0;
    while !rest.is_empty() {
        let Some((header, tail)) = rest.split_at_checked(8) else {
            return Err("A GLB chunk header is truncated.".into());
        };
        let len = word(&header[..4]).unwrap_or_default() as usize;
        let kind = word(&header[4..]).unwrap_or_default();
        if !len.is_multiple_of(4) {
            return Err("A GLB chunk length is not aligned to four bytes.".into());
        }
        let Some((chunk, next)) = tail.split_at_checked(len) else {
            return Err("A GLB chunk extends beyond the end of the file.".into());
        };
        match kind {
            JSON_CHUNK if index == 0 && len as u64 <= MAX_JSON => json = Some(chunk),
            JSON_CHUNK => {
                return Err("The GLB JSON chunk must come first and fit within 32 MiB.".into());
            }
            BIN_CHUNK if index == 1 => bin = Some(len),
            BIN_CHUNK => return Err("If present, the GLB BIN chunk must come second.".into()),
            _ if index == 0 => return Err("The first GLB chunk must contain JSON.".into()),
            _ => {}
        }
        rest = next;
        index += 1;
    }
    json.map(|chunk| (chunk, bin))
        .ok_or_else(|| "The GLB JSON chunk is missing.".into())
}

fn word(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Asset {
    version: String,
    min_version: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    asset: Asset,
    scene: Option<usize>,
    #[serde(default)]
    scenes: Vec<Scene>,
    #[serde(default)]
    nodes: Vec<Node>,
    #[serde(default)]
    meshes: Vec<Mesh>,
    #[serde(default)]
    accessors: Vec<Accessor>,
    #[serde(default)]
    skins: Vec<Skin>,
    #[serde(default)]
    animations: Vec<Value>,
    #[serde(default)]
    materials: Vec<Value>,
    #[serde(default)]
    textures: Vec<Value>,
    #[serde(default)]
    images: Vec<Image>,
    #[serde(default)]
    buffers: Vec<Buffer>,
    #[serde(default)]
    buffer_views: Vec<BufferView>,
    #[serde(default)]
    extensions_used: Vec<String>,
    #[serde(default)]
    extensions_required: Vec<String>,
}

#[derive(Deserialize)]
struct Scene {
    #[serde(default)]
    nodes: Vec<usize>,
}

#[derive(Deserialize)]
struct Node {
    mesh: Option<usize>,
    skin: Option<usize>,
    #[serde(default)]
    children: Vec<usize>,
    matrix: Option<[f64; 16]>,
    translation: Option<[f64; 3]>,
    rotation: Option<[f64; 4]>,
    scale: Option<[f64; 3]>,
}

impl Node {
    fn transform(&self) -> DMat4 {
        if let Some(matrix) = &self.matrix {
            return DMat4::from_cols_array(matrix);
        }
        DMat4::from_scale_rotation_translation(
            DVec3::from_array(self.scale.unwrap_or([1.0; 3])),
            DQuat::from_array(self.rotation.unwrap_or([0.0, 0.0, 0.0, 1.0])),
            DVec3::from_array(self.translation.unwrap_or([0.0; 3])),
        )
    }
}

#[derive(Deserialize)]
struct Mesh {
    primitives: Vec<Primitive>,
}

#[derive(Deserialize)]
struct Primitive {
    attributes: std::collections::BTreeMap<String, usize>,
    indices: Option<usize>,
    material: Option<usize>,
    mode: Option<u8>,
    #[serde(default)]
    targets: Vec<std::collections::BTreeMap<String, usize>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Accessor {
    count: u32,
    min: Option<Vec<f64>>,
    max: Option<Vec<f64>>,
    buffer_view: Option<usize>,
}

#[derive(Deserialize)]
struct Skin {
    joints: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Image {
    uri: Option<String>,
    buffer_view: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Buffer {
    byte_length: usize,
    uri: Option<String>,
    #[serde(default)]
    extensions: MeshoptFallbacks,
}

#[derive(Default, Deserialize)]
struct MeshoptFallbacks {
    #[serde(rename = "EXT_meshopt_compression")]
    ext: Option<MeshoptFallback>,
    #[serde(rename = "KHR_meshopt_compression")]
    khr: Option<MeshoptFallback>,
}

#[derive(Deserialize)]
struct MeshoptFallback {
    #[serde(default)]
    fallback: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BufferView {
    buffer: usize,
    #[serde(default)]
    byte_offset: usize,
    byte_length: usize,
}

#[derive(Clone, Copy)]
struct Bounds {
    min: DVec3,
    max: DVec3,
}

impl Bounds {
    fn include(bounds: &mut Option<Self>, other: Self) {
        *bounds = Some(match *bounds {
            Some(current) => Self {
                min: current.min.min(other.min),
                max: current.max.max(other.max),
            },
            None => other,
        });
    }

    fn transformed(self, transform: DMat4) -> Option<Self> {
        let mut bounds = None;
        for x in [self.min.x, self.max.x] {
            for y in [self.min.y, self.max.y] {
                for z in [self.min.z, self.max.z] {
                    let point = transform.transform_point3(DVec3::new(x, y, z));
                    if !point.is_finite() {
                        return None;
                    }
                    Self::include(
                        &mut bounds,
                        Self {
                            min: point,
                            max: point,
                        },
                    );
                }
            }
        }
        bounds
    }

    fn dimensions(self) -> Option<[f64; 3]> {
        let size = self.max - self.min;
        size.is_finite().then(|| size.to_array())
    }
}

impl Accessor {
    fn bounds(&self) -> Option<Bounds> {
        let min = DVec3::from_array(self.min.as_deref()?.try_into().ok()?);
        let max = DVec3::from_array(self.max.as_deref()?.try_into().ok()?);
        min.cmple(max).all().then_some(Bounds { min, max })
    }
}

impl Document {
    fn check_resources(&self, bin_len: Option<usize>, report: &mut Report) {
        let ext_required = self
            .extensions_required
            .iter()
            .any(|name| name == "EXT_meshopt_compression");
        let khr_required = self
            .extensions_required
            .iter()
            .any(|name| name == "KHR_meshopt_compression");
        for (index, buffer) in self.buffers.iter().enumerate() {
            // A required meshopt extension may describe a placeholder fallback buffer without bytes.
            let placeholder = (ext_required
                && buffer
                    .extensions
                    .ext
                    .as_ref()
                    .is_some_and(|ext| ext.fallback))
                || (khr_required
                    && buffer
                        .extensions
                        .khr
                        .as_ref()
                        .is_some_and(|ext| ext.fallback));
            match &buffer.uri {
                None if placeholder && (index != 0 || bin_len.is_none()) => {}
                None if index == 0 => {
                    if !bin_len.is_some_and(|len| len.saturating_sub(buffer.byte_length) <= 3 && len >= buffer.byte_length) {
                        report.add(Finding::error("Buffer 0 does not fit the embedded BIN chunk."));
                    }
                }
                None => report.add(Finding::error(format!("Buffer {index} has no data source."))),
                Some(uri) if !uri.starts_with("data:") => report.add(Finding::warning(
                    format!("Buffer {index} references a separate file. Include it in the handoff or re-export with embedded data."),
                )),
                Some(_) => {}
            }
        }
        for (index, view) in self.buffer_views.iter().enumerate() {
            let end = view.byte_offset.checked_add(view.byte_length);
            if !self
                .buffers
                .get(view.buffer)
                .zip(end)
                .is_some_and(|(buffer, end)| end <= buffer.byte_length)
            {
                report.add(Finding::error(format!(
                    "Buffer view {index} extends outside its buffer or references a missing buffer."
                )));
            }
        }
        for (index, accessor) in self.accessors.iter().enumerate() {
            if accessor.count == 0
                || accessor
                    .buffer_view
                    .is_some_and(|view| view >= self.buffer_views.len())
            {
                report.add(Finding::error(format!(
                    "Accessor {index} has zero elements or references a missing buffer view."
                )));
            }
        }
        for (index, image) in self.images.iter().enumerate() {
            match (&image.uri, image.buffer_view) {
                (Some(uri), None) if !uri.starts_with("data:") => report.add(Finding::warning(
                    format!("Image {index} references a separate file. Include it in the handoff or embed textures when exporting."),
                )),
                (Some(_), None) => {}
                (None, Some(view)) if view < self.buffer_views.len() => {}
                _ => report.add(Finding::error(format!("Image {index} does not have a valid data source."))),
            }
        }
    }

    fn check_meshes(&self, report: &mut Report) -> Vec<Option<Bounds>> {
        let mut mesh_bounds = Vec::with_capacity(self.meshes.len());
        for (mesh_index, mesh) in self.meshes.iter().enumerate() {
            let mut bounds = None;
            let mut missing_bounds = mesh.primitives.is_empty();
            for (index, primitive) in mesh.primitives.iter().enumerate() {
                report.summary.primitives += 1;
                report.summary.morph_targets += primitive.targets.len();
                if primitive
                    .attributes
                    .get("TEXCOORD_0")
                    .is_some_and(|uv| *uv < self.accessors.len())
                {
                    report.summary.primitives_with_uvs += 1;
                }
                let label = || format!("Mesh {mesh_index}, primitive {index}");
                if primitive
                    .attributes
                    .values()
                    .chain(primitive.targets.iter().flat_map(|target| target.values()))
                    .any(|&accessor| accessor >= self.accessors.len())
                    || primitive
                        .indices
                        .is_some_and(|accessor| accessor >= self.accessors.len())
                    || primitive
                        .material
                        .is_some_and(|material| material >= self.materials.len())
                {
                    report.add(Finding::error(format!(
                        "{} references a missing accessor or material.",
                        label()
                    )));
                }
                let position = primitive
                    .attributes
                    .get("POSITION")
                    .and_then(|&i| self.accessors.get(i));
                if position.is_none() {
                    report.add(Finding::error(format!(
                        "{} has no usable POSITION accessor.",
                        label()
                    )));
                }
                if let Some(local) = position.and_then(Accessor::bounds) {
                    Bounds::include(&mut bounds, local);
                } else {
                    missing_bounds = true;
                }
                let geometry = match primitive.indices {
                    Some(index) => self.accessors.get(index),
                    None => position,
                };
                let count = geometry.map_or(0, |acc| u64::from(acc.count));
                match primitive.mode.unwrap_or(4) {
                    0..=3 => {}
                    4 if count < 3 || !count.is_multiple_of(3) => report.add(Finding::error(
                        format!("{} has an invalid triangle-list element count.", label()),
                    )),
                    4 => report.summary.triangles += count / 3,
                    5 | 6 if count >= 3 => report.summary.triangles += count - 2,
                    5 | 6 => report.add(Finding::error(format!(
                        "{} has fewer than three elements.",
                        label()
                    ))),
                    _ => report.add(Finding::error(format!(
                        "{} has an invalid draw mode.",
                        label()
                    ))),
                }
            }
            mesh_bounds.push(if missing_bounds { None } else { bounds });
        }
        mesh_bounds
    }

    fn check_nodes(&self, report: &mut Report) {
        let mut joints = std::collections::HashSet::new();
        let mut valid_skins = Vec::with_capacity(self.skins.len());
        for (index, skin) in self.skins.iter().enumerate() {
            let valid = !skin.joints.is_empty()
                && skin.joints.iter().all(|&joint| joint < self.nodes.len());
            valid_skins.push(valid);
            if valid {
                joints.extend(skin.joints.iter().copied());
            } else {
                report.add(Finding::error(format!(
                    "Skin {index} has no joints or references missing nodes."
                )));
            }
        }
        report.summary.joints = joints.len();
        for (index, node) in self.nodes.iter().enumerate() {
            if node.mesh.is_some_and(|mesh| mesh >= self.meshes.len()) {
                report.add(Finding::error(format!(
                    "Node {index} references a missing mesh."
                )));
            }
            if node.children.iter().any(|&child| child >= self.nodes.len()) {
                report.add(Finding::error(format!(
                    "Node {index} references a missing child."
                )));
            }
            let Some(skin) = node.skin else { continue };
            let mesh = node.mesh.and_then(|mesh| self.meshes.get(mesh));
            let has_weights = mesh.is_some_and(|mesh| {
                !mesh.primitives.is_empty()
                    && mesh.primitives.iter().all(|primitive| {
                        ["JOINTS_0", "WEIGHTS_0"].iter().all(|attribute| {
                            primitive
                                .attributes
                                .get(*attribute)
                                .is_some_and(|&accessor| accessor < self.accessors.len())
                        })
                    })
            });
            if valid_skins.get(skin) == Some(&true) && has_weights {
                report.summary.skinned_nodes += 1;
            } else {
                report.add(Finding::error(format!("Node {index} has an invalid skin or its mesh is missing joint or weight attributes.")));
            }
        }
    }

    fn scene_bounds(&self, meshes: &[Option<Bounds>], report: &mut Report) -> Option<Bounds> {
        let scene = self.scene.unwrap_or(0);
        let Some(scene) = self.scenes.get(scene) else {
            if self.scene.is_some() {
                report.add(Finding::error("The default scene index is out of range."));
            }
            return None;
        };
        let mut seen = vec![false; self.nodes.len()];
        let mut pending: Vec<_> = scene
            .nodes
            .iter()
            .map(|&index| (index, DMat4::IDENTITY))
            .collect();
        let mut combined = None;
        let mut incomplete = false;
        while let Some((index, parent)) = pending.pop() {
            let Some(node) = self.nodes.get(index) else {
                report.add(Finding::error(format!(
                    "The scene references missing node {index}."
                )));
                incomplete = true;
                continue;
            };
            if std::mem::replace(&mut seen[index], true) {
                report.add(Finding::error(format!(
                    "Node {index} appears more than once in the scene graph."
                )));
                incomplete = true;
                continue;
            }
            let world = parent * node.transform();
            if let Some(mesh) = node.mesh {
                match meshes
                    .get(mesh)
                    .copied()
                    .flatten()
                    .and_then(|local| local.transformed(world))
                {
                    Some(world_bounds) => Bounds::include(&mut combined, world_bounds),
                    None => incomplete = true,
                }
            }
            pending.extend(node.children.iter().map(|&child| (child, world)));
        }
        if incomplete { None } else { combined }
    }
}
