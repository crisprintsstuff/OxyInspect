//! Geometry summaries for Wavefront OBJ and ASCII or binary STL exports.

use std::path::Path;

use glam::DVec3;

use crate::{Finding, read_bounded};

const LIMIT: u64 = 512 * 1024 * 1024;

/// Supported mesh formats with no embedded unit convention.
#[derive(Clone, Copy, Debug)]
pub enum Format {
    Obj,
    Stl,
}

impl Format {
    /// Uppercase format label for reports.
    pub fn label(self) -> &'static str {
        match self {
            Self::Obj => "OBJ",
            Self::Stl => "STL",
        }
    }
}

/// A read-only geometry inspection. Bounds are expressed in file units.
pub struct Report {
    pub format: Format,
    pub encoding: &'static str,
    pub faces: usize,
    pub triangles: usize,
    pub vertices: Option<usize>,
    pub faces_with_uvs: Option<usize>,
    pub dimensions: Option<[f64; 3]>,
    pub findings: Vec<Finding>,
    pub omitted_findings: usize,
    bounds: Option<(DVec3, DVec3)>,
}

impl Report {
    /// Opens an OBJ or STL file without following any companion references.
    pub fn open(path: &Path, format: Format) -> Result<Self, String> {
        let bytes = read_bounded(path, LIMIT)
            .map_err(|err| format!("Could not read {}: {err}", format.label()))?;
        Self::inspect(&bytes, format)
    }

    /// Inspects an OBJ or STL from memory.
    pub fn inspect(bytes: &[u8], format: Format) -> Result<Self, String> {
        if bytes.len() as u64 > LIMIT {
            return Err("Mesh exceeds the 512 MiB inspection limit.".into());
        }
        let mut report = Self {
            format,
            encoding: "Text",
            faces: 0,
            triangles: 0,
            vertices: None,
            faces_with_uvs: None,
            dimensions: None,
            findings: Vec::new(),
            omitted_findings: 0,
            bounds: None,
        };
        match format {
            Format::Obj => report.obj(bytes)?,
            Format::Stl => report.stl(bytes)?,
        }
        report.dimensions = report.bounds.and_then(|(min, max)| {
            let size = max - min;
            size.is_finite().then(|| size.to_array())
        });
        if report.faces == 0 {
            report.add(Finding::warning("No polygon faces found."));
        }
        Ok(report)
    }

    fn add(&mut self, finding: Finding) {
        if self.findings.len() < 100 {
            self.findings.push(finding);
        } else {
            self.omitted_findings += 1;
        }
    }

    fn point(&mut self, point: DVec3) {
        self.bounds = Some(self.bounds.map_or((point, point), |(min, max)| {
            (min.min(point), max.max(point))
        }));
    }

