// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::loss_reference::Subject;

const DOCUMENT: &str = "A length km\nB length cm\nmode 1 open\nshort OK";
fn at(token: &str) -> Span {
    let a = DOCUMENT.find(token).unwrap();
    [a, a + token.len()]
}
fn finding(f: Value, ref_id: &str) -> Value {
    json!({"finding":{"status":"structural","fact":f},"evidence":[ref_id]})
}
fn graph() -> Value {
    let mut nodes = Vec::new();
    let mut index = serde_json::Map::new();
    let mut records = serde_json::Map::new();
    for (name, unit) in [("A", "km"), ("B", "cm")] {
        let span = at(name);
        let owner = format!("entity:private-{name}");
        let d = format!("d-{name}");
        let n = format!("n-{name}");
        nodes.push(
            json!({"id":n,"kind":"evidence","span":{"start":span[0],"end":span[1]},"quote":name}),
        );
        nodes.push(
            json!({"id":d,"kind":"declaration","alternatives":[{"name":name,"name_evidence":n}]}),
        );
        index.insert(owner.clone(), json!({"declarations":[d]}));
        let id = format!("message_semantic:{owner}:length");
        records.insert(id,finding(json!({"kind":"parameter","binding":{"kind":"key","name":"length","separator":"="},"value":{"kind":"logical_integer"},"unit":unit}),unit));
    }
    for (id, s) in [
        ("km", "km"),
        ("cm", "cm"),
        ("meaning", "1 open"),
        ("short", "short OK"),
    ] {
        let span = at(s);
        nodes.push(
            json!({"kind":"evidence","id":id,"quote":s,"span":{"start":span[0],"end":span[1]}}),
        );
    }
    records.insert(
        "message_semantic:entity:private-A:mode".into(),
        finding(
            json!({"kind":"parameter","binding":{"kind":"key","name":"mode","separator":"="}}),
            "meaning",
        ),
    );
    records.insert("message_semantic:entity:private-A:labels".into(),finding(json!({"kind":"enumeration_meanings","parameter":"message_semantic:entity:private-A:mode","labels":{"1":"open"}}),"meaning"));
    records.insert(
        "message_semantic:syntax".into(),
        finding(
            json!({"kind":"text_wire_syntax","short":"continue_without_value"}),
            "short",
        ),
    );
    json!({"graph":{"nodes":nodes},"message_index":index,"message_semantics":records})
}

fn property(owner: &str, binding: &str, k: &str, expected: &str, w: &str) -> Property {
    Property {
        subject: Subject {
            owner: owner.into(),
            branch: "-".into(),
            binding: binding.into(),
            property: k.into(),
            expected: expected.into(),
        },
        declaration: (owner != "shared").then(|| at(owner)),
        direction: "fixture".into(),
        equivalent_wording: Vec::new(),
        witnesses: vec![at(w)],
    }
}

fn result(ir: &Value, p: &Property) -> &'static str {
    let typed = Records::new(ir, DOCUMENT);
    let joined = p
        .declaration
        .map_or_else(Vec::new, |s| typed.owners(s, &p.subject.owner));
    let m = typed.matches(p, &joined);
    first(p, joined.len(), &m, &m, true, false, &Delivery::default())
}

#[test]
fn remove_one_owner_field_enum_meaning_or_shared_clause_from_independent_reference() {
    let original = graph();
    let props = [
        property("A", "length", "unit", "km", "km"),
        property("B", "length", "unit", "cm", "cm"),
        property("A", "mode", "meaning.1", "open", "1 open"),
        property("shared", "@", "receive_short", "tolerate", "short OK"),
    ];
    for p in &props {
        assert_eq!(result(&original, p), "retained in typed master");
    }
    for (i, key) in [
        (0, "message_semantic:entity:private-A:length"),
        (2, "message_semantic:entity:private-A:labels"),
        (3, "message_semantic:syntax"),
    ] {
        let mut changed = original.clone();
        changed["message_semantics"]
            .as_object_mut()
            .unwrap()
            .remove(key)
            .unwrap();
        let outcomes: Vec<_> = props.iter().map(|p| result(&changed, p)).collect();
        assert_eq!(outcomes[i], "unobservable acquisition to typed IR");
        assert_eq!(
            outcomes
                .iter()
                .filter(|&&s| s != "retained in typed master")
                .count(),
            1
        );
    }
    let mut changed = original;
    changed["message_index"]
        .as_object_mut()
        .unwrap()
        .remove("entity:private-A");
    assert_eq!(result(&changed, &props[0]), "catalogue owner missing");
}

