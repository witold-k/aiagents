// SPDX-License-Identifier: Apache-2.0

use super::{
    field_history::master_folder,
    fixtures::{
        Result, checkpoint_prefix, document, inventory, output_directory, read, run, sha, write,
    },
    metrics::{entries, sha_bytes, text, values},
    replay,
    source_contracts::{contracts, expected_scopes, one, scope_names},
    source_prose::{fixture, xz_json},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
};

struct Start {
    archive: PathBuf,
    inputs: PathBuf,
    source: PathBuf,
    metadata: Value,
}

impl Start {
    fn unpack(output: &Path) -> Result<Self> {
        let archive = fixture("source-driven-fragments.tar.xz");
        let inputs = output_directory(&output.join("inputs"))?;
        if run(
            Command::new("tar")
                .arg("-xJf")
                .arg(&archive)
                .arg("-C")
                .arg(&inputs),
            &output.join("unpack.log"),
        )? != 0
        {
            return Err("Cannot unpack source-driven history archive".into());
        }
        let metadata = read(&inputs.join("qualification.json"))?;
        for (name, digest) in entries(&metadata["sha256"]) {
            let path = Path::new(name);
            if !path
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
                || *digest != sha(&inputs.join(path))?
            {
                return Err(format!("Source-driven fixture digest differs for {name}").into());
            }
        }
        let source = document(&inputs.join("document"))?;
        Ok(Self {
            archive,
            inputs,
            source,
            metadata,
        })
    }

    fn last(&self) -> Result<usize> {
        Ok(serde_json::from_value(self.metadata["last"].clone())?)
    }

    fn ordered(&self, output: &Path) -> Result<(PathBuf, usize)> {
        let extension = xz_json(&fixture("source-driven-prefix-reviews.json.xz"))?;
        if extension["parent_archive_sha256"] != sha(&self.archive)? || self.last()? != 37 {
            return Err("Source-driven review archive is unmatched".into());
        }
        let additional = &extension["additional_calls"];
        let keys: Vec<_> = entries(additional).map(|(key, _)| key.as_str()).collect();
        if keys != ["37", "39"] {
            return Err("Unexpected additional review turns".into());
        }
        let ordered = output_directory(&output.join("ordered-receipts"))?;
        let mut original = 0;
        for turn in 1..=39 {
            if let Some(extra) = additional.get(turn.to_string()) {
                for part in ["request", "reply"] {
                    let bytes = text(&extra[part])?.as_bytes();
                    if extra[format!("{part}_sha256")] != sha_bytes(bytes)? {
                        return Err(format!("Changed original review bytes for turn {turn}").into());
                    }
                    fs::write(receipt(&ordered, turn, part), bytes)?;
                }
            } else {
                original += 1;
                for part in ["request", "reply"] {
                    fs::copy(
                        receipt(&self.inputs.join("receipts"), original, part),
                        receipt(&ordered, turn, part),
                    )?;
                }
            }
        }
        if original != self.last()? {
            return Err("The ordered stream did not preserve all original turns".into());
        }
        Ok((ordered, 39))
    }
}

fn receipt(dir: &Path, turn: usize, suffix: &str) -> PathBuf {
    dir.join(format!("{turn:05}.{suffix}.json"))
}

struct Segment<'a> {
    source: &'a Path,
    receipts: &'a Path,
    output: &'a Path,
    last: usize,
    cache: &'a Path,
    interrupt: bool,
}

impl Segment<'_> {
    fn play(&self, tool: &str, metadata: &Value) -> Result<()> {
        let mut args = vec![
            tool.into(),
            self.source.display().to_string(),
            self.receipts.display().to_string(),
            self.output.display().to_string(),
            "1".into(),
            self.last.to_string(),
            "--cache-model".into(),
            text(&metadata["cache_model"])?.into(),
            "--provider-name".into(),
            text(&metadata["provider"])?.into(),
            "--audit-cache-from".into(),
            self.cache.display().to_string(),
        ];
        if self.interrupt {
            args.push("--interrupt-at-end".into());
        }
        replay::execute(&args)
    }
}

