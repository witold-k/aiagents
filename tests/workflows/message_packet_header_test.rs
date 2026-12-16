// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

fn octet() -> Vec<Cell<'static>> {
    vec![
        Cell {
            column: 0,
            width: 1,
            text: "0",
            id: "ordinal",
        },
        Cell {
            column: 1,
            width: 3,
            text: "priority",
            id: "priority",
        },
        Cell {
            column: 4,
            width: 5,
            text: "route tag",
            id: "route",
        },
    ]
}

#[test]
fn derives_bit_ranges_and_preserves_labels_in_either_axis_order() {
    for (bits, expected) in [
        ([7, 6, 5, 4, 3, 2, 1, 0], [(5, 3), (0, 5)]),
        ([0, 1, 2, 3, 4, 5, 6, 7], [(0, 3), (3, 5)]),
    ] {
        let header = decode_octet(0, &bits, octet()).unwrap();
        assert_eq!(header.ordinal_evidence, "ordinal");
        assert_eq!(header.fields[1].label, "route tag");
        assert_eq!(header.fields[1].evidence, "route");
        assert_eq!(
            header
                .fields
                .iter()
                .map(|field| (field.low_bit, field.width))
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn withholds_invalid_ordinals_gaps_overlaps_and_incomplete_rows() {
    let bits = [7, 6, 5, 4, 3, 2, 1, 0];
    assert!(decode_octet(1, &bits, octet()).is_none());
    for (column, width) in [(5, 4), (3, 6), (4, 4), (4, usize::MAX)] {
        let mut row = octet();
        row[2].column = column;
        row[2].width = width;
        assert!(decode_octet(0, &bits, row).is_none());
    }
}

#[test]
fn semantic_geometry_requires_full_distinct_coverage_at_zero_based_offsets() {
    use crate::workflows::message_semantics::valid_packet_geometry;
    let fields = decode_octet(0, &[7, 6, 5, 4, 3, 2, 1, 0], octet())
        .unwrap()
        .fields;
    assert!(valid_packet_geometry(1, &fields));
    assert!(!valid_packet_geometry(2, &fields));
    let mut tampered = fields.clone();
    tampered[0].byte_offset = 1;
    assert!(!valid_packet_geometry(1, &tampered));
    assert!(!valid_packet_geometry(2, &tampered));
    for (low_bit, width) in [(0, 3), (6, 3), (6, 2), (5, 0)] {
        let mut tampered = fields.clone();
        tampered[0].low_bit = low_bit;
        tampered[0].width = width;
        assert!(!valid_packet_geometry(1, &tampered));
    }
    let mut tampered = fields.clone();
    tampered[0].evidence = fields[1].evidence.clone();
    assert!(!valid_packet_geometry(1, &tampered));
}

#[test]
fn ambiguous_cell_citations_are_not_resolved_by_edge_order() {
    let graph = SemanticGraph {
        nodes: Vec::new(),
        edges: ["original", "conflict"]
            .into_iter()
            .map(|to| Edge {
                from: "cell".into(),
                to: to.into(),
                relation: EdgeKind::Evidence {
                    role: EvidenceRole::TableCell,
                    declaration: None,
                },
            })
            .collect(),
    };
    assert_eq!(TableGraph::new(&graph).cells["cell"], None);
}

#[test]
fn malformed_header_selection_gets_one_focused_request_and_original_grid_audit() {
    let source = concat!(
        "Packet payload length includes its final marker.\n\n",
        "<table>\n",
        "<tr><th>Octet</th><th>7</th><th>6</th><th>5</th><th>4</th><th>3</th><th>2</th><th>1</th><th>0</th></tr>\n",
        "<tr><td>0</td><td colspan=\"3\">priority</td><td colspan=\"5\">route tag</td></tr>\n",
        "<tr><td>1</td><td colspan=\"8\">payload</td></tr>\n",
        "</table>\n",
    );
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let layout = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
    let table = &layout[0];
    let mut builder = Builder::default();
    builder.table("packet-diagram", table, source).unwrap();
    let graph = builder.finish();
    let graph_view = TableGraph::new(&graph);
    let diagrams = vec![
        graph_view
            .diagram("packet-diagram", &table.source_span)
            .unwrap(),
    ];
    let shared = Record {
        evidence: BTreeSet::new(),
        requires: BTreeSet::new(),
        finding: Finding::ModelSupported {
            fact: Fact::LengthDelimitedPayload {
                encoding: "ASCII".into(),
                terminator: 30,
                length_includes_terminator: true,
            },
        },
    };
    let offer = Offer {
        source,
        graph: graph_view,
        shared: &shared,
        diagrams,
    };
    let mut issues = Vec::new();
    let review = offer
        .interpret_with(&mut issues, |prompt, context| {
            assert!(context.contains("route tag"));
            Ok::<_, ()>(match prompt {
                SELECT => "{".into(),
                SELECT_RECOVERY => r#"{"candidate":1,"payload_starts_at":1}"#.into(),
                AUDIT => r#"{"entailed":true}"#.into(),
                _ => panic!("unexpected header review"),
            })
        })
        .unwrap();
    let record = &review.records[RECORD];
    assert!(matches!(
        record.finding.supported_fact(),
        Some(Fact::PacketHeader { byte_count: 1, .. })
    ));
    assert!(offer.supports_record(record));
    assert_eq!(issues, ["packet_header/1/invalid_json"]);
}
