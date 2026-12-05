// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use std::{env, fs, process::ExitCode};

use aiagents::workflows::message_semantics::MessageReview;

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let usage = "Usage: aifix_message_context SOURCE REVIEW REQUIRED_ID...";
    let source =
        fs::read_to_string(args.next().ok_or(usage)?).map_err(|error| error.to_string())?;
    let review =
        fs::read_to_string(args.next().ok_or(usage)?).map_err(|error| error.to_string())?;
    let review = MessageReview::from_source(&review, &source)?;
    println!("{}", review.prepare(&args.collect::<Vec<_>>())?);
    Ok(())
}

fn main() -> ExitCode {
    if let Err(error) = run() {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
