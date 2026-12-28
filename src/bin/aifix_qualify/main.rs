// SPDX-License-Identifier: Apache-2.0

mod atomic_experiment;
mod atomic_omission;
mod atomic_reference;
mod atomic_two_stage;
mod boundaries;
mod checkpoint;
mod condition_probes;
mod consumer;
mod conversion;
mod corpus;
mod cost;
mod experiment_receipts;
mod extraction;
mod extraction_admission;
mod extraction_experiments;
mod extraction_pilot;
mod extraction_trace;
mod field_conditions;
mod field_history;
mod field_presence_trial;
mod field_publication;
mod field_review_bindings;
mod fixtures;
mod gauge;
mod historical_consumer;
mod historical_records;
mod historical_snapshot;
mod hybrid;
mod inventory;
mod ledger;
mod ledger_receipts;
mod matrix;
mod metrics;
mod obligation;
mod protocol_controls;
mod provider;
mod publication;
mod recover_checkpoint;
mod reliable_histories;
mod replay;
mod revf_oracle;
mod saved_ir;
mod source_contracts;
mod source_histories;
mod source_prose;
mod staged_applicability;
mod structural_binding;
mod structural_contrast;
mod structural_owners;
mod structural_publication;
mod structural_score;
mod typed_codegen;
mod wire_history;
mod wire_trace;

use fixtures::Result;
use serde_json::{Value, json};
use std::{
    env,
    path::Path,
    process::{Command, ExitCode},
};

fn provider_config(endpoint: &str, name: &str, model: &str) -> Value {
    json!({
        "provider": name,
        "providerlist": [{
            "name": name, "model": model, "endpoint": endpoint, "active": true,
            "comment": "", "source": "", "api_key": "", "insecure": false,
            "llmbin": "", "llmmodeldir": "", "llmparam": [],
        }],
        "taskproviderlist": [],
        "max_try_count": {"max_workflow_fail": 1, "max_tool_call_fail": 0},
        "queue_length_max": 20, "queue_length_save": 10,
        "scanendfilter": [], "scanfullfilter": [], "writefilter": [], "readfilter": [],
    })
}

fn offline_config(path: &Path, endpoint: &str) -> Result<Value> {
    let mut config = fixtures::read(path)?;
    for provider in config["providerlist"]
        .as_array_mut()
        .ok_or("Invalid provider list")?
    {
        provider["endpoint"] = json!(endpoint);
        provider["llmbin"] = json!("");
        provider["llmparam"] = json!([]);
        provider["llmmodeldir"] = json!("");
        provider["api_key"] = json!("");
    }
    Ok(config)
}

fn extraction(
    tool: &Path,
    document: &Path,
    config: &Path,
    audit: &Path,
    cache_model: &str,
    offline: bool,
) -> Command {
    let mut command = Command::new(tool);
    command
        .current_dir(document.parent().expect("copied document has a parent"))
        .env("AIFIX_COVERAGE_AUDIT_JSON", audit)
        .env("AIFIX_ASSERTION_CACHE_MODEL", cache_model)
        .env("AIFIX_OFFLINE_REPLAY", if offline { "1" } else { "0" })
        .env("AIFIX_IDENTITY_REPLAY", if offline { "1" } else { "0" })
        .args(["-c"])
        .arg(config)
        .args(["-f", ".", "-t", "extract_message_tables", "-a"])
        .arg(
            document
                .file_name()
                .expect("copied document has a filename"),
        );
    command
}

const USAGE: &str = r"Usage: aifix_qualify COMMAND [ARGS]

Repository and build evidence
  inventory REPOSITORY
  guard REPOSITORY
  recover-bnf MARKDOWN PDF OUTPUT [--source-url URL] [--publisher-text TEXT]