pub(super) fn history(args: &[String]) -> Result<()> {
    let (tool, output, original) = match args {
        [tool, output] => (tool, output, false),
        [tool, output, flag] if flag == "--original-history" => (tool, output, true),
        _ => return Err("Usage: source-history AIFIX OUTPUT [--original-history]".into()),
    };
    let output = output_directory(Path::new(output))?;
    let start = Start::unpack(&output)?;
    let (receipts, last) = if original {
        (start.inputs.join("receipts"), start.last()?)
    } else {
        start.ordered(&output)?
    };
    let continuation = output.join("continuation");
    Segment {
        source: &start.source,
        receipts: &receipts,
        output: &continuation,
        last,
        cache: &start.inputs,
        interrupt: false,
    }
    .play(tool, &start.metadata)?;
    let plan = read(&continuation.join("audit.json.source-plan.json"))?;
    let disputed = one(
        values(&plan["source_occurrences"])
            .map(|row| &row["source"])
            .filter(|row| row["span"] == json!({"start":79423,"end":79424})),
        "disputed source selector",
    )?;
    let alternative = one(
        values(&disputed["other_spelling_in_owned_field_description"]),
        "alternative in owned field description",
    )?;
    let raw = fs::read(&start.source)?;
    let start_byte: usize =
        serde_json::from_value(alternative["field_description"]["start"].clone())?;
    let last_byte: usize = serde_json::from_value(alternative["field_description"]["end"].clone())?;
    if disputed["token"] != "0"
        || raw.get(79423..79424) != Some(b"0")
        || alternative["name"] != json!({"start":79562,"end":79563})
        || raw.get(79562..79563) != Some(b"O")
        || !raw
            .get(start_byte..last_byte)
            .is_some_and(|cell| cell.starts_with(b"The O command parameter is a string"))
    {
        return Err("Similar-looking source tokens lost their distinct provenance".into());
    }
    let report = contracts(
        &continuation.join("document"),
        &output.join("consumer"),
        None,
        false,
        None,
    )?;
    write(&output.join("results.json"), &report)
}

fn planned_declaration(run: &Path, name: &str) -> Result<Value> {
    let plan = read(&run.join("audit.json.source-plan.json"))?;
    Ok(one(
        values(&plan["source_occurrences"]).filter(|row| {
            row["source"]["token"] == name && row["source"]["role"] == "declaration_candidate"
        }),
        "exact planned declaration",
    )?
    .clone())
}

fn adverse(tool: &str, output: &Path, stage: &str) -> Result<Start> {
    let output = output_directory(output)?;
    let start = Start::unpack(&output)?;
    let (ordinary, _) = start.ordered(&output)?;
    let dataset = xz_json(&fixture("source-driven-adverse.json.xz"))?;
    let turns = dataset["histories"][stage]["turns"]
        .as_array()
        .ok_or("Missing source-driven adverse stage")?;
    if turns.get(..25) != Some(&(1..=25).map(|i| json!(i)).collect::<Vec<_>>())
        || turns.get(25) != Some(&json!("reject_original_26"))
    {
        return Err("Adverse fixture has a different known prefix".into());
    }
    let branch = output_directory(&output.join("adverse-receipts"))?;
    for (index, original) in turns.iter().enumerate() {
        let turn = index + 1;
        for part in ["request", "reply"] {
            let target = receipt(&branch, turn, part);
            if let Some(original) = original.as_u64() {
                fs::copy(receipt(&ordinary, usize::try_from(original)?, part), target)?;
            } else if original == "reject_original_26" {
                if part == "request" {
                    fs::copy(receipt(&ordinary, 26, part), target)?;
                } else {
                    fs::write(target, text(&dataset["extra"]["adverse_reply"])?)?;
                }
            } else if turn == 27 && original == stage {
                fs::write(target, text(&dataset["extra"][stage][part])?)?;
            } else {
                return Err(format!("Unexpected source-driven adverse turn {turn}").into());
            }
        }
    }
    let continuation = output.join("continuation");
    Segment {
        source: &start.source,
        receipts: &branch,
        output: &continuation,
        last: turns.len(),
        cache: &start.inputs,
        interrupt: false,
    }
    .play(tool, &start.metadata)?;
    if stage != "control" {
        let row = planned_declaration(&continuation, "r")?;
        let review = one(values(&row["focused_reviews"]), "focused row review")?;
        if row["source"]["span"] != json!({"start":114705,"end":114706}) {
            return Err("Adverse review moved the original source selector".into());
        }
        if stage == "caption-origin" {
            if row["outcome"] != "represented"
                || review["decision"] != json!({"role":"operative_row","name":"r"})
                || row["source"]["caption_origin"]
                    != json!([{"start":91343,"end":91375},{"start":91377,"end":91413},{"start":91422,"end":91523}])
            {
                return Err("Caption evidence did not recover the owned row".into());
            }
            let report = contracts(
                &continuation.join("document"),
                &output.join("consumer"),
                None,
                false,
                None,
            )?;
            write(&output.join("results.json"), &report)?;
            return Ok(start);
        }
        if row["outcome"] != "expected_but_missing" || review["decision"] != json!({"role":"other"})
        {
            return Err("The original declined review was not preserved".into());
        }
    }
    let report = read(&continuation.join("document/generated/manifest.json"))?;
    if scope_names(&report)? != expected_scopes("AaBcEFGKMPS") {
        return Err("Unrelated verified scopes changed after dropping the row".into());
    }
    write(
        &output.join("results.json"),
        &json!({"stage":stage,"verified_scopes":scope_names(&report)?}),
    )?;
    Ok(start)
}

