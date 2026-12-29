// SPDX-License-Identifier: Apache-2.0

//! Independent comparison with the four original, ordered field-review exchanges.
use super::{
    atomic_two_stage::content,
    field_publication::OWNER,
    fixtures::{Result, copy_tree, inventory, output_directory, read, run, sha, write},
    historical_records::evidence,
    metrics::{integer, load_master, text},
    revf_oracle::SOURCE,
    structural_publication::check,
};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const SUBJECT: &str = "message_semantic:entity:120709";

fn check_exchange(
    source: &str,
    assessment: &Value,
    archive: &Path,
    position: usize,
) -> Result<Value> {
    let turn = 495 + position;
    let request = archive.join(format!("{turn:05}.request.json"));
    let reply = archive.join(format!("{turn:05}.reply.json"));
    let raw = read(&request)?;
    let message = text(&raw["messages"][0]["content"])?;
    let (_, context) = message
        .split_once("\n=== CONTEXT ===\n")
        .ok_or("Missing original review context")?;
    let (context, proposal) = context
        .rsplit_once("\nProposed field: ")
        .ok_or("Missing original reviewed proposal")?;
    let normalized: Value = serde_json::from_str(proposal)?;
    let excerpts: Value = serde_json::from_str(context.lines().next().ok_or("Missing excerpts")?)?;
    let originals = excerpts["numbered_excerpts"]
        .as_array()
        .ok_or("Missing numbered excerpts")?;
    let citations = assessment["numbered_evidence"]
        .as_object()
        .ok_or("Missing original occurrence map")?;
    check(citations.len() == originals.len(), "review excerpt count")?;
    for excerpt in originals {
        let n = integer(&excerpt["n"])?.to_string();
        let (_, _, quote) = evidence(
            source,
            text(citations.get(&n).ok_or("Missing original excerpt number")?)?,
        )?;
        check(
            excerpt["text"] == quote,
            "archived excerpt does not resolve at the stored original occurrence",
        )?;
    }
    for id in [
        "evidence:120709:120710",
        "evidence:121807:121957",
        "evidence:121975:122584",
    ] {
        check(
            citations.values().any(|e| e == id),
            "missing operative owner or continuation witness",
        )?;
    }
    let raw_reply = read(&reply)?;
    let answer = content(&raw_reply["choices"][0]).ok_or("Incomplete original review response")?;
    check(
        assessment["position"] == position
            && normalized == assessment["proposal"]
            && normalized["at"] == position
            && normalized["evidence"] == json!([2, 6])
            && citations.get("2").and_then(Value::as_str) == Some("evidence:120689:121799")
            && citations.get("6").and_then(Value::as_str) == Some("evidence:121243:121789")
            && assessment["reply"] == answer
            && serde_json::from_str::<Value>(answer)? == json!({"entailed":position == 0})
            && assessment["inference_profile"] == "v2/9581e16cc2dfe6a1/7576e0a84c7bbed5",
        "original proposal, scope, profile or review decision differs",
    )?;
    Ok(
        json!({"turn":turn,"request_sha256":sha(&request)?,"reply_sha256":sha(&reply)?,
        "numbered_excerpts":originals.len(),"original_proposal":normalized,"original_reply":answer,
        "prompt_tokens":raw_reply["usage"]["prompt_tokens"], "output_tokens":raw_reply["usage"]["completion_tokens"]}),
    )
}

