// SPDX-License-Identifier: Apache-2.0

use super::{extraction, fixtures::*, provider::*, provider_config};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{self, OpenOptions},
    io::{Read, Write},
    net::{Ipv4Addr, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

struct Receipt {
    request: Value,
    response: Vec<u8>,
}

struct Replay {
    receipts: VecDeque<Receipt>,
    next: usize,
    interrupt: Option<Value>,
    mismatches: Vec<usize>,
    disconnects: Vec<usize>,
    comparison: Option<Comparison>,
}

#[derive(Serialize)]
struct Origin {
    turn: usize,
    recorded_turn: Option<usize>,
    status: u16,
}

struct Comparison {
    port: u16,
    directory: PathBuf,
    matches: BTreeMap<String, VecDeque<(usize, Vec<u8>)>>,
    origins: Vec<Origin>,
}

impl Comparison {
    fn respond(&mut self, request: &Request, decoded: &Value) -> Result<Response> {
        let turn = self.origins.len() + 1;
        let prefix = self.directory.join("receipts").join(format!("{turn:05}"));
        fs::write(prefix.with_extension("request.json"), &request.body)?;
        let found = self
            .matches
            .get_mut(&decoded.to_string())
            .and_then(VecDeque::pop_front);
        let (recorded_turn, response) = if let Some((index, bytes)) = found {
            (
                Some(index),
                Response {
                    status: 200,
                    body: bytes,
                },
            )
        } else {
            (
                None,
                local_reply(self.port, request)
                    .unwrap_or_else(|error| Response::error(503, error.to_string())),
            )
        };
        fs::write(prefix.with_extension("reply.json"), &response.body)?;
        let origin = Origin {
            turn,
            recorded_turn,
            status: response.status,
        };
        let mut ledger = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.directory.join("call-origins.jsonl"))?;
        serde_json::to_writer(&mut ledger, &origin)?;
        ledger.write_all(b"\n")?;
        self.origins.push(origin);
        Ok(response)
    }
}

fn local_reply(port: u16, request: &Request) -> Result<Response> {
    let address = (Ipv4Addr::LOCALHOST, port).into();
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(10))?;
    stream.set_read_timeout(Some(Duration::from_secs(600)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    write!(
        stream,
        "POST {} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        request.path,
        request.body.len()
    )?;
    stream.write_all(&request.body)?;
    let mut bytes = Vec::new();
    const LIMIT: u64 = 32 * 1024 * 1024;
    stream.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err("Local model reply exceeds the qualification limit".into());
    }
    let end = bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or("Malformed local response")?;
    let headers = std::str::from_utf8(&bytes[..end])?;
    let status = headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or("Missing local model status")?
        .parse::<u16>()?;
    let body_length = bytes.len() - end - 4;
    for (name, value) in headers
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once(':'))
    {
        if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err("Unexpected transfer encoding in a local HTTP/1.0 response".into());
        }
        if name.eq_ignore_ascii_case("content-length")
            && value.trim().parse::<usize>()? != body_length
        {
            return Err("Truncated local model response".into());
        }
    }
    Ok(Response {
        status,
        body: bytes.split_off(end + 4),
    })
}

impl Replay {
    fn respond(&mut self, request: Request, output: &Path) -> Response {
        if request.method != "POST" || request.path != "/v1/chat/completions" {
            return Response::error(405, "Expected POST to the qualification endpoint");
        }
        let decoded = serde_json::from_slice::<Value>(&request.body).ok();
        if let Some(comparison) = &mut self.comparison {
            return match decoded {
                Some(decoded) => comparison
                    .respond(&request, &decoded)
                    .unwrap_or_else(|error| Response::error(500, error.to_string())),
                None => Response::error(400, "Invalid JSON request"),
            };
        }
        if self.receipts.is_empty()
            && decoded.is_some()
            && self.interrupt.as_ref() == decoded.as_ref()
        {
            self.disconnects.push(self.next);
            return Response::error(503, "Recorded qualification interruption");
        }
        if let Some(receipt) = self
            .receipts
            .pop_front_if(|receipt| Some(&receipt.request) == decoded.as_ref())
        {
            self.next += 1;
            return Response {
                status: 200,
                body: receipt.response,
            };
        }
        self.mismatches.push(self.next);
        let path = output.join(format!(
            "mismatch-{:03}-{:05}.request.json",
            self.mismatches.len(),
            self.next
        ));
        let result = if let Some(decoded) = decoded {
            write(&path, &decoded)
        } else {
            fs::write(&path, request.body).map_err(Into::into)
        };
        if let Err(error) = result {
            return Response::error(500, format!("Could not preserve request mismatch: {error}"));
        }
        Response::error(409, "Request differs from recorded input")
    }
}

