// SPDX-License-Identifier: Apache-2.0

use super::{
    field_history::{master_folder, verified_scopes},
    fixtures::{Result, read, sha, write},
    loss_records::{Matches, Records, comparable, covers, span},
    loss_reference::{Property, Reference},
    loss_traffic::{Observation, observe},
    metrics::{entries, load_master, sha_bytes, text, values},
    source_atlas::{Span, union},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

fn sidecar(prefix: &str, name: &str) -> Result<Value> {
    if prefix == "-" {
        return Ok(Value::Null);
    }
    read(Path::new(&format!("{prefix}.{name}.json")))
}

fn field_binding(f: &Value) -> Option<String> {
    if let Some(at) = f["at"].as_u64() {
        return Some(format!("#{at}"));
    }
    if f["at"] == "whole" {
        return Some("#0".into());
    }
    if let Some(prefix) = f["indexed_prefix"].as_str() {
        return Some(format!("{prefix}*"));
    }
    for v in [&f["key"], &f["at"]["key"], &f["at"]["name"]] {
        if let Some(s) = v.as_str() {
            return Some(s.to_owned());
        }
    }
    None
}

#[derive(Default, serde::Serialize)]
struct Delivery {
    broad: Vec<u64>,
    catalogue: Vec<u64>,
    proposal: Vec<u64>,
    review: Vec<u64>,
    other: Vec<u64>,
    matching_binding_proposed: Vec<u64>,
    matching_binding_reviewed: BTreeMap<u64, String>,
    proposed_facet: BTreeMap<u64, Vec<(String, bool)>>,
    reviewed_facet: BTreeMap<u64, (String, bool, String)>,
}

fn proposal_facet(p: &Property, f: &Value) -> Option<(String, bool)> {
    if field_binding(f).as_deref() != Some(&p.subject.binding) {
        return None;
    }
    let actual = match p.subject.property.as_str() {
        "binding" => "present".into(),
        "unit" => f["unit"].as_str()?.to_owned(),
        "type" => f["type"].as_str()?.to_owned(),
        "presence" if !f["condition"].is_null() => "conditional".into(),
        "presence" => if f["optional"].as_bool()? {
            "optional"
        } else {
            "required"
        }
        .into(),
        "choices" => f["values"]
            .as_array()?
            .iter()
            .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
            .collect::<Vec<_>>()
            .join(","),
        "default" if !f["default"].is_null() => f["default"]
            .as_str()
            .map_or_else(|| f["default"].to_string(), str::to_owned),
        "lower_index" => f["minimum_index"].as_u64()?.to_string(),
        _ => return None,
    };
    let normalize = |s: &str| super::loss_records::normalized(&p.subject.property, s);
    let equal = std::iter::once(&p.subject.expected)
        .chain(&p.equivalent_wording)
        .any(|s| normalize(s) == normalize(&actual));
    Some((actual, equal))
}

fn delivery(p: &Property, traffic: &BTreeMap<u64, Observation>) -> Delivery {
    let mut result = Delivery::default();
    for (&n, turn) in traffic {
        if !p.witnesses.iter().any(|w| turn.exposed.contains(w)) {
            continue;
        }
        let attributable = p
            .declaration
            .is_some_and(|s| turn.owners.len() == 1 && turn.owners.contains(&s[0]));
        let bucket = match (turn.stage, attributable) {
            ("broad extraction", _) => &mut result.broad,
            ("catalogue proposal" | "catalogue assessment", true) => &mut result.catalogue,
            ("proposal", true) => &mut result.proposal,
            ("review", true) => &mut result.review,
            _ => &mut result.other,
        };
        bucket.push(n);
        if attributable && turn.stage == "proposal" {
            let facets: Vec<_> = turn
                .field_claims
                .iter()
                .filter_map(|f| proposal_facet(p, f))
                .collect();
            if !facets.is_empty() {
                result.proposed_facet.insert(n, facets);
            }
        }
        if attributable
            && turn.stage == "review"
            && let Some((actual, equal)) = turn
                .proposal_under_review
                .as_ref()
                .and_then(|f| proposal_facet(p, f))
        {
            result
                .reviewed_facet
                .insert(n, (actual, equal, turn.outcome.into()));
        }
        if attributable
            && turn.stage == "proposal"
            && turn
                .field_claims
                .iter()
                .any(|f| field_binding(f).as_deref() == Some(&p.subject.binding))
        {
            result.matching_binding_proposed.push(n);
        }
        if attributable
            && turn.stage == "review"
            && turn
                .proposal_under_review
                .as_ref()
                .and_then(field_binding)
                .as_deref()
                == Some(&p.subject.binding)
        {
            result
                .matching_binding_reviewed
                .insert(n, turn.outcome.into());
        }
    }
    result
}

fn first(
    p: &Property,
    joined: usize,
    ir: &Matches,
    master: &Matches,
    exported: bool,
    receipts: bool,
    delivery: &Delivery,
) -> &'static str {
    if !master.supported.is_empty() {
        if !exported {
            return "master component missing or changed";
        }
        if !master.different.is_empty() {
            return "retained with competing typed value";
        }
        return "retained in typed master";
    }
    if !ir.supported.is_empty() {
        return "validated IR to master";
    }
    if joined == 0 && p.declaration.is_some() {
        return "catalogue owner missing";
    }
    if joined > 1 {
        return "catalogue owner ambiguous";
    }
    if !ir.other_owner.is_empty() {
        return "possible misassignment; compare original owner";
    }
    if !ir.different.is_empty() {
        return "typed value differs at cited occurrence";
    }
    if !ir.unscoped.is_empty() {
        return "branch-specific interpretation unresolved";
    }
    if !ir.unwitnessed.is_empty() {
        return "matching typed value without this witness";
    }
    if !comparable(&p.subject.property) {
        return "property requires independent interpretation";
    }
    if !receipts {
        return "unobservable acquisition to typed IR";
    }
    if delivery
        .reviewed_facet
        .values()
        .any(|(_, equal, outcome)| *equal && outcome == "denied")
    {
        return "matching facet in denied field; review to typed IR";
    }
    if delivery
        .proposed_facet
        .values()
        .flatten()
        .any(|(_, equal)| *equal)
    {
        return "matching proposed facet to typed IR unresolved";
    }
    if !delivery.matching_binding_proposed.is_empty() {
        return "proposed binding to typed IR unresolved";
    }
    if !delivery.proposal.is_empty() || !delivery.review.is_empty() {
        return "owner context to typed IR unresolved";
    }
    if !delivery.broad.is_empty() {
        return "broad context to owner-specific claim unresolved";
    }
    "source to typed IR unresolved"
}

