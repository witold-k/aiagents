// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::{Result, inventory, read, write},
    ledger_receipts::{Archive, cost},
    metrics::{entries, integer, load_master, text, values},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const CLAUSES: [(&str, &str); 14] = [
    (
        "W_interval_type",
        r#"int repeat interval, seconds.Should be float, if the modem requests antenna to transmit "w" at rates higher than 1 Hz"#,
    ),
    (
        "W_named_epoch",
        "GPS Time (time)Time in seconds since the GPS epoch.",
    ),
    (
        "shared_capability",
        "The modem shall not request non-integer time unless the antenna is known to support it.",
    ),
    ("w_flag", "binary Location Valid:1 - valid0 - invalid"),
    (
        "w_positional_epoch",
        "float time (GPS seconds) time in seconds since the GPS epoch.",
    ),
    (
        "w_doppler_presence",
        "The time parameter is mandatory if Doppler compensation is to be applied.",
    ),
    (
        "w_trailing_omission",
        "If omitted, all following values must also be omitted, and Doppler compensation is not possible.",
    ),
    (
        "R_interval_unit",
        "Interval (in seconds) at which the antenna should report various metrics related to maximum ESD.",
    ),
    (
        "R_omission",
        "If this parameter is omitted, the antenna will respond only once.",
    ),
    (
        "sender_rule",
        "When transmitting a parameter list, no mandatory parameters may be omitted from the beginning or the middle of the list, although optional unnamed parameters or key-value parameters may be omitted.",
    ),
    (
        "receiver_short",
        "Furthermore, a compliant implementation must operate successfully if it receives a message with too few parameters.",
    ),
    (
        "y_standard_branch",
        "For each band, the following parameters are provided:",
    ),
    (
        "y_additional_keys",
        "It identifies the request being responded to, and subsequent expected key-value pairs.",
    ),
    (
        "y_minimum_frame",
        "Response format with minimum set of parameters:y replyTo=getConfigB rx1Band1LO=rx1Band1Start=rx1Band1Stop=tx1Band1LO=tx1Band1Start=tx1Band1Stop=",
    ),
];

pub(super) fn master_folder(document: &Path) -> Result<PathBuf> {
    let folders = fs::read_dir(document)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    let mut masters = folders.into_iter().filter(|path| {
        path.is_dir()
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with("-json-ir"))
    });
    let master = masters.next().ok_or("Missing saved master")?;
    if masters.next().is_some() {
        return Err("Multiple saved masters".into());
    }
    Ok(master)
}

pub(super) fn verified_scopes(report: &Value) -> BTreeSet<(Option<String>, String)> {
    entries(&report["messages"])
        .map(|(owner, message)| (Some(owner.clone()), &message["scopes"]))
        .chain(std::iter::once((None, &report["shared_transport_scopes"])))
        .flat_map(|(owner, scopes)| {
            entries(scopes).filter_map(move |(kind, scope)| {
                (scope["independent_verification"] == "verified")
                    .then_some((owner.clone(), kind.clone()))
            })
        })
        .collect()
}