    fn obj(&mut self, bytes: &[u8]) -> Result<(), String> {
        let text = std::str::from_utf8(bytes)
            .map_err(|_| "Could not read OBJ as UTF-8 text.")?
            .trim_start_matches('\u{feff}');
        let mut totals = [0; 3];
        for (_, line) in ObjLines::new(text) {
            let mut words = line.split_whitespace();
            match words.next() {
                Some("v") => totals[0] += 1,
                Some("vt") => totals[1] += 1,
                Some("vn") => totals[2] += 1,
                _ => {}
            }
        }
        self.vertices = Some(totals[0]);
        let mut seen = [0; 3];
        let mut with_uvs = 0;
        let mut references_materials = false;
        for (number, line) in ObjLines::new(text) {
            let mut words = line.split_whitespace();
            match words.next() {
                Some("v") => {
                    seen[0] += 1;
                    if let Some(point) = vector(&mut words) {
                        self.point(point);
                    } else {
                        self.add(Finding::error(format!(
                            "Line {number}: invalid vertex coordinates."
                        )));
                    }
                }
                Some("vt") => {
                    seen[1] += 1;
                    let count = words.clone().count();
                    if !(1..=3).contains(&count) || words.any(|word| finite(word).is_none()) {
                        self.add(Finding::error(format!(
                            "Line {number}: invalid texture coordinates."
                        )));
                    }
                }
                Some("vn") => {
                    seen[2] += 1;
                    if vector(&mut words).is_none() || words.next().is_some() {
                        self.add(Finding::error(format!(
                            "Line {number}: invalid normal coordinates."
                        )));
                    }
                }
                Some("mtllib") => references_materials = true,
                Some("f") => {
                    let mut count = 0;
                    let mut valid = true;
                    let mut uv = true;
                    for word in words {
                        let mut fields = word.split('/');
                        let vertex = fields.next().unwrap_or_default();
                        let texture = fields.next();
                        let normal = fields.next();
                        count += 1;
                        uv &= texture.is_some_and(|value| !value.is_empty());
                        valid &= index_exists(vertex, totals[0], seen[0])
                            && texture.is_none_or(|value| {
                                if value.is_empty() {
                                    normal.is_some()
                                } else {
                                    index_exists(value, totals[1], seen[1])
                                }
                            })
                            && normal.is_none_or(|value| index_exists(value, totals[2], seen[2]))
                            && fields.next().is_none();
                    }
                    if !valid || count < 3 {
                        self.add(Finding::error(format!("Line {number}: face needs at least three corners with valid vertex, UV, and normal indices where specified.")));
                    } else {
                        self.faces += 1;
                        self.triangles += count - 2;
                        with_uvs += usize::from(uv);
                    }
                }
                _ => {}
            }
        }
        self.faces_with_uvs = Some(with_uvs);
        if references_materials {
            self.add(Finding::warning("This OBJ references a material library. Include its MTL and any textures in the handoff."));
        }
        Ok(())
    }

    fn stl(&mut self, bytes: &[u8]) -> Result<(), String> {
        let binary_count = bytes.get(80..84).and_then(|count| {
            let count = u32::from_le_bytes(count.try_into().ok()?) as usize;
            (count.checked_mul(50)?.checked_add(84)? == bytes.len()).then_some(count)
        });
        let mut degenerate = 0;
        if binary_count.is_some() {
            self.encoding = "Binary";
            for (index, facet) in bytes[84..].as_chunks::<50>().0.iter().enumerate() {
                let mut values = facet[..48]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|value| f64::from(f32::from_le_bytes(*value)));
                let normal = DVec3::new(
                    values.next().unwrap_or_default(),
                    values.next().unwrap_or_default(),
                    values.next().unwrap_or_default(),
                );
                let vertices = std::array::from_fn(|_| {
                    DVec3::new(
                        values.next().unwrap_or_default(),
                        values.next().unwrap_or_default(),
                        values.next().unwrap_or_default(),
                    )
                });
                if normal.is_finite() && vertices.iter().all(|vertex| vertex.is_finite()) {
                    degenerate += usize::from(self.facet(vertices));
                } else {
                    self.add(Finding::error(format!(
                        "Facet {}: non-finite normal or vertex.",
                        index + 1
                    )));
                }
            }
        } else {
            self.encoding = "ASCII";
            let text = std::str::from_utf8(bytes).map_err(|_| invalid_stl())?;
            let mut lines = text
                .trim_start_matches('\u{feff}')
                .lines()
                .enumerate()
                .filter_map(|(index, line)| {
                    let line = line.trim();
                    (!line.is_empty()).then_some((index + 1, line))
                })
                .peekable();
            if !lines
                .peek()
                .is_some_and(|(_, line)| line.split_whitespace().next() == Some("solid"))
            {
                return Err(invalid_stl());
            }
            while lines.peek().is_some() {
                let (_, solid) = stl_line(&mut lines)?;
                if solid.split_whitespace().next() != Some("solid") {
                    return Err("Expected a solid header in ASCII STL.".into());
                }
                loop {
                    let (line, facet) = stl_line(&mut lines)?;
                    if facet.split_whitespace().next() == Some("endsolid") {
                        break;
                    }
                    let mut words = facet.split_whitespace();
                    if words.next() != Some("facet")
                        || words.next() != Some("normal")
                        || vector(&mut words).is_none()
                        || words.next().is_some()
                    {
                        return Err(format!(
                            "Line {line}: expected an STL facet normal with three finite coordinates."
                        ));
                    }
                    stl_words(&mut lines, &["outer", "loop"])?;
                    let mut points = [DVec3::ZERO; 3];
                    for point in &mut points {
                        let (line, vertex) = stl_line(&mut lines)?;
                        let mut words = vertex.split_whitespace();
                        if words.next() == Some("vertex")
                            && let Some(value) = vector(&mut words)
                            && words.next().is_none()
                        {
                            *point = value;
                        } else {
                            return Err(format!(
                                "Line {line}: expected an STL vertex with three finite coordinates."
                            ));
                        }
                    }
                    stl_words(&mut lines, &["endloop"])?;
                    stl_words(&mut lines, &["endfacet"])?;
                    degenerate += usize::from(self.facet(points));
                }
            }
        }
        if degenerate > 0 {
            self.add(Finding::warning(format!(
                "{degenerate} zero-area triangles found."
            )));
        }
        Ok(())
    }

    fn facet(&mut self, [a, b, c]: [DVec3; 3]) -> bool {
        self.faces += 1;
        self.triangles += 1;
        for point in [a, b, c] {
            self.point(point);
        }
        let ab = b - a;
        let ac = c - a;
        let scale = ab.abs().max(ac.abs()).max_element();
        scale == 0.0 || (ab / scale).cross(ac / scale) == DVec3::ZERO
    }
}

