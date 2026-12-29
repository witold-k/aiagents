// SPDX-License-Identifier: Apache-2.0

mod retrieval;
use super::fixtures::{Result, sha, write};
use serde_json::json;
use std::{fs, path::Path};

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [source, owner, start, end, out] = args else {
        return Err("Usage: branch-witnesses SOURCE OWNER ROW_START ROW_END OUTPUT".into());
    };
    let path = Path::new(source);
    let source = fs::read_to_string(path)?;
    let row = [start.parse()?, end.parse()?];
    if source.get(row[0]..row[1]).is_none() {
        return Err("Invalid original declaration range".into());
    }
    let passages = retrieval::retrieve(&source, owner, row);
    write(
        Path::new(out),
        &json!({"source_sha256":sha(path)?,"owner":owner,"declaration":row,"passages":passages}),
    )
}
#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/branch_trial_test.rs"]
mod tests;