Offline publication and consumers
  boundaries BIN_DIR RUN_DIR CONFIG OUTPUT --cache-model MODEL
  checkpoint SOURCE OUTPUT [--bin-dir DIR] [--cache-model MODEL] [--expect-incompatible | --expect-invalid-reviews]
  matrix <master|checkpoint> BASELINE CANDIDATE INPUTS OUTPUT [--jobs N] [--cache-model MODEL]
          [--historical-policy obligation|reliable|source | --typed-corpus]
  saved-ir CONTEXT_BIN INPUTS_JSON OUTPUT
  historical-ir POLICY BASELINE_OUTPUT CANDIDATE_OUTPUT
  historical-checkpoints POLICY CASES ORIGINAL_REPORT
  historical-master POLICY CASES MASTERS_JSON
  historical-corpus CASES ARCHIVED_SUMMARY
  typed-codegen CONTEXT_BIN MASTER_MANIFEST OUTPUT [--baseline BATCH] [--message ID]
  consumer TESTS_DIR OUTPUT EXPECTED_TESTS ALIAS=BATCH_DIR [...]
  historical-consumer ORACLE_ARCHIVE BMIP_REFERENCE AMIP_BATCH BMIP_BATCH OUTPUT
  revf-oracle MASTER GENERATED OUTPUT [--require NAME ...]

Replay and source evidence
  replay AIFIX SOURCE RECEIPTS OUTPUT FIRST LAST --cache-model MODEL [--fresh] [--analysis-only]
         [--provider-name NAME] [--audit-cache-from DIR] [--interrupt-at-end|--local-comparison-port PORT]
  call-cost RECEIPTS [--turns FIRST LAST]
  atomic-reference SOURCE OUTPUT LEGACY_REFERENCE...
  structural-binding SOURCE CASES OUTPUT --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS
  structural-contrast SOURCE CASES OUTPUT --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS [--master MANIFEST]
  structural-owners SOURCE MASTER_DIR WINDOWS ORIGINAL_RECEIPTS OUTPUT --port PORT|--replay DIR MODEL SEED CAP
  structural-score GRADES OUTPUT BINDING_RESULT... [--sole-owner-control]
  structural-publication pair BASE_MASTER BASE_GENERATED NEW_MASTER NEW_GENERATED OUTPUT | matrix MATRIX_DIR OUTPUT
  field-publication pair BASE_MASTER BASE_GENERATED NEW_MASTER NEW_GENERATED OUTPUT | matrix MATRIX_DIR OUTPUT
  field-publication mutations CONTEXT_BIN SOURCE MASTER_DIR OUTPUT
  field-publication reviews CONTEXT_BIN SOURCE MASTER_DIR ORIGINAL_RECEIPTS OUTPUT
  field-publication review-pair BASE_MASTER BASE_GENERATED NEW_MASTER NEW_GENERATED OUTPUT
  atomic-two-stage SOURCE WINDOWS OUTPUT primary|held-out --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS [--scope-review-from ARCHIVE]
  atomic-review-conditions SOURCE CASES OUTPUT --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS
      [--locate-premises | --reference-controls] (use the frozen premise reference for CASES)
      [--number-excerpts | --offer-occurrences] (use the frozen occurrence reference for CASES)
  atomic-review-owner-rows MASTER_DIR OCCURRENCE_REFERENCE NUMBERED_RESULT OUTPUT
 atomic-review-linked-clauses MASTER_DIR CASES TARGET_NAMES ORIGINAL_RECEIPTS OUTPUT --port PORT|--replay DIR
  atomic-review-omission MASTER DIAGNOSTIC REGION ENTRY CONTEXT_BIN OUTPUT --port PORT | --replay DIR
  metrics MANIFEST [--source-plan PLAN] [--checkpoint CHECKPOINT] [--against MANIFEST]
  loss-ledger REFERENCE RUN RECEIPTS OUTPUT [--previous LEDGER] [--reference-receipts DIR]
  field-presence-trial MASTER_DIR CONTROLS OUTPUT --port PORT|--replay DIR MODEL SEED CAP [--decision-only]
  field-clause-roles MASTER_DIR CONTROLS FOCI OUTPUT --port PORT|--replay DIR MODEL SEED CAP
  staged-applicability RUN RECEIPTS TURN CANDIDATE FACT_INDEX FOCI CASE OUTPUT
  field-history RUN RECEIPTS OUTPUT [--verify-fixture] [--compare-publication RUN] [--checkpoints DIR]
  wire-trace RUN OUTPUT [--receipts DIR]
  unpack-checkpoint EXPORT OUTPUT [--checkpoint-sha256 SHA]
  source-history, source-adverse, source-interruption, source-contracts, source-prose
  wire-history, reliable-histories, gauge, interval-api, mixed-presence, modes
  nested-offsets, publication-reuse, field-conditions, obligation-api, obligation-records

