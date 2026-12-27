// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use crate::agenttools::aitooltype::{ResultToJson, ResultToString, Validatable};
use crate::agenttools::pathguard::can_read_resolved;
use crate::aimessageid::AIMessageId;
use fsscanner::{pathfilter::Pathfilter, pathutils::normalize_path};
use serde_json::{Value, json};
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct ListDir<'a> {
    filter: &'a Pathfilter,
    path: PathBuf,
    prefix: String,
}

pub(crate) fn scoped_listing(
    path: &Path,
    filter: &Pathfilter,
    prefix: &str,
) -> std::io::Result<String> {
    const MAX_ENTRIES: usize = 100;
    const MAX_BYTES: usize = 12_000;
    let mut list = Vec::new();
    let mut bytes = 0;
    let mut truncated = false;
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().starts_with(prefix)
            || !can_read_resolved(filter, &entry.path())
        {
            continue;
        }
        let name = entry.path().display().to_string();
        if list.len() == MAX_ENTRIES || bytes + name.len() + 1 > MAX_BYTES {
            truncated = true;
            break;
        }
        bytes += name.len() + 1;
        list.push(name);
    }
    list.sort();
    if truncated {
        list.push(
            "Directory listing truncated. Use a narrower directory or filename prefix.".into(),
        );
    }
    Ok(list.join("\n"))
}

#[derive(Copy, Clone, Debug)]
pub enum ListDirErrorType {
    DecodeError,
    Forbidden,
    NotFound,
    ReadFailed,
}

#[derive(Clone, Debug)]
pub struct ListDirError {
    err_type: ListDirErrorType,
    err_info: String,
}

#[derive(Clone, Debug)]
pub struct ListDirResult {
    pub data: String,
}

// ---------------------------------------------------------------------------
// ListDir implementation
// ---------------------------------------------------------------------------

impl<'a> ListDir<'a> {
    pub fn from_json(
        projroot: &'a Path,
        filter: &'a Pathfilter,
        payload: &Value,
    ) -> Result<ListDir<'a>, ListDirError> {
        match payload
            .get("path")
            .and_then(|v| v.as_str())
            .map(PathBuf::from)
        {
            Some(path) => {
                let direct_path = normalize_path(&projroot.join(&path));
                if direct_path.exists() {
                    Ok(ListDir {
                        filter,
                        path: direct_path,
                        prefix: payload["prefix"].as_str().unwrap_or("").into(),
                    })
                } else {
                    Err(ListDirError::new(ListDirErrorType::NotFound, &path))
                }
            }
            None => Err(ListDirError {
                err_type: ListDirErrorType::DecodeError,
                err_info: "path".to_string(),
            }),
        }
    }

    pub fn execute(&self) -> Result<ListDirResult, ListDirError> {
        let path = &self.path;

        if !can_read_resolved(self.filter, path) {
            return Err(ListDirError::new(ListDirErrorType::Forbidden, path));
        }

        if !path.exists() {
            return Err(ListDirError::new(ListDirErrorType::NotFound, path));
        }

        let data = scoped_listing(path, self.filter, &self.prefix)
            .map_err(|_| ListDirError::new(ListDirErrorType::ReadFailed, path))?;
        Ok(ListDirResult { data })
    }
}

// ---------------------------------------------------------------------------
// ListDirResult JSON
// ---------------------------------------------------------------------------

impl ListDirResult {
    pub fn to_json(&self, message_id: AIMessageId) -> Value {
        json!({
            "role": "tool",
            "tool_call_id": message_id,
            "content": self.data,
        })
    }

    pub fn to_msg_string(&self, message_id: AIMessageId) -> String {
        format!("{}: {}", message_id, self.data)
    }
}

// ---------------------------------------------------------------------------
// ListDirError implementation
// ---------------------------------------------------------------------------

impl fmt::Display for ListDirError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.err_type, self.err_info)
    }
}

impl std::error::Error for ListDirError {}

impl ListDirError {
    pub fn new(err_type: ListDirErrorType, path: &Path) -> Self {
        Self {
            err_type,
            err_info: path.to_string_lossy().to_string(),
        }
    }

    pub fn to_json(&self, message_id: AIMessageId) -> Value {
        let msg = match self.err_type {
            ListDirErrorType::DecodeError => {
                format!("[list_dir] ERROR: decode error: {}", self.err_info)
            }

            ListDirErrorType::Forbidden => {
                format!("[list_dir] ERROR: not allowed to read: {}", self.err_info)
            }

            ListDirErrorType::NotFound => {
                format!("[list_dir] ERROR: file not found: {}", self.err_info)
            }

            ListDirErrorType::ReadFailed => {
                format!("[list_dir] ERROR: read failed: {}", self.err_info)
            }
        };

        json!({
            "role": "tool",
            "tool_call_id": message_id,
            "content": msg,
        })
    }
}

// ---------------------------------------------------------------------------
// ResultToJson implementation
// ---------------------------------------------------------------------------

impl ResultToJson for Result<ListDirResult, ListDirError> {
    fn to_json(&self, msg_id: AIMessageId) -> Value {
        match self {
            Ok(ok) => ok.to_json(msg_id),
            Err(err) => err.to_json(msg_id),
        }
    }
}

impl ResultToString for Result<ListDirResult, ListDirError> {
    fn to_msg_string(&self, msg_id: AIMessageId) -> String {
        match self {
            Ok(ok) => ok.to_msg_string(msg_id),
            Err(err) => err.to_string(),
        }
    }
}

impl Validatable for Result<ListDirResult, ListDirError> {
    #[inline(always)]
    fn is_valid(&self) -> bool {
        self.is_ok()
    }
}
