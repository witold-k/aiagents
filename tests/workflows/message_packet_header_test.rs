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
