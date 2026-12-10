//! OxyPixel frame arrays and OxyPack frame maps, in export order.

use std::io::Cursor;
use std::path::Path;

use image::{ImageFormat, ImageReader, Limits, RgbaImage};
use indexmap::IndexMap;
use serde::Deserialize;

use crate::{Finding, read_bounded};

const MIB: u64 = 1024 * 1024;
const MAX_IMAGE_SIDE: u32 = 16_384;
const MAX_IMAGE_PIXELS: u64 = 32 * 1024 * 1024;
const MAX_ENTRIES: usize = 20_000;
const MAX_FINDINGS: usize = 100;

/// A rectangle in pixels, measured from the top-left corner.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    fn fits(self, size: [u32; 2]) -> bool {
        self.w > 0
            && self.h > 0
            && self.x.checked_add(self.w).is_some_and(|end| end <= size[0])
            && self.y.checked_add(self.h).is_some_and(|end| end <= size[1])
    }
}

#[derive(Deserialize)]
struct Size {
    w: u32,
    h: u32,
}

impl From<Size> for [u32; 2] {
    fn from(size: Size) -> Self {
        [size.w, size.h]
    }
}

#[derive(Deserialize)]
struct FrameData {
    filename: Option<String>,
    frame: Rect,
    #[serde(default)]
    rotated: bool,
    #[serde(rename = "spriteSourceSize")]
    placement: Option<Rect>,
    #[serde(rename = "sourceSize")]
    source_size: Option<Size>,
    #[serde(default = "default_duration")]
    duration: u32,
}

