use oxyinspect::Severity;
use oxyinspect::atlas::Atlas;
use oxyinspect::glb::{Profile, Report};
use serde_json::{Value, json};

const PNG: &[u8] = include_bytes!("../assets/hover-atlas.png");
const PACK: &[u8] = include_bytes!("../assets/hover-atlas.json");
const GLB: &[u8] = include_bytes!("../assets/triangle.glb");

#[test]
fn oxypack_preserves_hash_order_trim_and_tag_directions() {
    let atlas = Atlas::decode(PNG, PACK, Some("hover-atlas.png")).unwrap();
    assert!(atlas.findings.is_empty());
    assert_eq!(atlas.size, [176, 46]);
    assert_eq!(
        atlas
            .frames
            .iter()
            .map(|frame| frame.name.as_str())
            .collect::<Vec<_>>(),
        ["hover-low", "hover-rise", "hover-high", "hover-fall"]
    );
    let first = &atlas.frames[0];
    assert_eq!([first.placement.x, first.placement.y], [2, 2]);
    assert_eq!(first.source_size, [38, 42]);
    assert_eq!(first.duration_ms, 170);
    assert_eq!(atlas.tags[0].sequence(), [0, 1, 2, 3]);
    assert_eq!(atlas.tags[1].sequence(), [0, 1, 2, 1]);
    assert_eq!(atlas.tags[1].repeat, 3);
}

#[test]
fn oxypixel_accepts_frame_arrays_and_reports_mismatched_files_and_tags() {
    let bad = json!({
        "frames": [
            {"filename": "first", "frame": {"x": 1, "y": 2, "w": 4, "h": 5}, "duration": 140},
            {"filename": "overflow", "frame": {"x": 4294967295_u32, "y": 1, "w": 4, "h": 5}}
        ],
        "meta": {
            "app": "OxyPixel", "image": "../unread.png", "size": {"w": 40, "h": 20},
            "frameTags": [
                {"name": "invalid range", "from": 0, "to": 2, "direction": "forward"},
                {"name": "bad frame", "from": 0, "to": 1, "direction": "forward"},
                {"name": "one frame", "from": 0, "to": 0, "direction": "pingpong_reverse"}
            ]
        }
    });
    let atlas = Atlas::decode(PNG, bad.to_string().as_bytes(), Some("hello.png")).unwrap();
    assert_eq!(atlas.frames[0].name, "first");
    assert_eq!(atlas.frames[0].duration_ms, 140);
    assert!(atlas.frames[0].previewable);
    assert!(!atlas.frames[1].previewable);
    assert_eq!(atlas.tags.len(), 1);
    assert_eq!(atlas.tags[0].sequence(), [0]);
    for (severity, message) in [
        (Severity::Warning, "files belong together"),
        (Severity::Error, "Metadata expects"),
        (Severity::Error, "extends outside the atlas"),
        (Severity::Error, "tag range"),
        (Severity::Warning, "includes an invalid frame"),
    ] {
        assert!(
            atlas
                .findings
                .iter()
                .any(|item| item.severity == severity && item.message.contains(message))
        );
    }
}

#[test]
fn malformed_atlas_inputs_return_errors() {
    assert!(Atlas::decode(PNG, b"{", None).is_err());
    assert!(Atlas::decode(&PNG[..24], PACK, None).is_err());
}

#[test]
fn glb_summary_keeps_optional_rig_checks_separate() {
    let report = Report::inspect(GLB).unwrap();
    assert_eq!(report.summary.meshes, 1);
    assert_eq!(report.summary.triangles, 1);
    assert_eq!(report.summary.dimensions_m, Some([1.0, 1.0, 0.0]));
    assert!(report.findings.is_empty());
    assert!(report.profile_findings(Profile::General).is_empty());
    assert_eq!(
        report.profile_findings(Profile::RiggedCharacter)[0].severity,
        Severity::Error
    );
    assert_eq!(
        report.profile_findings(Profile::Garment)[0].severity,
        Severity::Warning
    );
}