fn persisted(
    ir: &Value,
    owners: &[&str],
    p: &Property,
    delivery: &Delivery,
    traffic: &BTreeMap<u64, Observation>,
    typed: &Records<'_>,
) -> Vec<Value> {
    let mut rows = Vec::new();
    for owner in owners {
        for entry in values(&ir["position_reviews"]["owners"][owner]) {
            let field = &entry["proposal"];
            if field_binding(field).as_deref() != Some(&p.subject.binding) {
                continue;
            }
            let decision = entry["reply"]
                .as_str()
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            let cited: Vec<_> = values(&field["evidence"])
                .filter_map(|n| entry["numbered_evidence"][n.to_string()].as_str())
                .collect();
            let unresolved: Vec<_> = values(&field["evidence"])
                .filter(|n| {
                    entry["numbered_evidence"][n.to_string()]
                        .as_str()
                        .is_none_or(|id| !typed.evidence.contains_key(id))
                })
                .collect();
            let witness = cited.iter().any(|id| {
                typed
                    .evidence
                    .get(id)
                    .is_some_and(|s| p.witnesses.iter().any(|w| covers(*s, *w)))
            });
            let observed: Vec<_> = delivery
                .review
                .iter()
                .filter(|n| {
                    let t = &traffic[n];
                    t.proposal_under_review.as_ref().is_some_and(|f| {
                        f.as_object()
                            .is_some_and(|xs| xs.iter().all(|(k, v)| field.get(k) == Some(v)))
                    }) && decision
                        .as_ref()
                        .and_then(|d| d["entailed"].as_bool())
                        .is_some_and(|entailed| {
                            matches!(
                                (entailed, t.outcome),
                                (true, "affirmed") | (false, "denied")
                            )
                        })
                })
                .collect();
            rows.push(json!({"position":entry["position"],"binding":entry["binding"],"profile":entry["inference_profile"],
                "proposal":field,"decision":decision,"cited":cited,"covers_property_witness":witness,"compatible_review_turns":observed,"unresolved_evidence_numbers":unresolved,
                "provenance":if !unresolved.is_empty(){"stale or unresolved original citation"}else if observed.is_empty(){"persisted without a compatible observed review"}else{"compatible observed review; input binding kept separately"}}));
        }
    }
    rows
}