pub(super) fn qualify(
    tool: &str,
    doc: &Path,
    master: &Path,
    archive: &Path,
    output: &Path,
) -> Result<()> {
    let out = output_directory(output)?;
    check(sha(doc)? == SOURCE, "Revision F source identity")?;
    let original_files = inventory(master)?;
    let original = load_master(master)?;
    check(
        original.source == fs::read_to_string(doc)?,
        "self-contained source bytes",
    )?;
    let ir = original.ir;
    let set = &ir["position_reviews"];
    let receipts = set["owners"][OWNER]
        .as_array()
        .ok_or("Missing ordinary positional decisions")?;
    check(
        ir["schema_version"] == 21
            && set["strategy"] == "wide_outgoing_positional_field_v1"
            && receipts.len() == 4,
        "expected four originally evaluated positions",
    )?;
    let exchanges = receipts
        .iter()
        .enumerate()
        .map(|(i, a)| check_exchange(&original.source, a, archive, i))
        .collect::<Result<Vec<_>>>()?;
    let accepted = &ir["message_semantics"][format!("{SUBJECT}:location_valid")];
    check(
        accepted["evidence"] == json!(["evidence:120689:121799", "evidence:121243:121789"])
            && accepted["finding"]["fact"]["binding"] == json!({"kind":"position","index":0})
            && accepted["finding"]["fact"]["value"]
                == json!({"kind":"integer_enumeration","values":[0,1]}),
        "accepted field truth table",
    )?;
    let copy = out.join("master");
    copy_tree(master, &copy)?;
    let manifest = copy.join("manifest.json");
    let index = read(&manifest)?;
    let component_path = copy.join(text(&index["messages"][OWNER])?);
    let component = read(&component_path)?;
    check(
        component["schema_version"] == 2
            && component["position_reviews"]["strategy"] == set["strategy"]
            && component["position_reviews"]["source"] == "source.json"
            && component["position_reviews"]["decisions"] == set["owners"][OWNER],
        "owner projection disagrees with source review receipts",
    )?;
    let original_ir = copy.join(text(&index["semantic_ir"])?);
    let generate = |dest: &Path, log: &Path| {
        run(
            Command::new(tool)
                .arg("--generate-from-json")
                .arg(&manifest)
                .arg("--output")
                .arg(dest),
            log,
        )
    };
    check(
        generate(&out.join("ordinary-generated"), &out.join("ordinary.log"))? == 0,
        "ordinary master generation",
    )?;
    let mut partial_component = component.clone();
    partial_component["position_reviews"]["decisions"]
        .as_array_mut()
        .ok_or("Missing member decisions")?
        .pop();
    write(&component_path, &partial_component)?;
    let log = out.join("component.log");
    let dest = out.join("component-generated");
    let component_exit = generate(&dest, &log)?;
    check(
        component_exit != 0
            && !dest.exists()
            && fs::read_to_string(log)?.contains("Message JSON differs from the authoritative IR"),
        "omitted component decision",
    )?;
    fs::copy(
        master.join(text(&index["messages"][OWNER])?),
        &component_path,
    )?;
    let mut cases = Vec::new();
    for (position, receipt) in receipts.iter().enumerate().skip(1) {
        let field = &receipt["proposal"];
        let mut record = accepted.clone();
        let fact = &mut record["finding"]["fact"];
        fact["binding"]["index"] = json!(position);
        fact["value"] = json!({"kind":"logical_decimal"});
        fact["unit"] = field["unit"].clone();
        let mut changed = ir.clone();
        let id = format!("{SUBJECT}:{}", text(&field["id"])?);
        changed["message_semantics"][&id] = record;
        if position == 3 {
            let consequence = json!("evidence:121975:122584");
            let mut extended = changed.clone();
            extended["message_semantics"][&id]["evidence"]
                .as_array_mut()
                .ok_or("Missing original proposal citations")?
                .push(consequence.clone());
            cases.push((
                "extended-citations".into(),
                extended,
                "Extended positional citations have no affirmative review",
            ));
            let mut isolated = changed.clone();
            isolated["message_semantics"][&id]["evidence"] = json!([consequence]);
            cases.push((
                "consequence-only".into(),
                isolated,
                "Revised positional citations lack a unit witness",
            ));
            let mut dependency = changed.clone();
            dependency["message_semantics"][&id]["requires"]
                .as_array_mut()
                .ok_or("Missing field prerequisites")?
                .push(json!(format!("{SUBJECT}:location_valid")));
            cases.push((
                "rejected-claim-with-additional-dependency".into(),
                dependency,
                "Rejected positional proposal",
            ));
        }
        cases.push((
            format!("rejected-position-{position}"),
            changed,
            "Rejected positional proposal",
        ));
    }
    let mut partial = ir.clone();
    partial["position_reviews"]["owners"][OWNER]
        .as_array_mut()
        .ok_or("Missing receipt list")?
        .pop();
    cases.push((
        "missing-decision".into(),
        partial,
        "Invalid positional review set",
    ));
    let mut wrong = ir.clone();
    wrong["position_reviews"]["owners"][OWNER][3]["reply"] = json!(r#"{"entailed":true}"#);
    cases.push(("wrong-verdict".into(), wrong, "Invalid positional review"));
    let mut wrong = ir;
    wrong["position_reviews"]["owners"][OWNER][3]["numbered_evidence"]["6"] =
        json!("evidence:120689:121799");
    cases.push((
        "wrong-occurrence".into(),
        wrong,
        "Invalid positional review",
    ));
    let mut rejected = Vec::new();
    let mut changed_citations = Vec::new();
    for (label, changed, reason) in cases {
        write(&original_ir, &changed)?;
        let dest = out.join(format!("{label}-publication"));
        let publication_log = out.join(format!("{label}-publication.log"));
        let publication = run(
            Command::new(tool)
                .arg("--batch-json")
                .arg(doc)
                .arg(&original_ir)
                .arg(&dest),
            &publication_log,
        )?;
        let generated = out.join(format!("{label}-generated"));
        let master_log = out.join(format!("{label}-generation.log"));
        let generation = generate(&generated, &master_log)?;
        check(
            publication != 0
                && generation != 0
                && fs::read_to_string(publication_log)?.contains(reason)
                && fs::read_to_string(master_log)?.contains(reason)
                && !dest.exists()
                && !generated.exists(),
            &format!("{label}: both public readers must reject the claim before publishing"),
        )?;
        let result = json!({"case":label,"publication_exit":publication,"generation_exit":generation,"diagnostic":reason});
        if matches!(label.as_str(), "extended-citations" | "consequence-only") {
            changed_citations.push(result);
        } else {
            rejected.push(result);
        }
    }
    check(
        original_files == inventory(master)?,
        "original master changed",
    )?;
    write(
        &out.join("results.json"),
        &json!({"source_sha256":SOURCE,"manifest_sha256":sha(&master.join("manifest.json"))?,
        "original_exchanges":exchanges,"accepted_location_valid":true,"ordinary_generation_exit":0,"rejections":rejected,"changed_citations":changed_citations,"component_omission_exit":component_exit,"original_master_files":original_files.len()}),
    )
}

pub(super) fn compare(
    old_master: &Path,
    old_generated: &Path,
    new_master: &Path,
    new_generated: &Path,
    output: &Path,
) -> Result<()> {
    let output = output_directory(output)?;
    let old = load_master(old_master)?;
    let mut new = load_master(new_master)?;
    check(
        old.source == new.source && super::metrics::sha_bytes(new.source.as_bytes())? == SOURCE,
        "matched original source",
    )?;
    check(
        super::field_publication::collection(old_master)?
            == super::field_publication::collection(new_master)?,
        "source, policy, component membership or snapshot alias changed",
    )?;
    let receipts = new
        .ir
        .as_object_mut()
        .ok_or("Missing IR")?
        .remove("position_reviews")
        .ok_or("Missing decisions")?;
    let owners = receipts["owners"]
        .as_object()
        .ok_or("Missing review owners")?;
    check(
        owners.len() == 1
            && owners
                .get(OWNER)
                .and_then(Value::as_array)
                .is_some_and(|r| r.len() == 4),
        "reviewed owner or decision count",
    )?;
    check(
        old.ir["schema_version"] == 20 && new.ir["schema_version"] == 21,
        "review schema",
    )?;
    new.ir["schema_version"] = old.ir["schema_version"].clone();
    check(
        old.ir == new.ir,
        "records, graph, index or original document changed",
    )?;
    let old_index = read(&old_master.join("manifest.json"))?;
    let new_index = read(&new_master.join("manifest.json"))?;
    let members = old_index["messages"]
        .as_object()
        .ok_or("Missing message components")?;
    for (id, member) in members {
        let old_path = old_master.join(text(member)?);
        let new_path = new_master.join(text(&new_index["messages"][id])?);
        if id != OWNER {
            check(
                sha(&old_path)? == sha(&new_path)?,
                "unrelated message member changed",
            )?;
            continue;
        }
        let original = read(&old_path)?;
        let mut current = read(&new_path)?;
        let projection = current
            .as_object_mut()
            .ok_or("Invalid component")?
            .remove("position_reviews");
        check(
            projection
                == Some(
                    json!({"source":"source.json","strategy":receipts["strategy"],"decisions":owners[id]}),
                )
                && original["schema_version"] == 1
                && current["schema_version"] == 2,
            "component review projection",
        )?;
        current["schema_version"] = original["schema_version"].clone();
        check(
            original == current,
            "existing owner fields or witnesses changed",
        )?;
    }
    super::field_publication::check_generation(old_generated, new_generated, 0)?;
    let before = read(&old_generated.join("manifest.json"))?;
    let after = read(&new_generated.join("manifest.json"))?;
    let package = super::structural_publication::package(old_master, old_generated, &before)?;
    check(
        package == super::structural_publication::package(new_master, new_generated, &after)?,
        "generated runtime, APIs, tests or non-snapshot metadata changed",
    )?;
    let scopes = super::field_history::verified_scopes(&after);
    check(scopes.len() == 13, "verified scopes")?;
    write(
        &output.join("results.json"),
        &json!({"source_sha256":SOURCE,"old_manifest_sha256":sha(&old_master.join("manifest.json"))?,
        "new_manifest_sha256":sha(&new_master.join("manifest.json"))?, "typed_semantic_records":new.ir["message_semantics"].as_object().map(|r|r.len()),
        "new_semantic_properties":0,"new_recorded_decisions":4,"unchanged_owner_components":members.len()-1,
        "unchanged_package_files":package.0.len(),"verified_scopes":scopes, "scope_status_counts":after["scope_status_counts"],"counts":after["counts"]}),
    )
}
