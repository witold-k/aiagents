// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Exact request receipts for repeated diagnostic assessments on online continuation.
//! Each independent sample has its own slot. Replay still traverses the original
//! parser, citation checks, agreement policy and rejection reporting.

use super::*;
use std::io::Write;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    profile: String,
    instruction: String,
    context: String,
    max_tokens: u32,
    temperature: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    request: Request,
    response: String,
}

pub(super) struct Reviews {
    directory: PathBuf,
    profile: String,
    hits: usize,
}

impl Reviews {
    pub(super) fn new(
        checkpoint: &Path,
        source: &str,
        provider: &str,
        model: &str,
        revision: &str,
    ) -> Self {
        Self {
            directory: checkpoint.with_extension("diagnostic-receipts"),
            profile: extraction_fingerprint(
                source,
                &[provider, model, revision, "diagnostic requests 1"],
            ),
            hits: 0,
        }
    }

    pub(super) fn hits(&self) -> usize {
        self.hits
    }

    pub(super) fn run<E>(
        &mut self,
        slot: &str,
        instruction: &str,
        context: &str,
        max_tokens: u32,
        temperature: f32,
        request: impl FnOnce() -> Result<String, E>,
    ) -> Result<String, E> {
        let path = self.directory.join(format!("{slot}.json"));
        let key = Request {
            profile: self.profile.clone(),
            instruction: instruction.into(),
            context: context.into(),
            max_tokens,
            temperature: temperature.to_bits(),
        };
        if let Ok(bytes) = fs::read(&path)
            && let Ok(receipt) = serde_json::from_slice::<Receipt>(&bytes)
            && receipt.request == key
        {
            self.hits += 1;
            return Ok(receipt.response);
        }
        let response = request()?;
        let receipt = Receipt {
            request: key,
            response,
        };
        if let Err(error) = self.save(&path, &receipt) {
            eprintln!("## [CHUNKED] DIAGNOSTIC RECEIPT: {error}");
        }
        Ok(receipt.response)
    }

    fn save(&self, path: &Path, receipt: &Receipt) -> std::io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        let result = serde_json::to_writer(&mut file, receipt)
            .map_err(std::io::Error::other)
            .and_then(|()| file.flush())
            .and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

#[cfg(test)]
#[path = "../../../tests/workflows/chunked_transform_review_receipts_test.rs"]
mod tests;
