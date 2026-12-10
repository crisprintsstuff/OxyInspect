use oxyinspect::Severity;
use oxyinspect::mesh::{Format, Report};

#[test]
fn obj_counts_polygons_uvs_and_relative_indices_in_file_units() {
    let report = Report::inspect(
        b"mtllib board.mtl\r\nv 0 0 0 1 0 0\nv 2 0 0\nv 2 3 0\nv 0 3 0\n\
          vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nvn 0 0 1\n\
          f -4/1/1 -3/2/1 \\\n -2/3/1 -1/4/1 # quad\nf 1//1 2//1 3//1\n",
        Format::Obj,
    )
    .unwrap();
    assert_eq!(report.vertices, Some(4));
    assert_eq!(report.faces, 2);
    assert_eq!(report.triangles, 3);
    assert_eq!(report.faces_with_uvs, Some(1));
    assert_eq!(report.dimensions, Some([2.0, 3.0, 0.0]));
    assert_eq!(report.findings[0].severity, Severity::Warning);
    assert!(report.findings[0].message.contains("MTL"));
}

#[test]
fn obj_rejects_bad_indices_and_nonfinite_vertices() {
    let report = Report::inspect(
        b"v 0 0 0\nv 1 0 0\nv 0 1 NaN\nf 0 2 3\nf -4 -2 -1\nf 1/2 2 3\nf 1/ 2 3\n",
        Format::Obj,
    )
    .unwrap();
    assert_eq!(report.faces, 0);
    assert_eq!(
        report
            .findings
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .count(),
        5
    );
}

#[test]
fn binary_stl_takes_precedence_even_with_a_solid_header() {
    let mut bytes = vec![0; 80];
    bytes[..5].copy_from_slice(b"solid");
    bytes.extend(2_u32.to_le_bytes());
    for points in [
        [[0.0_f32, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 5.0, 0.0]],
        [[0.0; 3]; 3],
    ] {
        for value in [0.0_f32, 0.0, 1.0]
            .into_iter()
            .chain(points.into_iter().flatten())
        {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend([0, 0]);
    }
    let report = Report::inspect(&bytes, Format::Stl).unwrap();
    assert_eq!(report.encoding, "Binary");
    assert_eq!(report.triangles, 2);
    assert_eq!(report.dimensions, Some([4.0, 5.0, 0.0]));
    assert!(report.findings[0].message.contains("zero-area"));
    assert!(Report::inspect(&bytes[..bytes.len() - 1], Format::Stl).is_err());
}

#[test]
fn ascii_stl_validates_facet_structure() {
    let text = "solid example\nfacet normal 0 0 1\n outer  loop\n vertex 0 0 0\n vertex 1 0 0\n vertex 0 1 0\n endloop\nendfacet\nendsolid example\n";
    let report = Report::inspect(text.as_bytes(), Format::Stl).unwrap();
    assert_eq!(report.encoding, "ASCII");
    assert_eq!(report.triangles, 1);
    assert!(report.findings.is_empty());
    assert!(Report::inspect(text.replace("endloop", "bad").as_bytes(), Format::Stl).is_err());
}