pub fn execute(args: &[String]) -> Result<()> {
    let [tool, source, receipts, output, first, last, options @ ..] = args else {
        return Err(
            "Usage: replay TOOL SOURCE RECEIPTS OUTPUT FIRST LAST --cache-model MODEL".into(),
        );
    };
    let tool = Path::new(tool).canonicalize()?;
    let source = Path::new(source).canonicalize()?;
    let receipts = Path::new(receipts).canonicalize()?;
    let first = first.parse::<usize>()?;
    let last = last.parse::<usize>()?;
    if first == 0 || last < first || last == usize::MAX {
        return Err("Invalid receipt interval".into());
    }
    let mut cache_model = None;
    let mut audit_cache = None;
    let mut fresh = false;
    let mut analysis_only = false;
    let mut interrupt_at_end = false;
    let mut provider_name = "recorded";
    let mut local_port = None;
    let mut options = options.iter().map(String::as_str);
    while let Some(option) = options.next() {
        match option {
            "--cache-model" => cache_model = Some(options.next().ok_or("Missing cache model")?),
            "--provider-name" => provider_name = options.next().ok_or("Missing provider name")?,
            "--audit-cache-from" => {
                audit_cache = Some(Path::new(
                    options.next().ok_or("Missing audit cache directory")?,
                ))
            }
            "--fresh" => fresh = true,
            "--analysis-only" => analysis_only = true,
            "--interrupt-at-end" => interrupt_at_end = true,
            "--local-comparison-port" => {
                let port = options
                    .next()
                    .ok_or("Missing local comparison port")?
                    .parse::<u16>()?;
                if port == 0 {
                    return Err("The comparison port must be nonzero".into());
                }
                local_port = Some(port);
            }
            _ => return Err(format!("Unknown replay option: {option}").into()),
        }
    }
    let cache_model = cache_model.ok_or("--cache-model is required")?;
    if interrupt_at_end && local_port.is_some() {
        return Err("Local comparison cannot simulate an ordered replay interruption".into());
    }
    let request_path = |n| receipts.join(format!("{n:05}.request.json"));
    let mut recorded = VecDeque::new();
    for index in first..=last {
        recorded.push_back(Receipt {
            request: read(&request_path(index))?,
            response: fs::read(receipts.join(format!("{index:05}.reply.json")))?,
        });
    }
    let model = recorded[0].request["model"]
        .as_str()
        .ok_or("Missing receipt model")?
        .to_owned();
    let interrupt = if interrupt_at_end {
        Some(read(&request_path(last + 1))?)
    } else {
        None
    };

    let output = output_directory(Path::new(output))?;
    let comparison = if let Some(port) = local_port {
        fs::create_dir(output.join("receipts"))?;
        let mut matches = BTreeMap::<_, VecDeque<_>>::new();
        for (index, receipt) in (first..).zip(recorded.drain(..)) {
            matches
                .entry(receipt.request.to_string())
                .or_default()
                .push_back((index, receipt.response));
        }
        Some(Comparison {
            port,
            directory: output.clone(),
            matches,
            origins: Vec::new(),
        })
    } else {
        None
    };
    let document_dir = output.join("document");
    let hashes = copy_input(&source, &document_dir, !fresh, audit_cache.is_some())?;
    let document = document_dir.join(source.file_name().ok_or("Missing source name")?);
    if let Some(cache) = audit_cache {
        for name in [
            "assertion-cache",
            "assertion-verification",
            "relation-cache",
            "table-roles",
            "candidate-equivalence",
            "semantic-verification",
            "semantic-review",
        ] {
            let path = format!("audit.json.{name}.json");
            if cache.join(&path).is_file() {
                fs::copy(cache.join(&path), output.join(path))?;
            }
        }
    }

    let state = Arc::new(Mutex::new(Replay {
        receipts: recorded,
        next: first,
        interrupt,
        mismatches: Vec::new(),
        disconnects: Vec::new(),
        comparison,
    }));
    let provider = {
        let state = state.clone();
        let directory = output.clone();
        Provider::start(move |request| state.lock().unwrap().respond(request, &directory))?
    };
    let config_dir = output.join("config");
    fs::create_dir(&config_dir)?;
    let config = config_dir.join("config.json");
    write(
        &config,
        &provider_config(&provider.endpoint(), provider_name, &model),
    )?;
    let mut command = extraction(
        &tool,
        &document,
        &config,
        &output.join("audit.json"),
        cache_model,
        false,
    );
    command.env("AIFIX_ANALYSIS_ONLY", if analysis_only { "1" } else { "0" });
    for name in [
        "AIFIX_EXPORT_PARAMETER_INVENTORY",
        "AIFIX_STRUCTURE_LLM_REPLAY",
    ] {
        command.env(name, "0");
    }
    for name in [
        "AIFIX_LLM_TABLE_ROLES",
        "AIFIX_LLM_STRUCTURE",
        "AIFIX_SEMANTIC_VERIFY",
        "AIFIX_ASSERTION_VERIFY",
        "AIFIX_RELATION_EXTRACT",
    ] {
        command.env(name, "1");
    }
    command.args(["--document-wide", "generated"]);
    let started = Instant::now();
    let exit = run(&mut command, &output.join("run.log"))?;
    drop(provider);
    let state = state.lock().map_err(|_| "Replay provider panicked")?;
    let preserved = hashes.iter().all(|(name, digest)| {
        source
            .parent()
            .and_then(|folder| sha(&folder.join(name)).ok())
            .is_some_and(|actual| actual == *digest)
    });
    let mut result = json!({
        "exit": exit, "starting_input": if fresh { "source_only" } else { "compatible_checkpoint" },
        "tool_sha256": sha(&tool)?, "input_hashes": hashes, "first": first, "last": last,
        "replayed": state.next - first, "mismatches": state.mismatches, "inference_calls": 0,
    });
    if analysis_only {
        result["analysis_only"] = json!(true);
    }
    if interrupt_at_end {
        result["simulated_disconnects"] = json!(state.disconnects);
    }
    if let Some(comparison) = &state.comparison {
        let cached = comparison
            .origins
            .iter()
            .filter(|row| row.recorded_turn.is_some())
            .count();
        let errors = comparison
            .origins
            .iter()
            .filter(|row| row.status != 200)
            .count();
        result["mode"] = json!("exact_request_matches_and_local_inference");
        result["elapsed_seconds"] = json!(started.elapsed().as_secs_f64());
        result["replayed"] = json!(cached);
        result["inference_calls"] = json!(comparison.origins.len() - cached);
        result["provider_errors"] = json!(errors);
        write(&output.join("result.json"), &result)?;
        return if preserved && exit == 0 && errors == 0 {
            Ok(())
        } else {
            Err("Local comparison failed. Inspect result.json and run.log.".into())
        };
    }
    write(&output.join("result.json"), &result)?;
    let outcome_valid = if interrupt_at_end {
        exit != 0
            && !state.disconnects.is_empty()
            && read(&document_dir.join("generated/manifest.json")).is_ok_and(|manifest| {
                manifest["completion"]["termination"]["classification"] == "provider_interruption"
            })
    } else {
        exit == 0
    };
    if preserved && outcome_valid && state.mismatches.is_empty() && state.receipts.is_empty() {
        Ok(())
    } else {
        Err("Replay failed or diverged. Inspect result.json and run.log.".into())
    }
}