#[test]
fn changed_unit_misassignment_and_swaps_are_visible_with_constant_totals() {
    let mut ir = graph();
    let a = property("A", "length", "unit", "km", "km");
    let id = "message_semantic:entity:private-A:length";
    ir["message_semantics"][id]["finding"]["fact"]["unit"] = json!("m");
    assert_eq!(result(&ir, &a), "typed value differs at cited occurrence");
    let mut ir = graph();
    let map = ir["message_semantics"].as_object_mut().unwrap();
    let first = map.remove(id).unwrap();
    let second = map
        .insert("message_semantic:entity:private-B:length".into(), first)
        .unwrap();
    map.insert(id.into(), second);
    assert_eq!(
        result(&ir, &a),
        "possible misassignment; compare original owner"
    );
    assert_eq!(
        result(&ir, &property("B", "length", "unit", "cm", "cm")),
        "possible misassignment; compare original owner"
    );
}

#[test]
fn right_value_in_another_occurrence_or_branch_is_not_grounded() {
    let mut ir = graph();
    let mut p = property("A", "length", "unit", "km", "km");
    p.subject.branch = "warp".into();
    assert_eq!(result(&ir, &p), "branch-specific interpretation unresolved");
    p.subject.branch = "-".into();
    ir["message_semantics"]["message_semantic:entity:private-A:length"]["evidence"] = json!(["cm"]);
    assert_eq!(result(&ir, &p), "matching typed value without this witness");
}

#[test]
fn matching_source_interval_and_contrary_parameter_are_both_reported() {
    let mut ir = graph();
    let id = "message_semantic:entity:private-A:length";
    ir["message_semantics"][id]["finding"]["fact"]["value"] =
        json!({"kind":"integer_enumeration","values":[-4,7]});
    let interval = "message_semantic:entity:private-A:documented";
    let p = property("A", "length", "range", "-4..7", "km");
    assert_eq!(result(&ir, &p), "typed value differs at cited occurrence");
    ir["message_semantics"][interval] = finding(
        json!({"kind":"documented_integer_interval","parameter":id,"minimum":-4,"maximum":7}),
        "km",
    );
    assert_eq!(result(&ir, &p), "retained with competing typed value");
}

#[test]
fn an_explicit_denial_requires_the_same_facet_and_an_independent_recovery_wins() {
    let p = property("A", "length", "unit", "km", "km");
    let empty = Matches::default();
    let mut delivered = Delivery::default();
    delivered
        .reviewed_facet
        .insert(12, ("cm".into(), false, "denied".into()));
    assert_eq!(
        first(&p, 1, &empty, &empty, true, true, &delivered),
        "source to typed IR unresolved"
    );
    delivered
        .reviewed_facet
        .insert(13, ("km".into(), true, "denied".into()));
    assert_eq!(
        first(&p, 1, &empty, &empty, true, true, &delivered),
        "matching facet in denied field; review to typed IR"
    );
    let recovered = Matches {
        supported: vec!["independent".into()],
        ..Default::default()
    };
    assert_eq!(
        first(&p, 1, &recovered, &recovered, true, true, &delivered),
        "retained in typed master"
    );
}

#[test]
fn persisted_verdict_with_stale_evidence_does_not_replace_missing_traffic() {
    let mut ir = graph();
    let subject = "entity:private-A";
    ir["position_reviews"]["owners"][subject] = json!([{"position":0,"proposal":{"at":0,"type":"integer","evidence":[1,2]},"numbered_evidence":{"1":"km","2":"missing"},"reply":"{\"entailed\":true}"}]);
    let p = property("A", "#0", "unit", "km", "km");
    let typed = Records::new(&ir, DOCUMENT);
    let observations = persisted(
        &ir,
        &[subject],
        &p,
        &Delivery::default(),
        &BTreeMap::new(),
        &typed,
    );
    assert_eq!(observations[0]["compatible_review_turns"], json!([]));
    assert_eq!(observations[0]["unresolved_evidence_numbers"], json!([2]));
    assert_eq!(
        observations[0]["provenance"],
        "stale or unresolved original citation"
    );
    assert_eq!(result(&ir, &p), "unobservable acquisition to typed IR");
}

#[test]
fn whole_position_and_indexed_hypotheses_do_not_detach_presence_or_range() {
    let whole = json!({"at":"whole","type":"decimal","optional":false,
        "condition":{"parameter":"mode","equals":"remote","otherwise":"forbidden"}});
    let observed = proposal_facet(&property("A", "#0", "presence", "required", "km"), &whole);
    assert_eq!(observed, Some(("conditional".into(), false)));
    let indexed = json!({"indexed_prefix":"sensor","minimum_index":2,"type":"integer"});
    assert_eq!(
        proposal_facet(
            &property("A", "sensor*", "lower_index", "2", "km"),
            &indexed
        ),
        Some(("2".into(), true))
    );
    assert_eq!(
        proposal_facet(
            &property("A", "sensor*", "upper_index", "unbounded", "km"),
            &indexed
        ),
        None
    );
    assert_eq!(
        proposal_facet(
            &property("A", "Sensor*", "binding", "present", "km"),
            &indexed
        ),
        None
    );
}
