// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use std::{env, fs, path::Path, process::ExitCode};

use aiagents::workflows::{
    chunked_transform::{
        RequestStatusPolicy, generate_application_packet_rust, generate_application_request_rust,
        generate_message_batch, generate_message_rust, generate_stream_envelope_rust,
        generate_stream_frame_rust, generate_text_frame_rust, inspect_message_ir,
        prepare_message_ir, projected_message_task_with_request_status, publish_message_ir_json,
    },
    message_semantics::MessageReview,
};

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let usage = concat!(
        "Usage: aifix_message_context SOURCE REVIEW REQUIRED_ID...\n",
        "       aifix_message_context --ir SOURCE IR REQUIRED_ID...\n",
        "       aifix_message_context --inspect-ir SOURCE IR [--json]\n",
        "       aifix_message_context --batch-json SOURCE IR DIRECTORY\n",
        "       aifix_message_context --batch-rust SOURCE IR DIRECTORY [--allow-model-supported] [--request-status-policy VALUE REASON]\n",
        "       aifix_message_context --assess-ir PROFILE SOURCE IR MESSAGE_ID... [--allow-model-supported]\n",
        "       aifix_message_context --prepare-ir PROFILE SOURCE IR MESSAGE_ID... [--allow-model-supported]\n",
        "       aifix_message_context --generate-rust SOURCE IR MESSAGE_ID [--allow-model-supported]\n",
        "       aifix_message_context --generate-request-rust SOURCE IR MESSAGE_ID [--allow-model-supported] [--request-status-policy VALUE REASON]\n",
        "       aifix_message_context --generate-request-codec-rust SOURCE IR MESSAGE_ID [--allow-model-supported] [--request-status-policy VALUE REASON]\n",
        "       aifix_message_context --generate-success-response-rust SOURCE IR MESSAGE_ID [--allow-model-supported]\n",
        "       aifix_message_context --generate-success-response-codec-rust SOURCE IR MESSAGE_ID [--allow-model-supported]\n",
        "       aifix_message_context --generate-envelope-rust SOURCE IR MESSAGE_ID [--allow-model-supported]\n",
        "       aifix_message_context --generate-stream-frame-rust SOURCE IR MESSAGE_ID [--allow-model-supported]\n",
        "       aifix_message_context --generate-text-frame-rust SOURCE IR MESSAGE_ID [--allow-model-supported]"
    );
    let first = args.next().ok_or(usage)?;
    let (mode, profile, source_path) = match first.as_str() {
        "--assess-ir" | "--prepare-ir" => {
            let profile = args.next().ok_or(usage)?;
            (first.as_str(), Some(profile), args.next().ok_or(usage)?)
        }
        "--ir" | "--inspect-ir" | "--batch-rust" | "--batch-json" => {
            (first.as_str(), None, args.next().ok_or(usage)?)
        }
        "--generate-rust"
        | "--generate-request-rust"
        | "--generate-request-codec-rust"
        | "--generate-success-response-rust"
        | "--generate-success-response-codec-rust"
        | "--generate-envelope-rust"
        | "--generate-stream-frame-rust"
        | "--generate-text-frame-rust" => (first.as_str(), None, args.next().ok_or(usage)?),
        "--help" | "-h" => {
            println!("{usage}");
            return Ok(());
        }
        _ => ("review", None, first.clone()),
    };
    let source = fs::read_to_string(source_path).map_err(|error| error.to_string())?;
    let data = fs::read_to_string(args.next().ok_or(usage)?).map_err(|error| error.to_string())?;
    let mut roots = args.collect::<Vec<_>>();
    if mode == "--batch-json" {
        let [destination] = roots.as_slice() else {
            return Err(usage.into());
        };
        return publish_message_ir_json(&data, &source, Path::new(destination));
    }
    let request_status = match roots
        .iter()
        .position(|arg| arg == "--request-status-policy")
    {
        Some(index)
            if matches!(
                profile.as_deref(),
                Some("application_request" | "application_request_codec")
            ) || matches!(
                mode,
                "--generate-request-rust" | "--generate-request-codec-rust" | "--batch-rust"
            ) =>
        {
            let value = roots
                .get(index + 1)
                .ok_or(usage)?
                .parse::<u64>()
                .map_err(|_| "Request status values must be unsigned decimal integers")?;
            let reason = roots.get(index + 2).ok_or(usage)?.clone();
            if reason.trim().is_empty() {
                return Err("Supply a reason for the outgoing request status policy".into());
            }
            roots.drain(index..index + 3);
            Some(RequestStatusPolicy { value, reason })
        }
        Some(_) => return Err(usage.into()),
        None => None,
    };
    let allow_model_supported = (profile.is_some()
        || matches!(
            mode,
            "--generate-rust"
                | "--batch-rust"
                | "--generate-request-rust"
                | "--generate-request-codec-rust"
                | "--generate-success-response-rust"
                | "--generate-success-response-codec-rust"
                | "--generate-envelope-rust"
                | "--generate-stream-frame-rust"
                | "--generate-text-frame-rust"
        ))
        && roots
            .last()
            .is_some_and(|arg| arg == "--allow-model-supported");
    if allow_model_supported {
        roots.pop();
    }
    if mode == "--batch-rust" {
        let [destination] = roots.as_slice() else {
            return Err(usage.into());
        };
        return generate_message_batch(
            &data,
            &source,
            Path::new(destination),
            allow_model_supported,
            request_status.as_ref(),
        );
    }
    let context = match (mode, profile) {
        ("--inspect-ir", _) => match roots.as_slice() {
            [] => inspect_message_ir(&data, &source, false)?,
            [flag] if flag == "--json" => inspect_message_ir(&data, &source, true)?,
            _ => return Err(usage.into()),
        },
        ("--ir", _) => prepare_message_ir(&data, &source, &roots)?,
        ("--generate-rust", _) => match roots.as_slice() {
            [entity] => generate_message_rust(&data, &source, entity, allow_model_supported)?,
            _ => return Err(usage.into()),
        },
        ("--generate-request-rust", _) => match roots.as_slice() {
            [entity] => generate_application_request_rust(
                &data,
                &source,
                entity,
                allow_model_supported,
                request_status.as_ref(),
            )?,
            _ => return Err(usage.into()),
        },
        (
            "--generate-request-codec-rust"
            | "--generate-success-response-rust"
            | "--generate-success-response-codec-rust",
            _,
        ) => match roots.as_slice() {
            [entity] => {
                let scope = match mode {
                    "--generate-request-codec-rust" => "application_request_codec",
                    "--generate-success-response-rust" => "application_success_response",
                    _ => "application_success_response_codec",
                };
                generate_application_packet_rust(
                    &data,
                    &source,
                    entity,
                    scope,
                    allow_model_supported,
                    request_status.as_ref(),
                )?
            }
            _ => return Err(usage.into()),
        },
        ("--generate-envelope-rust", _) => match roots.as_slice() {
            [entity] => {
                generate_stream_envelope_rust(&data, &source, entity, allow_model_supported)?
            }
            _ => return Err(usage.into()),
        },
        ("--generate-text-frame-rust", _) => match roots.as_slice() {
            [entity] => generate_text_frame_rust(&data, &source, entity, allow_model_supported)?,
            _ => return Err(usage.into()),
        },
        ("--generate-stream-frame-rust", _) => match roots.as_slice() {
            [entity] => generate_stream_frame_rust(&data, &source, entity, allow_model_supported)?,
            _ => return Err(usage.into()),
        },
        (_, Some(profile)) => projected_message_task_with_request_status(
            &data,
            &source,
            &profile,
            &roots,
            mode == "--assess-ir",
            allow_model_supported,
            request_status.as_ref(),
        )?,
        _ => MessageReview::from_source(&data, &source)?.prepare(&roots)?,
    };
    println!("{context}");
    Ok(())
}

fn main() -> ExitCode {
    if let Err(error) = run() {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
