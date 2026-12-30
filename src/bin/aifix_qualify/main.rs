// SPDX-License-Identifier: Apache-2.0

mod atomic_experiment;
mod atomic_omission;
mod atomic_reference;
mod atomic_two_stage;
mod batch_fingerprints;
mod boundaries;
mod branch_trial;
mod cargo_results;
mod catalogue_occurrences;
mod catalogue_readers;
mod catalogue_receipts;
mod catalogue_role_trial;
mod checkpoint;
mod condition_probes;
mod consumer;
mod continuation_input;
mod conversion;
mod corpus;
mod cost;
mod experiment_receipts;
mod extraction;
mod extraction_admission;
mod extraction_experiments;
mod extraction_pilot;
mod extraction_trace;
mod field_clause_witness;
mod field_conditions;
mod field_history;
mod field_presence_trial;
mod field_probe_cases;
mod field_property_readers;
mod field_publication;
mod field_review_bindings;
mod field_review_matrix;
mod field_review_queue;
mod fixtures;
mod gauge;
mod grade_totals;
mod historical_consumer;
mod historical_records;
mod historical_snapshot;
mod hybrid;
mod image_verification;
mod inventory;
mod ledger;
mod ledger_receipts;
mod legacy_consumers;
mod loss_controls;
mod loss_coverage;
mod loss_delta;
mod loss_examples;
mod loss_grid;
mod loss_history;
mod loss_passages;
mod loss_publish;
mod loss_records;
mod loss_reference;
mod loss_runtime;
mod loss_traffic;
mod material_verification;
mod matrix;
mod metrics;
mod obligation;
mod owner_state;
mod paired_properties;
mod peer_row_trial;
mod production_history;
mod protocol_controls;
mod provider;
mod publication;
mod range_checkpoints;
mod range_publication;
mod recording_comparison;
mod recover_checkpoint;
mod reliable_histories;
mod replay;
mod revf_oracle;
mod runtime_summary;
mod saved_ir;
mod source_atlas;
mod source_contracts;
mod source_histories;
mod source_prose;
mod staged_applicability;
mod structural_binding;
mod structural_contrast;
mod structural_owners;
mod structural_publication;
mod structural_score;
mod table_cell_witnesses;
mod tool_timing;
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
  inventory REPOSITORY [--scope DIRECTORY]...
  guard REPOSITORY [--scope DIRECTORY]...
 verify-cargo-results DEBUG RELEASE COVERAGE LCOV OUTPUT
  recover-bnf MARKDOWN PDF OUTPUT [--source-url URL] [--publisher-text TEXT]

Offline publication and consumers
  boundaries BIN_DIR RUN_DIR CONFIG OUTPUT --cache-model MODEL
  checkpoint SOURCE OUTPUT [--bin-dir DIR] [--cache-model MODEL] [--expect-incompatible | --expect-invalid-reviews]
  production-history SNAPSHOT OUTPUT --bin-dir DIR [--reviewed-output FILE]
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
  legacy-consumers ORACLES AMIP_BATCH BMIP_BATCH OUTPUT EXPECTED
  revf-oracle MASTER GENERATED OUTPUT [--field-matrix] [--require NAME ...]

Replay and source evidence
  replay AIFIX SOURCE RECEIPTS OUTPUT FIRST LAST --cache-model MODEL [--fresh] [--analysis-only]
         [--provider-name NAME] [--audit-cache-from DIR] [--interrupt-at-end|--local-comparison-port PORT]
  call-cost RECEIPTS [--turns FIRST LAST]
  atomic-reference SOURCE OUTPUT LEGACY_REFERENCE...
  structural-binding SOURCE CASES OUTPUT --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS
  structural-contrast SOURCE CASES OUTPUT --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS [--master MANIFEST]
  paired-properties SOURCE CASES OUTPUT --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS [--references|--interpretation] [CASE_ID]