fn default_duration() -> u32 {
    100
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Frames {
    Array(Vec<FrameData>),
    Map(IndexMap<String, FrameData>),
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Meta {
    app: Option<String>,
    image: Option<String>,
    size: Option<Size>,
    #[serde(default)]
    frame_tags: Vec<TagData>,
}

#[derive(Deserialize)]
struct Sheet {
    frames: Frames,
    #[serde(default)]
    meta: Meta,
}

#[derive(Deserialize)]
struct TagData {
    name: String,
    from: usize,
    to: usize,
    direction: String,
    #[serde(default)]
    repeat: Option<Repeat>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Repeat {
    Number(u16),
    Text(String),
}

/// One exported frame and its placement on the original sprite canvas.
#[derive(Debug)]
pub struct Frame {
    pub name: String,
    pub rect: Rect,
    pub placement: Rect,
    pub source_size: [u32; 2],
    pub duration_ms: u32,
    pub previewable: bool,
}

#[derive(Clone, Copy, Debug)]
enum Direction {
    Forward,
    Reverse,
    PingPong,
    PingPongReverse,
}

impl Direction {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "forward" => Some(Self::Forward),
            "reverse" => Some(Self::Reverse),
            "pingpong" => Some(Self::PingPong),
            "pingpong_reverse" => Some(Self::PingPongReverse),
            _ => None,
        }
    }
}

/// A playable named range. A repeat count of zero loops indefinitely.
#[derive(Debug)]
pub struct Tag {
    pub name: String,
    pub from: usize,
    pub to: usize,
    pub repeat: u16,
    direction: Direction,
}

impl Tag {
    /// Frame order for one cycle. Ping-pong omits duplicate endpoints.
    pub fn sequence(&self) -> Vec<usize> {
        match self.direction {
            Direction::Forward => (self.from..=self.to).collect(),
            Direction::Reverse => (self.from..=self.to).rev().collect(),
            Direction::PingPong => (self.from..=self.to)
                .chain(((self.from + 1)..self.to).rev())
                .collect(),
            Direction::PingPongReverse => (self.from..=self.to)
                .rev()
                .chain((self.from + 1)..self.to)
                .collect(),
        }
    }
}

/// Decoded atlas and the checks for its selected metadata file.
pub struct Atlas {
    pub image: RgbaImage,
    pub size: [u32; 2],
    pub exporter: Option<String>,
    pub frames: Vec<Frame>,
    pub tags: Vec<Tag>,
    pub findings: Vec<Finding>,
    /// Count of findings omitted from the report to keep it readable.
    pub omitted_findings: usize,
}

impl Atlas {
    /// Opens only the two explicitly selected files.
    pub fn open(png: &Path, json: &Path) -> Result<Self, String> {
        let metadata = read_bounded(json, 8 * MIB)
            .map_err(|err| format!("Could not read sprite metadata: {err}"))?;
        let pixels = read_bounded(png, 128 * MIB)
            .map_err(|err| format!("Could not read atlas PNG: {err}"))?;
        Self::decode(
            &pixels,
            &metadata,
            png.file_name().and_then(|name| name.to_str()),
        )
    }

    /// Inspects in-memory input without resolving metadata paths.
    pub fn decode(png: &[u8], json: &[u8], png_name: Option<&str>) -> Result<Self, String> {
        if json.len() as u64 > 8 * MIB || png.len() as u64 > 128 * MIB {
            return Err("Sprite sheet or metadata exceeds the inspection limit.".into());
        }
        let sheet: Sheet = serde_json::from_slice(json)
            .map_err(|err| format!("Could not read sprite metadata: {err}"))?;
        let entries: Vec<_> = match sheet.frames {
            Frames::Array(frames) => frames
                .into_iter()
                .map(|mut data| (data.filename.take(), data))
                .collect(),
            Frames::Map(frames) => frames
                .into_iter()
                .map(|(name, data)| (Some(name), data))
                .collect(),
        };
        if entries.len() > MAX_ENTRIES || sheet.meta.frame_tags.len() > MAX_ENTRIES {
            return Err(format!(
                "A sheet can have up to {MAX_ENTRIES} frames and tags."
            ));
        }

        let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_IMAGE_SIDE);
        limits.max_image_height = Some(MAX_IMAGE_SIDE);
        limits.max_alloc = Some(256 * MIB);
        reader.limits(limits);
        let decoder = reader
            .into_decoder()
            .map_err(|err| format!("Could not decode atlas PNG: {err}"))?;
        let (width, height) = image::ImageDecoder::dimensions(&decoder);
        if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
            return Err("Atlas exceeds the 32 megapixel preview limit.".into());
        }
        let image = image::DynamicImage::from_decoder(decoder)
            .map_err(|err| format!("Could not decode atlas PNG: {err}"))?
            .into_rgba8();
        let mut atlas = Self {
            image,
            size: [width, height],
            exporter: sheet.meta.app,
            frames: Vec::with_capacity(entries.len()),
            tags: Vec::new(),
            findings: Vec::new(),
            omitted_findings: 0,
        };
        if let (Some(expected), Some(actual)) = (sheet.meta.image, png_name)
            && expected != actual
        {
            atlas.add(Finding::warning(format!("Metadata names {expected}, but the selected PNG is {actual}. Check that these files belong together.")));
        }
        if let Some(size) = sheet.meta.size
            && [size.w, size.h] != atlas.size
        {
            atlas.add(Finding::error(format!(
                "Metadata expects {} × {} px. The selected PNG is {width} × {height} px.",
                size.w, size.h
            )));
        }
        for (index, (name, data)) in entries.into_iter().enumerate() {
            atlas.add_frame(name.unwrap_or_else(|| format!("Frame {}", index + 1)), data);
        }
        if atlas.frames.is_empty() {
            atlas.add(Finding::error("The metadata contains no frames."));
        }
        let mut invalid_prefix = Vec::with_capacity(atlas.frames.len() + 1);
        invalid_prefix.push(0);
        let mut invalid = 0;
        for frame in &atlas.frames {
            invalid += usize::from(!frame.previewable);
            invalid_prefix.push(invalid);
        }
        for tag in sheet.meta.frame_tags {
            atlas.add_tag(tag, &invalid_prefix);
        }
        Ok(atlas)
    }

    fn add(&mut self, finding: Finding) {
        if self.findings.len() < MAX_FINDINGS {
            self.findings.push(finding);
        } else {
            self.omitted_findings += 1;
        }
    }

    fn add_frame(&mut self, name: String, data: FrameData) {
        let rect = data.frame;
        let source_size = data.source_size.map_or([rect.w, rect.h], Into::into);
        let placement = data.placement.unwrap_or(Rect {
            x: 0,
            y: 0,
            w: rect.w,
            h: rect.h,
        });
        let mut previewable = true;
        if !rect.fits(self.size) {
            self.add(Finding::error(format!(
                "{name}: frame has zero area or extends outside the atlas."
            )));
            previewable = false;
        }
        if data.rotated {
            self.add(Finding::error(format!(
                "{name}: rotated atlas frames cannot be previewed. Export a non-rotated atlas."
            )));
            previewable = false;
        } else if !placement.fits(source_size) || [placement.w, placement.h] != [rect.w, rect.h] {
            self.add(Finding::error(format!(
                "{name}: trim rectangle does not fit the source canvas or match the packed frame."
            )));
            previewable = false;
        }
        if data.duration == 0 {
            self.add(Finding::warning(format!(
                "{name}: zero-duration frame. Preview uses 100 ms."
            )));
        }
        self.frames.push(Frame {
            name,
            rect,
            placement,
            source_size,
            previewable,
            duration_ms: if data.duration == 0 {
                default_duration()
            } else {
                data.duration
            },
        });
    }

    fn add_tag(&mut self, data: TagData, invalid_prefix: &[usize]) {
        if data.from > data.to || data.to >= self.frames.len() {
            self.add(Finding::error(format!(
                "{}: tag range {}–{} is outside the frame list.",
                data.name, data.from, data.to
            )));
            return;
        }
        let Some(direction) = Direction::parse(&data.direction) else {
            self.add(Finding::error(format!(
                "{}: unknown tag direction {}.",
                data.name, data.direction
            )));
            return;
        };
        let repeat = match data.repeat {
            None => Some(0),
            Some(Repeat::Number(n)) => Some(n),
            Some(Repeat::Text(text)) => text.parse().ok(),
        };
        let Some(repeat) = repeat else {
            self.add(Finding::error(format!(
                "{}: invalid tag repeat count.",
                data.name
            )));
            return;
        };
        if invalid_prefix[data.to + 1] != invalid_prefix[data.from] {
            self.add(Finding::warning(format!(
                "{}: playback is unavailable because the tag includes an invalid frame.",
                data.name
            )));
            return;
        }
        self.tags.push(Tag {
            name: data.name,
            from: data.from,
            to: data.to,
            repeat,
            direction,
        });
    }
}