pub(super) fn verify_fixture(root: &Path) -> Result<Value> {
    let histories = read(&root.join("histories.json"))?;
    let active = ["control", "candidate", "repeat", "resumed"];
    if entries(&histories)
        .map(|(key, _)| key.as_str())
        .collect::<BTreeSet<_>>()
        != BTreeSet::from(active)
    {
        return Err("Unexpected field fixture stream names".into());
    }
    for series in active {
        let saved = &histories[series];
        let count = integer(&saved["requests"])?;
        let expected: BTreeSet<_> = (1..=count)
            .flat_map(|index| ["request", "reply"].map(|kind| format!("{index:05}.{kind}.json")))
            .collect();
        let actual = inventory(&root.join(series))?;
        let listed = entries(&saved["receipt_bytes"])
            .map(|(name, _)| name.clone())
            .collect::<BTreeSet<_>>();
        let names = actual.keys().cloned().collect::<BTreeSet<_>>();
        if expected != names
            || expected != listed
            || actual
                .iter()
                .any(|(name, hash)| saved["receipt_bytes"][name] != *hash)
        {
            return Err(format!("Invalid field fixture receipt bytes for {series}").into());
        }
    }
    let mut results = BTreeMap::new();
    for (series, sources) in [
        ("candidate", ["control"].as_slice()),
        ("resumed", ["candidate", "repeat"].as_slice()),
    ] {
        let mut prior = Vec::new();
        for source in sources {
            prior.extend(
                (1..=integer(&histories[*source]["requests"])?).map(|turn| (*source, turn)),
            );
        }
        let ledger = fs::read_to_string(root.join(format!("{series}-origins.jsonl")))?;
        let mut used = BTreeSet::new();
        let mut count = 0;
        for line in ledger.lines() {
            count += 1;
            let row: Value = serde_json::from_str(line)?;
            if row["turn"] != count || row["status"] != 200 {
                return Err(format!("Invalid origin row {series}/{count}").into());
            }
            if row["recorded_turn"].is_null() {
                continue;
            }
            let original = integer(&row["recorded_turn"])?;
            let index = original
                .checked_sub(1)
                .and_then(|index| usize::try_from(index).ok())
                .ok_or("Invalid recorded origin")?;
            let &(source, turn) = prior
                .get(index)
                .ok_or("Recorded origin outside prior stream")?;
            if !used.insert(original) {
                return Err("Repeated recorded origin".into());
            }
            for kind in ["request", "reply"] {
                let left = &histories[source]["receipt_bytes"][format!("{turn:05}.{kind}.json")];
                let right = &histories[series]["receipt_bytes"][format!("{count:05}.{kind}.json")];
                if left != right {
                    return Err(format!("False receipt origin {series}/{count}").into());
                }
            }
        }
        if histories[series]["requests"] != count {
            return Err(format!("Incomplete origins for {series}").into());
        }
        results.insert(series, json!({"matched":used.len(),"new":count-used.len()}));
    }
    Ok(json!(results))
}

fn field_trace(run: &Path, receipts: &Path) -> Result<Value> {
    let document = run.join("document");
    let master = load_master(&master_folder(&document)?)?;
    let archive = Archive::load(receipts)?;
    let mut clauses = BTreeMap::new();
    for (key, clause) in CLAUSES {
        let spans: Vec<_> = master
            .source
            .match_indices(clause)
            .map(|(start, _)| [start, start + clause.len()])
            .collect();
        if spans.is_empty() {
            return Err(format!("Missing original clause {key}").into());
        }
        let turns = archive
            .turns
            .iter()
            .filter(|(_, row)| row.passages.iter().any(|span| span.contains(clause)))
            .map(|(number, _)| number)
            .collect::<Vec<_>>();
        clauses.insert(key, json!({"text":clause,"spans":spans,"turns":turns}));
    }
    let mut cited = BTreeMap::new();
    let mut positional = Vec::new();
    for (number, row) in &archive.turns {
        let observed: Vec<_> = CLAUSES
            .iter()
            .filter(|(_, clause)| row.passages.iter().any(|span| span.contains(clause)))
            .map(|(key, _)| key)
            .collect();
        if !observed.is_empty() {
            cited.insert(number,json!({"instruction":row.instruction,"request_sha256":row.request,"reply_sha256":row.reply_hash}));
        }
        if row
            .instruction
            .starts_with("Independently verify one proposed outgoing positional field.")
        {
            let request = read(&receipts.join(format!("{number:05}.request.json")))?;
            let content = text(
                &request["messages"]
                    .as_array()
                    .and_then(|messages| messages.last())
                    .ok_or("Missing request content")?["content"],
            )?;
            let draft: Value =
                serde_json::from_str(content.rsplit("\nProposed field:").next().unwrap())?;
            let answer: Value = serde_json::from_str(&row.reply)?;
            positional.push(
                json!({"turn":number,"draft":draft,"answer":answer,"original_clauses":observed}),
            );
        }
    }
    let report = read(&document.join("generated/manifest.json"))?;
    let verified = verified_scopes(&report);
    let mut owners = BTreeMap::new();
    for (owner, row) in entries(&report["messages"]) {
        let selectors = ["A", "F", "M", "W", "w", "C", "c", "R", "q", "Y", "y"];
        if !values(&row["names"])
            .filter_map(Value::as_str)
            .any(|name| selectors.contains(&name))
        {
            continue;
        }
        let owner_prefix = format!("message_semantic:{owner}:");
        let facts: BTreeMap<_, _> = entries(&master.ir["message_semantics"])
            .filter(|(id, _)| id.starts_with(&owner_prefix))
            .collect();
        let scopes = verified
            .iter()
            .filter(|(id, _)| id.as_ref() == Some(owner))
            .map(|(_, scope)| scope)
            .collect::<Vec<_>>();
        owners.insert(
            owner,
            json!({"names":row["names"],"operative":row["operative"],"records":facts,
            "source_gaps":row["source_payload_gaps"],"verified_scopes":scopes}),
        );
    }
    Ok(json!({
        "clauses":clauses,"cited_turns":cited,"position_reviews":positional,"owners":owners,
        "prompt_groups":cost(&archive),"counts":report["counts"],
        "termination":report["completion"]["termination"],"formalization":report["completion"]["formalization"],
    }))
}