#[test]
fn glb_uses_scene_transforms_and_reports_required_extensions() {
    let data = fixture(json!({
        "asset": {"version": "2.0"},
        "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": [{"scale": [2, 3, 4], "children": [1]}, {"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "mode": 5}]}],
        "accessors": [{"count": 4, "min": [-1, 0, 0], "max": [1, 2, 3]}],
        "extensionsUsed": ["EXT_meshopt_compression"],
        "extensionsRequired": ["EXT_meshopt_compression"],
        "buffers": [{"byteLength": 72, "extensions": {"EXT_meshopt_compression": {"fallback": true}}}]
    }));
    let report = Report::inspect(&data).unwrap();
    assert_eq!(report.summary.triangles, 2);
    assert!(
        report
            .findings
            .iter()
            .all(|item| item.severity != Severity::Error)
    );
    assert_eq!(report.summary.dimensions_m, Some([4.0, 6.0, 12.0]));
    assert!(
        report
            .findings
            .iter()
            .any(|item| item.severity == Severity::Warning
                && item.message.contains("EXT_meshopt_compression"))
    );
}

#[test]
fn glb_detects_skinned_mesh_and_checks_bad_scene_references() {
    let mut json = json!({
        "asset": {"version": "2.0"},
        "scenes": [{"nodes": [0, 1]}],
        "nodes": [{"mesh": 0, "skin": 0}, {}],
        "skins": [{"joints": [1]}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2}}]}],
        "accessors": [{"count": 3, "min": [0, 0, 0], "max": [1, 1, 1]}, {"count": 3}, {"count": 3}]
    });
    let report = Report::inspect(&fixture(json.clone())).unwrap();
    assert_eq!(report.summary.joints, 1);
    assert_eq!(report.summary.skinned_nodes, 1);
    assert!(report.profile_findings(Profile::RiggedCharacter).is_empty());

    json["nodes"][0]["children"] = json!([0, 5]);
    json["skins"][0]["joints"] = json!([6]);
    let report = Report::inspect(&fixture(json)).unwrap();
    assert_eq!(report.summary.dimensions_m, None);
    assert_eq!(report.summary.skinned_nodes, 0);
    assert!(
        report
            .findings
            .iter()
            .any(|item| item.message.contains("more than once"))
    );
    assert!(
        report
            .findings
            .iter()
            .any(|item| item.message.contains("missing child"))
    );
}

#[test]
fn glb_checks_chunk_lengths_and_does_not_follow_external_resources() {
    for length in [0, 11, 14, GLB.len() - 1] {
        assert!(Report::inspect(&GLB[..length]).is_err());
    }
    let mut bad = GLB.to_vec();
    bad[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(Report::inspect(&bad).is_err());

    let report = Report::inspect(&fixture(json!({
        "asset": {"version": "2.0"},
        "buffers": [{"byteLength": 36}, {"byteLength": 8, "uri": "https://example.invalid/texture.bin"}],
        "bufferViews": [{"buffer": 1, "byteOffset": 4, "byteLength": 8}],
        "images": [{"uri": "../image.png"}]
    }))).unwrap();
    for text in [
        "embedded BIN chunk",
        "Buffer 1 references",
        "extends outside its buffer",
        "Image 0 references",
    ] {
        assert!(
            report
                .findings
                .iter()
                .any(|item| item.message.contains(text))
        );
    }
}

fn fixture(value: Value) -> Vec<u8> {
    let mut payload = serde_json::to_vec(&value).unwrap();
    payload.resize(payload.len().next_multiple_of(4), b' ');
    let size = u32::try_from(payload.len()).unwrap();
    let mut file = b"glTF".to_vec();
    file.extend(2_u32.to_le_bytes());
    file.extend((size + 20).to_le_bytes());
    file.extend(size.to_le_bytes());
    file.extend(b"JSON");
    file.extend(payload);
    file
}