/// Capture ordinary extraction through the same provider used for receipt
/// comparisons. An empty lookup means every server answer is newly inferred.
pub(super) fn record_extraction(args: &[String]) -> Result<()> {
    let [tool, source, output, port, model, cache_model, options @ ..] = args else {
        return Err(
            "Usage: record-extraction TOOL SOURCE OUTPUT PORT MODEL CACHE_MODEL [--resume-run RUN]"
                .into(),
        );
    };
    let tool = Path::new(tool).canonicalize()?;
    let source = Path::new(source).canonicalize()?;
    let port: u16 = port.parse()?;
    if port == 0 {
        return Err("Expected a nonzero model server port".into());
    }
    let previous = match options {
        [] => None,
        [flag, run] if flag == "--resume-run" => {
            let run = Path::new(run).canonicalize()?;
            let pin = read(&run.join("results.json"))?;
            if pin["model"] != model.as_str()
                || pin["cache_identity"] != cache_model.as_str()
                || pin["source_sha256"] != sha(&source)?
                || source.parent() != Some(run.join("document").as_path())
            {
                return Err("Source, model or cache identity differs from the recorded run".into());
            }
            Some(run)
        }
        _ => return Err("Expected optional --resume-run RUN".into()),
    };
    let output = output_directory(Path::new(output))?;
    fs::create_dir(output.join("receipts"))?;
    let state = Arc::new(Mutex::new(Comparison {
        port,
        directory: output.clone(),
        matches: BTreeMap::new(),
        origins: Vec::new(),
    }));
    let provider = {
        let state = state.clone();
        Provider::start(move |request| {
            if request.method != "POST" || request.path != "/v1/chat/completions" {
                return Response::error(405, "Expected POST to the recording endpoint");
            }
            let decoded = match serde_json::from_slice(&request.body) {
                Ok(decoded) => decoded,
                Err(error) => return Response::error(400, error.to_string()),
            };
            state
                .lock()
                .unwrap()
                .respond(&request, &decoded)
                .unwrap_or_else(|error| Response::error(500, error.to_string()))
        })?
    };
    let document_dir = output.join("document");
    copy_input(
        &source,
        &document_dir,
        previous.is_some(),
        previous.is_some(),
    )?;
    let starting_inputs = inventory(&document_dir)?;
    if let Some(run) = &previous {
        for item in fs::read_dir(run)? {
            let item = item?;
            if item.file_type()?.is_file()
                && item
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name == "audit.json" || name.starts_with("audit.json."))
            {
                fs::copy(item.path(), output.join(item.file_name()))?;
            }
        }
    }
    let document = document_dir.join(source.file_name().ok_or("Missing source name")?);
    let config_dir = output.join("config");
    fs::create_dir(&config_dir)?;
    let config_path = config_dir.join("config.json");
    let config = aiagents::config::Config {
        provider: "atomic-native".into(),
        providerlist: vec![aiagents::config::AIProvider {
            name: "atomic-native".into(),
            model: model.clone(),
            endpoint: provider.endpoint(),
            active: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    write(&config_path, &serde_json::to_value(config)?)?;
    let start = Instant::now();
    let exit = run(
        &mut extraction(
            &tool,
            &document,
            &config_path,
            &output.join("audit.json"),
            cache_model,
            false,
        ),
        &output.join("run.log"),
    )?;
    let calls = provider.requests();
    let state = state.lock().unwrap();
    let failed = state
        .origins
        .iter()
        .filter(|origin| origin.status != 200)
        .count();
    write(
        &output.join("results.json"),
        &json!({
            "binary_sha256":sha(&tool)?, "source_sha256":sha(&source)?, "source_copy_equal":sha(&source)? == sha(&document)?,
            "mode":if previous.is_some() {"checkpoint_native"} else {"fresh_native"}, "starting_input_hashes": starting_inputs,
            "model":model, "cache_identity":cache_model, "requests":calls,
            "http_failures":failed, "child_exit":exit, "elapsed_seconds":start.elapsed().as_secs_f64(),
        }),
    )?;
    if exit != 0 || failed > 0 || state.origins.len() != calls {
        return Err("Fresh extraction reported a workflow or provider failure. See the saved receipts and run log.".into());
    }
    Ok(())
}