pub(super) fn compare_publications(reference: &Path, comparison: &Path) -> Result<Value> {
    type Publication = (BTreeMap<String, String>, BTreeMap<String, String>, Value);
    fn publication(run: &Path) -> Result<Publication> {
        let document = run.join("document");
        let master = master_folder(&document)?;
        let generated = document.join("generated");
        let mut report = read(&generated.join("manifest.json"))?;
        report
            .as_object_mut()
            .ok_or("Invalid generation report")?
            .remove("completion");
        let mut files = inventory(&generated)?;
        files.remove("manifest.json");
        Ok((inventory(&master)?, files, report))
    }
    let (master, files, manifest) = publication(reference)?;
    let (other_master, other_files, other_manifest) = publication(comparison)?;
    if master.is_empty() || master != other_master {
        return Err("Completed publication changed the original master bytes".into());
    }
    if files.is_empty() || files != other_files {
        return Err("Completed publication changed generated files".into());
    }
    if manifest != other_manifest {
        return Err("Completed publication changed the generation manifest".into());
    }
    let package = manifest["cargo_crate"]["path"]
        .as_str()
        .map(|name| format!("{name}/"));
    let crate_files = package.map_or(0, |package| {
        files
            .keys()
            .filter(|path| path.starts_with(&package))
            .count()
    });
    Ok(
        json!({"master":master.len(),"generated_except_manifest":files.len(),"crate":crate_files,
        "standalone_rust":files.keys().filter(|path| !path.contains('/')&&path.ends_with(".rs")).count(),
        "per_owner":entries(&manifest["messages"]).count(),"scopes":verified_scopes(&manifest).len()}),
    )
}

