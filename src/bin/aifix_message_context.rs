// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use std::{env, fs, process::ExitCode};

use aiagents::workflows::{
    chunked_transform::{
        inspect_message_ir, prepare_message_ir, projected_message_task_with_policy,
    },
    message_semantics::MessageReview,
};

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let usage = concat!(
        "Usage: aifix_message_context SOURCE REVIEW REQUIRED_ID...\n",
        "       aifix_message_context --ir SOURCE IR REQUIRED_ID...\n",
        "       aifix_message_context --inspect-ir SOURCE IR [--json]\n",
        "       aifix_message_context --assess-ir PROFILE SOURCE IR MESSAGE_ID...\n",
        "       aifix_message_context --prepare-ir PROFILE SOURCE IR MESSAGE_ID... [--allow-model-supported]"
    );
    let first = args.next().ok_or(usage)?;
    let (mode, profile, source_path) = match first.as_str() {
        "--assess-ir" | "--prepare-ir" => {
            let profile = args.next().ok_or(usage)?;
            (first.as_str(), Some(profile), args.next().ok_or(usage)?)
        }
        "--ir" | "--inspect-ir" => (first.as_str(), None, args.next().ok_or(usage)?),
        "--help" | "-h" => {
            println!("{usage}");
            return Ok(());
        }
        _ => ("review", None, first.clone()),
    };
    let source = fs::read_to_string(source_path).map_err(|error| error.to_string())?;
    let data = fs::read_to_string(args.next().ok_or(usage)?).map_err(|error| error.to_string())?;
    let mut roots = args.collect::<Vec<_>>();
    let allow_model_supported = profile.is_some()
        && roots
            .last()
            .is_some_and(|arg| arg == "--allow-model-supported");
    if allow_model_supported {
        roots.pop();
    }
    let context = match (mode, profile) {
        ("--inspect-ir", _) => match roots.as_slice() {
            [] => inspect_message_ir(&data, &source, false)?,
            [flag] if flag == "--json" => inspect_message_ir(&data, &source, true)?,
            _ => return Err(usage.into()),
        },
        ("--ir", _) => prepare_message_ir(&data, &source, &roots)?,
        (_, Some(profile)) => projected_message_task_with_policy(
            &data,
            &source,
            &profile,
            &roots,
            mode == "--assess-ir",
            allow_model_supported,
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