fn invalid_stl() -> String {
    "Invalid STL header or binary length. Check that the export finished and try exporting again."
        .into()
}

fn stl_line<'a>(
    lines: &mut impl Iterator<Item = (usize, &'a str)>,
) -> Result<(usize, &'a str), String> {
    lines
        .next()
        .ok_or_else(|| "Unexpected end of ASCII STL.".into())
}

fn stl_words<'a>(
    lines: &mut impl Iterator<Item = (usize, &'a str)>,
    expected: &[&str],
) -> Result<(), String> {
    let (number, line) = stl_line(lines)?;
    if line.split_whitespace().eq(expected.iter().copied()) {
        Ok(())
    } else {
        Err(format!("Line {number}: expected {}.", expected.join(" ")))
    }
}

fn index_exists(value: &str, total: usize, seen: usize) -> bool {
    match value.parse::<i64>() {
        Ok(index) if index > 0 => index as u64 <= total as u64,
        Ok(index) if index < 0 => index.unsigned_abs() <= seen as u64,
        _ => false,
    }
}

fn finite(word: &str) -> Option<f64> {
    word.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn vector<'a>(words: &mut impl Iterator<Item = &'a str>) -> Option<DVec3> {
    Some(DVec3::new(
        finite(words.next()?)?,
        finite(words.next()?)?,
        finite(words.next()?)?,
    ))
}

struct ObjLines<'a>(std::iter::Enumerate<std::str::Lines<'a>>);

impl<'a> ObjLines<'a> {
    fn new(text: &'a str) -> Self {
        Self(text.lines().enumerate())
    }
}

impl<'a> Iterator for ObjLines<'a> {
    type Item = (usize, std::borrow::Cow<'a, str>);

    fn next(&mut self) -> Option<Self::Item> {
        let clean = |line: &'a str| {
            line.split_once('#')
                .map_or(line, |(head, _)| head)
                .trim_end()
        };
        let (index, first) = self.0.next()?;
        let first = clean(first);
        let mut current = first;
        let mut joined = String::new();
        while let Some(part) = current.strip_suffix('\\') {
            joined.push_str(part);
            joined.push(' ');
            current = self.0.next().map_or("", |(_, line)| clean(line));
        }
        if joined.is_empty() {
            return Some((index + 1, first.into()));
        }
        joined.push_str(current);
        Some((index + 1, joined.into()))
    }
}