pub(super) fn generation_fingerprint(bytes: &[u8]) -> String {
    let mut fingerprint = 0xcbf29ce484222325_u64;
    for byte in (bytes.len() as u64).to_le_bytes().iter().chain(bytes) {
        fingerprint = (fingerprint ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
    }
    format!("{fingerprint:016x}")
}

pub(super) fn snapshot_independent_metadata(package: &Path, master: &Path) -> Result<Value> {
    let mut metadata = read(&package.join("generation.json"))?;
    let snapshot = metadata
        .as_object_mut()
        .ok_or("Invalid package metadata")?
        .remove("master_snapshot")
        .ok_or("Missing package snapshot")?;
    let manifest = read(master)?;
    let expected = Path::new(text(&manifest["semantic_ir"])?)
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .ok_or("Missing materialized IR parent")?;
    if snapshot != expected {
        return Err("Package points at a different source snapshot".into());
    }
    let readme = fs::read_to_string(package.join("README.md"))?;
    let marker = format!("Validated JSON master snapshot `{expected}`");
    let (prefix, suffix) = readme
        .split_once(&marker)
        .ok_or("Missing validated snapshot marker")?;
    if suffix.contains(&marker) {
        return Err("Repeated validated snapshot marker".into());
    }
    let fingerprint = metadata["file_fingerprints"]
        .as_object_mut()
        .ok_or("Missing package file fingerprints")?
        .remove("README.md")
        .ok_or("Missing README fingerprint")?;
    if fingerprint != generation_fingerprint(readme.as_bytes()) {
        return Err("README fingerprint differs from package metadata".into());
    }
    Ok(json!([[prefix, suffix], metadata]))
}

fn checkpoint_package(case: &Path) -> Result<Value> {
    let sides = [
        case.join("baseline/generated"),
        case.join("candidate/generated"),
    ];
    let mut data = Vec::new();
    for directory in &sides {
        let report = read(&directory.join("manifest.json"))?;
        let mut owners = report["messages"].clone();
        for row in owners
            .as_object_mut()
            .ok_or("Invalid owner projection")?
            .values_mut()
        {
            for scope in row["scopes"]
                .as_object_mut()
                .ok_or("Invalid scopes")?
                .values_mut()
            {
                for label in ["artifact", "diagnostic_artifact"] {
                    if let Some(artifact) = scope[label].as_object_mut()
                        && let Some(package) = artifact.remove("verified_crate")
                        && package != report["cargo_crate"]["path"]
                    {
                        return Err("Artifact references a different package".into());
                    }
                }
            }
        }
        let top_level: BTreeMap<_, _> = inventory(directory)?
            .into_iter()
            .filter(|(name, _)| !name.contains('/') && name.ends_with(".rs"))
            .collect();
        let verified = verified_scopes(&report);
        data.push((report, owners, top_level, verified));
    }
    let [
        (before, old_owners, old_rust, old_scopes),
        (after, new_owners, new_rust, new_scopes),
    ] = data.as_slice()
    else {
        return Err("Missing checkpoint side".into());
    };
    if old_owners != new_owners || old_rust != new_rust || old_scopes != new_scopes {
        return Err("Checkpoint pair lost owners, artifact bytes or verified scopes".into());
    }
    let mut result = json!({"verified_scopes":old_scopes.len(),"owner_rows":entries(old_owners).count(),
        "identical_top_level_rust":old_rust.len(),"package_files":0,"identical_package_files":0,
        "identical_src_and_test_files":0,"changed_files":[]});
    if old_scopes.is_empty() {
        return Ok(result);
    }
    let mut packages = Vec::new();
    for (directory, manifest) in sides.iter().zip([before, after]) {
        let package = directory.join(text(&manifest["cargo_crate"]["path"])?);
        let master = master_folder(
            directory
                .parent()
                .ok_or("Missing checkpoint document directory")?,
        )?;
        packages.push((
            inventory(&package)?,
            snapshot_independent_metadata(&package, &master.join("manifest.json"))?,
        ));
    }
    let [(old, old_metadata), (new, new_metadata)] = packages.as_slice() else {
        return Err("Missing package side".into());
    };
    let changed: Vec<_> = old
        .iter()
        .filter(|(name, hash)| new.get(*name) != Some(*hash))
        .map(|(name, _)| name)
        .collect();
    if old_metadata != new_metadata
        || !old.keys().eq(new.keys())
        || changed
            .iter()
            .any(|name| !matches!(name.as_str(), "README.md" | "generation.json"))
    {
        return Err("Unexpected generated package differences".into());
    }
    result["package_files"] = json!(old.len());
    result["identical_package_files"] = json!(old.len() - changed.len());
    result["identical_src_and_test_files"] = json!(
        old.keys()
            .filter(|path| path.starts_with("src/") || path.starts_with("tests/"))
            .count()
    );
    result["changed_files"] = json!(changed);
    Ok(result)
}

fn finite_inventory(cases: &[PathBuf]) -> Result<Value> {
    let mut rows = Vec::new();
    let mut positions = Vec::new();
    let mut by_name = BTreeMap::<String, usize>::new();
    for case in cases {
        let name = case
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("Invalid checkpoint case name")?;
        let candidate = case.join("candidate");
        let master = load_master(&master_folder(&candidate)?)?;
        let report = read(&candidate.join("generated/manifest.json"))?;
        for (entity, row) in entries(&report["messages"]) {
            let subject = format!("message_semantic:{entity}");
            let gaps = &row["source_payload_gaps"];
            for field in values(&gaps["named"]) {
                let record = &master.ir["message_semantics"][format!("{subject}:{}", text(field)?)];
                if record["finding"]["fact"]["binding"]["kind"] == "position" {
                    positions.push(json!({"checkpoint":name,"names":row["names"],"field":field,
                        "record":record,"payload_status":row["scopes"]["payload"]["status"]}));
                }
            }
            let count = &master.ir["message_semantics"][format!("{subject}:cardinality")]["finding"]
                ["fact"];
            let extensions: Vec<_> = values(&gaps["open_key_extensions"]).collect();
            if extensions.is_empty() || count["kind"] != "cardinality" {
                continue;
            }
            let mut witnesses = Vec::new();
            for reference in extensions {
                let reference = text(reference)?;
                let fields: Vec<_> = reference.split(':').collect();
                let ["evidence", start, end] = fields.as_slice() else {
                    return Err("Invalid extension witness".into());
                };
                let excerpt = master
                    .source
                    .get(start.parse::<usize>()?..end.parse::<usize>()?)
                    .ok_or("Extension witness outside source")?;
                witnesses.push(json!({"id":reference,"text":excerpt}));
            }
            for selector in values(&row["names"]) {
                *by_name.entry(text(selector)?.into()).or_default() += 1;
            }
            rows.push(
                json!({"checkpoint":name,"names":row["names"],"entity":entity,"cardinality":count,
                "extension_witnesses":witnesses,"ready":row["scopes"]["payload"]["ready"]}),
            );
        }
    }
    Ok(
        json!({"by_name":by_name,"observations":rows,"positional_labels_also_required_as_keys":positions}),
    )
}

pub fn execute(args: &[String]) -> Result<()> {
    let [run, receipts, output, options @ ..] = args else {
        return Err("Usage: field-history RUN RECEIPTS OUTPUT [--verify-fixture] [--compare-publication RUN] [--checkpoints DIR]".into());
    };
    let mut options = options.iter().map(String::as_str);
    let mut fixture = false;
    let mut comparisons = Vec::new();
    let mut matrix = None;
    while let Some(option) = options.next() {
        match option {
            "--verify-fixture" => fixture = true,
            "--compare-publication" => comparisons.push(Path::new(
                options.next().ok_or("Missing publication comparison")?,
            )),
            "--checkpoints" => {
                matrix = Some(Path::new(
                    options.next().ok_or("Missing checkpoint matrix")?,
                ))
            }
            _ => return Err(format!("Unknown field history option: {option}").into()),
        }
    }
    let run = Path::new(run);
    let receipts = Path::new(receipts);
    let mut report = field_trace(run, receipts)?;
    if fixture {
        report["verified_fixture_origins"] =
            verify_fixture(receipts.parent().ok_or("Missing fixture root")?)?;
    }
    if !comparisons.is_empty() {
        report["completed_publications"] = json!(
            comparisons
                .into_iter()
                .map(|comparison| {
                    Ok((
                        comparison.to_str().ok_or("Invalid comparison path")?,
                        compare_publications(run, comparison)?,
                    ))
                })
                .collect::<Result<BTreeMap<_, _>>>()?
        );
    }
    if let Some(matrix) = matrix {
        let mut cases: Vec<_> = fs::read_dir(matrix)?
            .collect::<std::io::Result<Vec<_>>>()?
            .into_iter()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        cases.sort();
        report["checkpoint_packages"] = json!(
            cases
                .iter()
                .map(|case| {
                    Ok((
                        case.file_name()
                            .and_then(|name| name.to_str())
                            .ok_or("Invalid checkpoint case")?,
                        checkpoint_package(case)?,
                    ))
                })
                .collect::<Result<BTreeMap<_, _>>>()?
        );
        report["finite_counts_with_open_key_namespaces"] = finite_inventory(&cases)?;
    }
    write(Path::new(output), &report)
}
