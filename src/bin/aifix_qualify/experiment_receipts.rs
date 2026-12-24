// SPDX-License-Identifier: Apache-2.0

use super::fixtures::{Result, read, sha, write};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};

#[derive(Clone, Copy)]
pub(super) enum ReceiptSource<'a> {
    Archive(&'a Path),
    Loopback(u16),
}

pub(super) fn post(endpoint: &str, data: &[u8], timeout: u16) -> Result<(u16, Vec<u8>)> {
    let mut child = Command::new("curl")
        .args(["--silent", "--show-error", "--noproxy", "*", "--max-time"])
        .arg(timeout.to_string())
        .args([
            "--proto",
            "=http,https",
            "--header",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "--write-out",
            "\n%{http_code}",
            "--url",
            endpoint,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("Could not write provider request")?
        .write_all(data)?;
    let mut output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(format!("Provider transport failed with {}", output.status).into());
    }
    let body_size = output
        .stdout
        .len()
        .checked_sub(4)
        .ok_or("Missing HTTP status")?;
    let status = output
        .stdout
        .get(body_size..)
        .and_then(|bytes| bytes.strip_prefix(b"\n"))
        .ok_or("Missing HTTP status")?;
    let status = std::str::from_utf8(status)?.parse()?;
    output.stdout.truncate(body_size);
    Ok((status, output.stdout))
}

pub(super) struct Receipts<'a> {
    pub output: &'a Path,
    pub source: ReceiptSource<'a>,
}

impl Receipts<'_> {
    pub(super) fn request(
        &self,
        label: &str,
        endpoint: &str,
        body: &Value,
    ) -> Result<(Value, Value)> {
        let request = json!({"endpoint":endpoint, "body":body});
        write(&self.output.join(format!("{label}.request.json")), &request)?;
        let response = self.output.join(format!("{label}.response.json"));
        let metadata = match self.source {
            ReceiptSource::Archive(archive) => {
                let expected = read(&archive.join(format!("{label}.request.json")))?;
                if expected != request {
                    return Err(format!("{label}: archived request differs").into());
                }
                let archived_response = archive.join(format!("{label}.response.json"));
                let metadata = read(&archive.join(format!("{label}.receipt.json")))?;
                if metadata["response_sha256"] != sha(&archived_response)? {
                    return Err(format!("{label}: archived response digest differs").into());
                }
                fs::copy(archived_response, &response)?;
                metadata
            }
            ReceiptSource::Loopback(port) => {
                let start = Instant::now();
                let (status, data) = post(
                    &format!("http://127.0.0.1:{port}{endpoint}"),
                    &serde_json::to_vec(body)?,
                    600,
                )?;
                fs::write(&response, data)?;
                json!({"http_status":status, "elapsed_seconds":start.elapsed().as_secs_f64(), "response_sha256":sha(&response)?})
            }
        };
        write(
            &self.output.join(format!("{label}.receipt.json")),
            &metadata,
        )?;
        if metadata["http_status"] != 200 {
            return Err(format!("{label}: HTTP {}", metadata["http_status"]).into());
        }
        Ok((read(&response)?, metadata))
    }
}
