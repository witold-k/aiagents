// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn catalogue_origins_preserve_distinct_reviewed_names_and_reject_forged_bytes() {
    let source = "Écho.2 écho.2 Écho.2";
    let mut nodes = Vec::new();
    let mut index = serde_json::Map::new();
    for (i, (start, name)) in source
        .match_indices("Écho.2")
        .chain(source.match_indices("écho.2"))
        .enumerate()
    {
        let span = start..start + name.len();
        let evidence = format!("evidence:{}:{}", span.start, span.end);
        let id = format!("declaration:{start}");
        nodes.push(json!({"id":evidence,"kind":"evidence","span":span,"quote":name}));
        nodes.push(json!({"id":id,"kind":"declaration","identity_conflict":false,"category_disagreement":true,"alternatives":[
            {"name":name,"origin":"reviewed_original_catalogue","name_evidence":evidence},
            {"name":"unreviewed","origin":"extracted_assertion","name_evidence":evidence}
        ]}));
        index.insert(
            format!("entity:{i}"),
            json!({"identity":"resolved","declarations":[id]}),
        );
    }
    let mut ir = json!({"graph":{"nodes":nodes},"message_index":index});
    let names = catalogue(&ir, source).unwrap();
    assert_eq!(names["Écho.2"].len(), 2);
    assert_eq!(names["écho.2"].len(), 1);
    assert!(!names.contains_key("unreviewed"));
    assert_ne!(
        names["Écho.2"][0]["original"],
        names["Écho.2"][1]["original"]
    );
    assert_eq!(names["Écho.2"][0]["category_disagreement"], true);
    ir["graph"]["nodes"][0]["span"]["start"] = json!(1);
    assert!(catalogue(&ir, source).is_err());
}