Archived extraction experiments
  extraction-pilot, extraction-matrix, extraction-trace, extraction-admission
  extraction-losses, dossier-ablation, hybrid-follow-up
";

fn execute() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let Some((command, args)) = args.split_first() else {
        return Err(USAGE.into());
    };
    match command.as_str() {
        "atomic-reference" => atomic_reference::execute(args),
        "record-extraction" => replay::record_extraction(args),
        "atomic-extract" => atomic_experiment::execute(args),
        "structural-binding" => structural_binding::execute(args),
        "structural-contrast" => structural_contrast::execute(args),
        "structural-score" => structural_score::execute(args),
        "structural-owners" => structural_owners::execute(args),
        "structural-publication" => structural_publication::execute(args, false),
        "field-publication" => structural_publication::execute(args, true),
        "atomic-two-stage" => atomic_two_stage::execute(args),
        "atomic-review-conditions" => condition_probes::execute(args),
        "atomic-review-owner-rows" => condition_probes::owner_rows::execute(args),
        "atomic-review-linked-clauses" => condition_probes::linked_clauses::execute(args),
        "atomic-compare" => atomic_experiment::compare(args),
        "atomic-review-omission" => atomic_omission::execute(args),
        "boundaries" => boundaries::execute(args),
        "call-cost" => cost::execute(args),
        "extraction-matrix" => extraction_experiments::matrix(args),
        "dossier-ablation" => extraction_experiments::dossier(args),
        "saved-ir" => saved_ir::execute(args),
        "historical-checkpoints" => matrix::archived_checkpoints(args),
        "historical-corpus" => corpus::archived(args),
        "historical-consumer" => historical_consumer::execute(args),
        "revf-oracle" => revf_oracle::execute(args),
        "historical-master" => historical_snapshot::execute(args),
        "historical-ir" => historical_records::ir_boundary(args),
        "reliable-histories" => reliable_histories::execute(args),
        "obligation-api" => obligation::api(args),
        "obligation-records" => obligation::records(args),
        "field-conditions" => field_conditions::execute(args),
        "wire-history" => wire_history::execute(args),
        "source-history" => source_histories::history(args),
        "source-adverse" => source_histories::adverse_cli(args),
        "source-interruption" => source_histories::interruption(args),
        "source-contracts" => source_contracts::execute(args),
        "source-prose" => source_prose::execute(args),
        "extraction-pilot" => extraction_pilot::pilot(args),
        "extraction-losses" => extraction_pilot::losses(args),
        "unpack-checkpoint" => recover_checkpoint::execute(args),
        "extraction-admission" => extraction_admission::execute(args),
        "extraction-trace" => extraction_trace::execute(args),
        "checkpoint" => checkpoint::execute(args),
        "recover-bnf" => conversion::execute(args),
        "consumer" => consumer::execute(args),
        "inventory" | "guard" => inventory::execute(args, command == "guard"),
        "matrix" => matrix::execute(args),
        "metrics" => metrics::execute(args),
        "loss-ledger" => ledger::execute(args),
        "field-history" => field_history::execute(args),
        "field-presence-trial" => field_presence_trial::execute(args),
        "field-clause-roles" => field_presence_trial::execute_roles(args),
        "staged-applicability" => staged_applicability::execute(args),
        "wire-trace" => wire_trace::execute(args),
        "nested-offsets" => protocol_controls::nested_offsets(args),
        "mixed-presence" => protocol_controls::mixed_presence(args),
        "interval-api" => protocol_controls::interval_api(args),
        "publication-reuse" => publication::reuse(args),
        "gauge" => gauge::execute(args),
        "hybrid-follow-up" => hybrid::execute(args),
        "modes" => publication::modes(args),
        "typed-codegen" => typed_codegen::execute(args),
        "replay" => replay::execute(args),
        "-h" | "--help" => {
            print!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/qualification/fixture_support.rs"]
mod qualification_fixture;