pub(super) fn adverse_cli(args: &[String]) -> Result<()> {
    let (tool, output, stage) = match args {
        [tool, output] => (tool, output, "caption-origin"),
        [tool, output, flag, stage]
            if flag == "--stage"
                && matches!(
                    stage.as_str(),
                    "control" | "local-headings" | "caption-origin"
                ) =>
        {
            (tool, output, stage.as_str())
        }
        _ => return Err(
            "Usage: source-adverse AIFIX OUTPUT [--stage control|local-headings|caption-origin]"
                .into(),
        ),
    };
    adverse(tool, Path::new(output), stage)?;
    Ok(())
}

fn file_key(root: &Path, path: &Path) -> Result<String> {
    Ok(path
        .strip_prefix(root)?
        .to_str()
        .ok_or("Invalid UTF-8 output path")?
        .into())
}

fn active_files(document: &Path) -> Result<BTreeMap<String, String>> {
    let master = master_folder(document)?;
    let manifest = read(&master.join("manifest.json"))?;
    let report = read(&document.join("generated/manifest.json"))?;
    let package = document
        .join("generated")
        .join(text(&report["cargo_crate"]["path"])?);
    let members = [&manifest["source"], &manifest["semantic_ir"]]
        .into_iter()
        .chain(entries(&manifest["messages"]).map(|(_, value)| value));
    let manifest_path = master.join("manifest.json");
    let mut files = BTreeMap::from([(file_key(document, &manifest_path)?, sha(&manifest_path)?)]);
    for member in members {
        let path = master.join(text(member)?);
        files.insert(file_key(document, &path)?, sha(&path)?);
    }
    let prefix = file_key(document, &package)?;
    files.extend(
        inventory(&package)?
            .into_iter()
            .map(|(path, digest)| (format!("{prefix}/{path}"), digest)),
    );
    Ok(files)
}

fn qualified_report(document: &Path) -> Result<Value> {
    let mut report = read(&document.join("generated/manifest.json"))?;
    let catalogue = report["completion"]["catalogue_admission"]
        .as_object_mut()
        .ok_or("Missing catalogue report")?;
    for field in ["calls", "elapsed_ms", "evidence_review_calls", "usage"] {
        catalogue.remove(field);
    }
    report["completion"]["formalization"]
        .as_object_mut()
        .ok_or("Missing formalization report")?
        .remove("elapsed_ms");
    Ok(report)
}

fn cursor(document: &Path) -> Result<Value> {
    let source = self::document(document)?;
    let checkpoint = read(&source.with_file_name(format!("{}.json", checkpoint_prefix(&source)?)))?;
    Ok(checkpoint["catalogue_discovery"].clone())
}