branch-witnesses SOURCE OWNER ROW_START ROW_END OUTPUT
field-review-matrix REFERENCE COVERAGE OUTPUT NAME=HISTORY...
field-review-queue REFERENCE BEFORE AFTER OUTPUT
field-denial-ledger REFERENCE OUTPUT NAME=HISTORY...
field-property-readers REFERENCE DOCUMENT IR READER OUTPUT
field-probe-cases SOURCE REFERENCE OUTPUT [--denials FIELD_DENIAL_LEDGER]
loss-coverage SOURCE REFERENCE GUIDE_DIR OUTPUT
loss-history REFERENCE DOCUMENT AUDIT_PREFIX|- RECEIPTS|- OUTPUT [--publication MASTER GENERATED]
loss-grade-totals REFERENCE OUTPUT NAME=HISTORY...
range-checkpoints MATRIX_DIRECTORY REFERENCE OUTPUT
range-publication REFERENCE DOCUMENT IR READER OWNER KEY OUTPUT
loss-controls REFERENCE COVERAGE HISTORY MASTER OUTPUT
loss-runtime OUTPUT NAME=RUN...
loss-runtime-summary RUNTIME RUN_ROOT OUTPUT
loss-review-pairs CONTROL_HISTORY CANDIDATE_HISTORY OUTPUT
loss-delta BEFORE_HISTORY AFTER_HISTORY OUTPUT
loss-examples REFERENCE DOCUMENT OUTPUT [--catalogue GUIDE]
loss-grid REFERENCE HISTORY MASTER RECEIPTS|- OUTPUT
loss-passage REFERENCE HISTORY MASTER START END OUTPUT
loss-material DIRECTORY NAME=GRID...
verify-loss-material SOURCE REFERENCE COVERAGE PUBLISHED TRACES OUTPUT
verify-loss-images SOURCE REFERENCE REVIEW TRACES INPUTS OUTPUT
loss-evidence wire|controls|examples|passage OUTPUT NAME=INPUT...
loss-supplement PRIMARY EXTENDED OUTPUT NAME=HISTORY...
loss-publish REFERENCE COVERAGE DIRECTORY NAME=HISTORY...
loss-reference SOURCE GUIDE_DIR OUTPUT [--additional FACETS]
source-atlas SOURCE OUTPUT
owner-state DOCUMENT OWNER SPELLING OUTPUT [--expect SNAPSHOT]
owner-evidence-at DOCUMENT OWNER START END OUTPUT [--expect-no-attachment]
 peer-row-trial SOURCE RECEIPTS CASES OUTPUT --port PORT|--replay DIR
 compare-recordings CONTROL CANDIDATE OUTPUT
 compare-replay-publication ORDINARY_RUN EXACT_REPLAY OUTPUT
 restore-continuation-input COMPLETED_RUN PINNED_RUN OUTPUT
 catalogue-role-trial CONTROL_RUN CANDIDATE_RUN FIRST LAST OUTPUT --port PORT|--replay DIR
 catalogue-readers DOCUMENT IR BASE_READER CANDIDATE_READER REVIEWED_OFFSET OTHER_OFFSET OUTPUT
 catalogue-occurrences DOCUMENT REFERENCE|- EXTRA_TSV|- OUTPUT
table-cell-witnesses DOCUMENT OUTPUT
 verify-catalogue-receipts RECEIPTS OUTPUT
  record-extraction TOOL SOURCE OUTPUT PORT MODEL CACHE_MODEL [--resume-run RUN]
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
 field-clause-witness MASTER OUTPUT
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
        "compare-recordings" => recording_comparison::execute(args),
        "compare-replay-publication" => recording_comparison::replay_publication(args),
        "restore-continuation-input" => continuation_input::execute(args),
        "catalogue-role-trial" => catalogue_role_trial::execute(args),
        "catalogue-readers" => catalogue_readers::execute(args),
        "catalogue-occurrences" => catalogue_occurrences::execute(args),
        "table-cell-witnesses" => table_cell_witnesses::execute(args),
        "verify-catalogue-receipts" => catalogue_receipts::execute(args),
        "verify-cargo-results" => cargo_results::execute(args),
        "verify-batch-fingerprints" => batch_fingerprints::execute(args),
        "record-extraction" => replay::record_extraction(args),
        "atomic-extract" => atomic_experiment::execute(args),
        "structural-binding" => structural_binding::execute(args),
        "structural-contrast" => structural_contrast::execute(args),
        "paired-properties" => paired_properties::execute(args),
        "branch-witnesses" => branch_trial::execute(args),
        "field-review-matrix" => field_review_matrix::execute(args),
        "loss-grade-totals" => grade_totals::execute(args),
        "field-review-queue" => field_review_queue::execute(args),
        "field-denial-ledger" => field_review_queue::denial_ledger(args),
        "field-property-readers" => field_property_readers::execute(args),
        "field-probe-cases" => field_probe_cases::execute(args),
        "loss-coverage" => loss_coverage::execute(args),
        "range-checkpoints" => range_checkpoints::execute(args),
        "range-publication" => range_publication::execute(args),
        "loss-controls" => loss_controls::execute(args),
        "loss-runtime" => loss_runtime::execute(args),
        "loss-runtime-summary" => runtime_summary::execute(args),
        "loss-review-pairs" => loss_delta::reviews(args),
        "loss-delta" => loss_delta::execute(args),
        "loss-examples" => loss_examples::execute(args),
        "loss-grid" => loss_grid::execute(args),
        "loss-passage" => loss_passages::execute(args),
        "loss-material" => loss_publish::material(args),
        "verify-loss-material" => material_verification::execute(args),
        "verify-loss-images" => image_verification::execute(args),
        "loss-evidence" => loss_publish::evidence(args),
        "loss-supplement" => loss_publish::supplement(args),
        "loss-publish" => loss_publish::execute(args),
        "loss-history" => loss_history::execute(args),
        "loss-reference" => loss_reference::execute(args),
        "source-atlas" => source_atlas::execute(args),
        "owner-state" => owner_state::execute(args),
        "owner-evidence-at" => owner_state::evidence_at(args),
        "peer-row-trial" => peer_row_trial::execute(args),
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
        "legacy-consumers" => legacy_consumers::execute(args),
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
        "production-history" => production_history::execute(args),
        "recover-bnf" => conversion::execute(args),
        "consumer" => consumer::execute(args),
        "inventory" | "guard" => inventory::execute(args, command == "guard"),
        "matrix" => matrix::execute(args),
        "metrics" => metrics::execute(args),
        "loss-ledger" => ledger::execute(args),
        "field-history" => field_history::execute(args),
        "field-clause-witness" => field_clause_witness::execute(args),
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
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|command| command == "time-tool") {
        return match tool_timing::execute(args) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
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