fn scopes(report: &Value, id: &str) -> Value {
    entries(&report["messages"][id]["scopes"]).map(|(scope,v)|{
        (scope.clone(),json!({"direction":v["direction"],"primary_blocker":v["primary_blocker"],"verification":v["independent_verification"],"artifact":v["artifact"]}))
    }).collect::<serde_json::Map<_,_>>().into()
}

fn component_records(dir: &Path) -> Result<BTreeMap<String, Value>> {
    let mut rows = BTreeMap::new();
    let manifest = read(&dir.join("manifest.json"))?;
    let root = dir.canonicalize()?;
    for (owner, file) in entries(&manifest["messages"]) {
        let file = root.join(text(file)?).canonicalize()?;
        if !file.starts_with(&root) {
            return Err("Component outside the master".into());
        }
        let mut component = read(&file)?;
        if component["id"] != *owner {
            return Err(format!("Component owner mismatch: {owner}").into());
        }
        rows.insert(owner.clone(), component["message_semantics"].take());
    }
    Ok(rows)
}

fn plan_regions(plan: &Value) -> Vec<(Span, Span, bool)> {
    values(&plan["source_occurrences"])
        .flat_map(|v| {
            let s = &v["source"];
            let owner = span(&s["span"]);
            span(&s["region"])
                .into_iter()
                .map(|r| (r, false))
                .chain(
                    values(&s["continuation"])
                        .filter_map(span)
                        .map(|r| (r, true)),
                )
                .filter_map(move |(r, cont)| Some((owner?, r, cont)))
        })
        .collect()
}

fn cited_assertions(ir: &Value, evidence: &BTreeSet<&str>, owners: &[&str]) -> BTreeSet<String> {
    let edges = &ir["graph"]["edges"];
    let owned: BTreeSet<_> = values(edges)
        .filter(|e| {
            e["kind"] == "applicability"
                && e["verified"] == true
                && owners.iter().any(|id| e["to"] == *id)
        })
        .filter_map(|e| e["from"].as_str())
        .collect();
    values(edges)
        .filter(|e| {
            e["kind"] == "evidence"
                && e["to"].as_str().is_some_and(|id| evidence.contains(id))
                && e["from"].as_str().is_some_and(|id| owned.contains(id))
        })
        .filter_map(|e| e["from"].as_str().map(str::to_owned))
        .collect()
}