fn prepare_resume(diagnostic: &Path, branch: &Path, output: &Path) -> Result<()> {
    let mut requests = Vec::new();
    for entry in fs::read_dir(diagnostic)? {
        let path = entry?.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".request.json"))
        {
            requests.push(path);
        }
    }
    requests.sort_unstable();
    if requests.len() < 24 {
        return Err("Resume needs the original 24-call diagnostic prefix".into());
    }
    let mut digests = Vec::new();
    for (index, path) in requests.iter().take(24).enumerate() {
        let stem = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".request.json"))
            .ok_or("Invalid diagnostic request name")?;
        for part in ["request", "reply"] {
            let path = path.with_file_name(format!("{stem}.{part}.json"));
            let digest = sha(&path)?;
            for byte in digest.as_bytes().as_chunks::<2>().0 {
                digests.push(u8::from_str_radix(std::str::from_utf8(byte)?, 16)?);
            }
            fs::copy(&path, receipt(output, index + 1, part))?;
        }
    }
    if sha_bytes(&digests)? != "8d8c03fa44ff58ab95dd0b286bd4dcb8e06080e4e5470c48fee606b4b803ff89" {
        return Err("Resume diagnostic prefix has a different original digest".into());
    }
    for turn in 27..=40 {
        for part in ["request", "reply"] {
            fs::copy(receipt(branch, turn, part), receipt(output, turn - 2, part))?;
        }
    }
    Ok(())
}

pub(super) fn interruption(args: &[String]) -> Result<()> {
    let [tool, diagnostic, output] = args else {
        return Err("Usage: source-interruption AIFIX DIAGNOSTIC_RECEIPTS OUTPUT".into());
    };
    let output = output_directory(Path::new(output))?;
    let reference = output.join("uninterrupted");
    let start = adverse(tool, &reference, "caption-origin")?;
    let branch = reference.join("adverse-receipts");
    let partial = output.join("interrupted");
    Segment {
        source: &start.source,
        receipts: &branch,
        output: &partial,
        last: 26,
        cache: &start.inputs,
        interrupt: true,
    }
    .play(tool, &start.metadata)?;
    let partial_doc = partial.join("document");
    let result = read(&partial.join("result.json"))?;
    let interrupted = cursor(&partial_doc)?;
    let row = planned_declaration(&partial, "r")?;
    if result["simulated_disconnects"] != json!([27])
        || interrupted["stop"] != "interrupted"
        || interrupted["pending_review"]["row_span"] != json!({"start":114703,"end":114777})
        || row["reason"] != "catalogue_row_review_interrupted"
        || row["outcome"] != "expected_but_missing"
        || row["pending_row_review"] != interrupted["pending_review"]["fingerprint"]
        || values(&row["focused_reviews"]).count() != 0
        || read(&partial_doc.join("generated/manifest.json"))?["counts"]["independently_verified_scopes"]
            != 12
    {
        return Err(
            "Interruption did not preserve the pending authority request and prior scopes".into(),
        );
    }
    let ordered = output_directory(&output.join("resume-receipts"))?;
    prepare_resume(Path::new(diagnostic), &branch, &ordered)?;
    let resumed = output.join("resumed");
    Segment {
        source: &document(&partial_doc)?,
        receipts: &ordered,
        output: &resumed,
        last: 38,
        cache: &partial,
        interrupt: false,
    }
    .play(tool, &start.metadata)?;
    let resumed_doc = resumed.join("document");
    let finished = cursor(&resumed_doc)?;
    let row = planned_declaration(&resumed, "r")?;
    if finished["stop"] != "complete"
        || !finished["pending_review"].is_null()
        || row["outcome"] != "represented"
        || row.get("pending_row_review").is_some()
    {
        return Err("Resumed authority request did not settle cleanly".into());
    }
    let uninterrupted = reference.join("continuation/document");
    if qualified_report(&uninterrupted)? != qualified_report(&resumed_doc)?
        || active_files(&uninterrupted)? != active_files(&resumed_doc)?
    {
        return Err("Resumed active publication differs from the uninterrupted archive".into());
    }
    let report = contracts(
        &resumed_doc,
        &output.join("resumed-consumer"),
        None,
        false,
        None,
    )?;
    write(&output.join("results.json"), &report)
}