fn artifacts(dir: &Path, report: &Value) -> Result<Value> {
    let mut rows = Vec::new();
    for (id, scope) in verified_scopes(report) {
        let entry = id.as_ref().map_or_else(
            || &report["shared_transport_scopes"][&scope],
            |id| &report["messages"][id]["scopes"][&scope],
        );
        let a = &entry["artifact"];
        let mut files = BTreeMap::new();
        if let Some(crate_name) = a["verified_crate"].as_str() {
            for field in ["source", "test"] {
                if let Some(file) = a["qualified_scope"][field].as_str() {
                    let root = dir.canonicalize()?;
                    let path = root.join(crate_name).join(file).canonicalize()?;
                    if !path.starts_with(&root) {
                        return Err("Generated scope path outside package".into());
                    }
                    files.insert(field, sha(&path)?);
                }
            }
        }
        rows.push(json!({"owner":id,"scope":scope,"files":files}));
    }
    Ok(json!(rows))
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let (required, publication) = args.split_at(args.len().min(5));
    let [reference, document, prefix, receipts, out] = required else {
        return Err(
            "Usage: loss-history REFERENCE DOCUMENT AUDIT_PREFIX|- RECEIPTS|- OUTPUT".into(),
        );
    };
    let reference_sha256 = sha(Path::new(reference))?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let dir = Path::new(document);
    let (folder, generated) = match publication {
        [] => (master_folder(dir)?, dir.join("generated")),
        [flag, master, generated] if flag == "--publication" => (
            Path::new(master).to_owned(),
            Path::new(generated).to_owned(),
        ),
        _ => return Err("Expected --publication MASTER_DIR GENERATED_DIR".into()),
    };
    let master = load_master(&folder)?;
    if sha_bytes(master.source.as_bytes())? != reference.source_sha256 {
        return Err("Master source differs from reference".into());
    }
    if reference
        .properties
        .iter()
        .flat_map(|p| &p.witnesses)
        .any(|s| s[0] >= s[1] || master.source.get(s[0]..s[1]).is_none())
    {
        return Err("Invalid reference witness".into());
    }
    let report = read(&generated.join("manifest.json"))?;
    let components = component_records(&folder)?;
    let audit_ir = sidecar(prefix, "semantic-ir")?;
    let ir = if audit_ir.is_null() {
        &master.ir
    } else {
        &audit_ir
    };
    if ir["document"] != master.ir["document"] {
        return Err("Audit and master document identities differ".into());
    }
    let plan = sidecar(prefix, "source-plan")?;
    let regions = plan_regions(&plan);
    let grids = sidecar(prefix, "logical-rows")?;
    let cells: Vec<_> = values(&grids["tables"])
        .flat_map(|t| values(&t["rows"]))
        .flat_map(|r| values(&r["source_rows"]))
        .flat_map(|r| values(&r["cells"]))
        .filter_map(|c| {
            let s = span(&c["source"]["span"])?;
            (c["source"]["quote"].as_str()? == master.source.get(s[0]..s[1])?).then_some(s)
        })
        .collect();
    let traffic = if receipts == "-" {
        BTreeMap::new()
    } else {
        observe(&master.source, &reference, Path::new(receipts))?
    };
    let typed = Records::new(ir, &master.source);
    let published = Records::new(&master.ir, &master.source);
    let mut records_to_properties: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut outcomes = BTreeMap::<_, usize>::new();
    let mut matrix = Vec::new();
    for (index, p) in reference.properties.iter().enumerate() {
        let owners = p
            .declaration
            .map_or_else(Vec::new, |s| typed.owners(s, &p.subject.owner));
        let master_owners = p
            .declaration
            .map_or_else(Vec::new, |s| published.owners(s, &p.subject.owner));
        let ir_matches = typed.matches(p, &owners);
        let master_matches = published.matches(p, &master_owners);
        for id in &master_matches.supported {
            records_to_properties
                .entry(id.clone())
                .or_default()
                .push(index);
        }
        let contains = |s: Span| p.witnesses.iter().any(|w| covers(s, *w));
        let evidence: BTreeSet<_> = typed
            .evidence
            .iter()
            .filter(|(_, s)| contains(**s))
            .map(|(&id, _)| id)
            .collect();
        let assertions = cited_assertions(ir, &evidence, &owners);
        let delivery = delivery(p, &traffic);
        let exported = master_matches.supported.iter().all(|id| {
            if p.declaration.is_none() {
                components
                    .values()
                    .any(|c| c.get(id) == master.ir["message_semantics"].get(id))
            } else {
                master_owners.iter().any(|o| {
                    components.get(*o).and_then(|c| c.get(id))
                        == master.ir["message_semantics"].get(id)
                })
            }
        });
        let result = first(
            p,
            owners.len(),
            &ir_matches,
            &master_matches,
            exported,
            !traffic.is_empty(),
            &delivery,
        );
        *outcomes.entry(result).or_default() += 1;
        matrix.push(json!({"property":index,"outcome":result,"joined":owners,
          "in_physical_cell":cells.iter().any(|s|contains(*s)), "in_source_plan":regions.iter().any(|(_,s,_)|contains(*s)),
          "in_owner_plan":regions.iter().any(|(d,s,_)|Some(*d)==p.declaration&&contains(*s)),
          "in_owned_continuation":regions.iter().any(|(d,s,c)|*c && Some(*d)==p.declaration && contains(*s)),
          "graph_evidence":evidence,"owned_graph_assertions_for_reading":assertions,"delivery":delivery,"persisted_position_reviews":persisted(ir,&owners,p,&delivery,&traffic,&typed),
          "validated_ir":ir_matches,"master":master_matches,"component_equal":(!master_matches.supported.is_empty()).then_some(exported)}));
    }
    let mut owner_rows = Vec::new();
    let mut joined = BTreeSet::new();
    for c in reference
        .candidates
        .iter()
        .filter(|c| matches!(c.role.as_str(), "declaration" | "disputed" | "reserved"))
    {
        let ids = published.owners(c.span, &c.token);
        joined.extend(ids.iter().map(|id| id.to_string()));
        let details=ids.iter().map(|id|json!({"id":id,"declarations":master.ir["message_index"][id]["declarations"],
            "operative":report["messages"][id]["operative"],"gaps":report["messages"][id]["source_payload_gaps"],"scopes":scopes(&report,id)})).collect::<Vec<_>>();
        owner_rows.push(json!({"source":c,"owners":details}));
    }
    let assertions: BTreeMap<_,_> = values(&ir["graph"]["nodes"]).filter(|n| n["kind"]=="assertion").filter_map(|n|
        Some((n["id"].as_str()?, json!({"status":n["status"],"assessed_verdict":n["assessed_verdict"],"reviewed_scope":n["reviewed_scope"],"role":n["content_role"]})))).collect();
    let reverse=entries(&master.ir["message_semantics"]).map(|(id,r)|{
        let fact = &r["finding"]["fact"];
        let mut row = json!({"assurance":r["finding"]["status"],"kind":fact["kind"],"binding":binding_summary(r),
            "evidence":r["evidence"],"fact_sha256":sha_bytes(r["finding"].to_string().as_bytes())?,"requires":r["requires"],"matched_reference_properties":records_to_properties.get(id)});
        if fact["kind"] == "documented_field_property" {
            row["source_checked_property"] = fact["property"].clone();
           if let Some(condition) = fact.get("when") { row["source_condition"] = condition.clone(); }
        }
        Ok((id.clone(),row))
    }).collect::<Result<serde_json::Map<_,_>>>()?;
    let extra=entries(&report["messages"]).filter(|(id,_)|!joined.contains(*id)).map(|(id,r)|json!({"id":id,"names":r["names"],"operative":r["operative"],"declarations":r["declarations"]})).collect::<Vec<_>>();
    write(
        Path::new(out),
        &json!({"source_sha256":reference.source_sha256,"reference_sha256":reference_sha256,"audit_sidecars_observed":!audit_ir.is_null(),"receipts_observed":receipts!="-",
      "master_manifest_sha256":sha(&folder.join("manifest.json"))?,"generated_manifest_sha256":sha(&generated.join("manifest.json"))?,
      "production_counts":report["counts"],"shared_contract_consumers":report["shared_contract_consumers"],"scope_status_counts":report["scope_status_counts"],"outcomes":outcomes,"properties":matrix,"owners":owner_rows,"output_only_joins":extra,"assertion_reviews":assertions,"reverse_records":reverse,"turns":traffic,
      "observed_grid_cells":cells.len(),"plan_region_union":union(regions.iter().filter(|(_,_,c)|!*c).map(|(_,r,_)|*r).collect()),
      "plan_with_continuation_union":union(regions.iter().map(|(_,r,_)|*r).collect()),
      "verified_scope_artifacts":artifacts(&generated,&report)?}),
    )
}

fn binding_summary(r: &Value) -> &Value {
    &r["finding"]["fact"]["binding"]
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/loss_history_test.rs"]
mod tests;
