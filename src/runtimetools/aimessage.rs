// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use fsscanner::{fileentry::FileEntry, pathfilter::Pathfilter};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
//use std::fmt::{Display, Formatter};
use crate::agenttools::aitooltype::AIToolType;
use crate::agenttools::pathguard::can_read_resolved;
use crate::aimessageid::AIMessageId;
use crate::generated_tasks::Tasks;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AIMessageType {
    System,
    User,
    Build,
    Tool,
    Model,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AIMessage {
    pub message_id: AIMessageId,
    pub msgtype: AIMessageType,
    pub tooltype: AIToolType, // in case AIMessageType::Tool
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AIFileinfo {
    pub message_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AIMessageList {
    pub messages: Vec<AIMessage>,
    pub message_id: AIMessageId,
    pub depth: usize,
    pub task_id: Tasks,
    pub task_description: String,
    pub subtask: Vec<String>,
    pub context: String,
    pub files: Vec<FileEntry>,
    pub note: String,
    pub focus: String,
    pub faults: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AIMessageListData {
    pub messages: Vec<AIMessage>,
    pub message_id: AIMessageId,
    pub depth: usize,
    pub task_id: Tasks,
    pub task_description: String,
    pub subtask: Vec<String>,
    pub context: String,
    pub files: Vec<FileEntry>,
    pub focus: String,
    pub faults: Option<String>,
}

//
// ---------------------------------------------------------------------------
//

impl AIMessageType {
    #[inline(always)]
    pub fn to_str(&self) -> &str {
        match self {
            AIMessageType::System => "system",
            AIMessageType::User => "user",
            AIMessageType::Build => "build",
            AIMessageType::Tool => "tool",
            AIMessageType::Model => "assistant",
        }
    }
}

impl AIMessage {
    #[inline(always)]
    pub fn new(
        message_id: AIMessageId,
        msgtype: AIMessageType,
        tooltype: AIToolType,
        data: String,
    ) -> Self {
        Self {
            message_id,
            msgtype,
            tooltype,
            data,
        }
    }

    #[inline(always)]
    pub fn is_user(&self) -> bool {
        AIMessageType::User == self.msgtype
    }

    #[inline(always)]
    fn serializes_as_user(&self) -> bool {
        matches!(
            self.msgtype,
            AIMessageType::User | AIMessageType::Build | AIMessageType::Tool
        )
    }

    pub fn to_json(&self) -> Value {
        match self.msgtype {
            AIMessageType::Tool => json!({
                "role": "user", // "tool", -- changed to user, since we have own generic protocol
                "tool_call_id": self.message_id.to_string(),
                "content": &self.data
            }),

            AIMessageType::Model => json!({
                "role": "assistant",
                "assistant_call_id": self.message_id.to_string(),
                "content": &self.data
            }),

            AIMessageType::System => json!({
                "role": "system",
                "content": &self.data
            }),

            AIMessageType::User => json!({
                "role": "user",
                "content": &self.data
            }),

            AIMessageType::Build => json!({
                "role": "user",
                "content": &self.data
            }),
        }
    }

    pub fn to_short_string(&self) -> String {
        format!(
            "id: {}, role: {}, tooltype: {:?}, content: {}",
            self.message_id,
            self.msgtype.to_str(),
            self.tooltype,
            self.data // .chars().take(64).collect::<String>()
        )
    }
}

impl AIMessageList {
    pub fn new(data: AIMessageListData) -> Self {
        Self {
            messages: data.messages,
            message_id: data.message_id,
            depth: data.depth,
            task_id: data.task_id,
            task_description: data.task_description,
            subtask: data.subtask,
            context: data.context,
            files: data.files,
            note: "".into(),
            focus: data.focus,
            faults: data.faults,
        }
    }

    pub fn inc_messageid(&mut self) -> AIMessageId {
        self.message_id.val += 1;
        self.message_id
    }

    pub fn append(
        &mut self,
        message_id: AIMessageId,
        msgtype: AIMessageType,
        tooltype: AIToolType,
        data: &str,
    ) {
        if msgtype == AIMessageType::Tool
            && tooltype == AIToolType::LoadFileBySymbol
            && let Some((_, result)) = data.split_once(": ")
        {
            for previous in &mut self.messages {
                if previous.msgtype == AIMessageType::Tool
                    && previous.tooltype == tooltype
                    && previous
                        .data
                        .split_once(": ")
                        .is_some_and(|(_, earlier)| earlier == result)
                {
                    // Keep the latest copy live as older turns leave the queue.
                    previous.data = format!(
                        "{}: Repeated result. See tool response {message_id}.",
                        previous.message_id
                    );
                }
            }
        }
        self.messages.push(AIMessage::new(
            message_id,
            msgtype,
            tooltype,
            data.to_string(),
        ));
        if (AIToolType::LoadFile == tooltype) || (AIToolType::Ast == tooltype) {
            let filename = data;
            let mut req_found = false;
            for message in &mut self.messages {
                if (AIMessageType::Model == message.msgtype) && (tooltype == message.tooltype) {
                    let content = &message.data;
                    if content == filename {
                        req_found = true;
                    }
                } else {
                    if req_found {
                        message.data = ["REF: ", &message_id.to_string()].concat();
                        req_found = false;
                    }
                }
            }
        }
    }

    pub fn clear_history(&mut self) {
        self.messages.clear();
    }

    pub fn clear(&mut self) {
        self.faults = None;
        self.clear_history();
    }

    pub fn update(&mut self, filter: &Pathfilter) -> fsscanner::Result<()> {
        self.files
            .retain(|file| can_read_resolved(filter, &file.path));
        for file in &mut self.files {
            file.load()?;
        }
        Ok(())
    }

    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::{Value, json};

        let mut arr = Vec::<Value>::new();
        let mut content = String::with_capacity(10 * 1024);

        content.push_str(&self.task_description);
        content.push('\n');

        for entry in &self.subtask {
            content.push_str(entry);
            content.push('\n');
        }

        if !self.context.is_empty() {
            let context = format!("=== CONTEXT ===\n{}", self.context);
            content.push_str(&context);
            content.push('\n');
        }

        if !self.files.is_empty() {
            let fdata = format!(
                "=== FILES ===\n{}",
                self.files
                    .iter()
                    .map(|f| f.path.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            println!("{}", fdata);

            let fdata = format!(
                "=== FILES ===\n{}",
                self.files
                    .iter()
                    .map(|f| f.to_string())
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            content.push_str(&fdata);
            content.push('\n');
        }

        if let Some(ref faults) = self.faults {
            content.push_str(faults);
            content.push('\n');
        }

        if !self.note.is_empty() {
            let fdata = format!("=== NOTE ===\n{}", self.note);
            println!("{}", fdata);
            content.push_str(&fdata);
            content.push('\n');
        }

        if !self.focus.is_empty() {
            let fdata = format!("=== FOCUS ===\n{}", self.focus);
            content.push_str(&fdata);
            content.push('\n');
        }

        let prepend_user = self
            .messages
            .first()
            .is_some_and(|m| m.serializes_as_user());
        if prepend_user {
            let mut first = self.messages[0].clone();
            content.push_str(&first.data);
            first.data = content;
            arr.push(first.to_json());
            for entry in self.messages.iter().skip(1) {
                arr.push(entry.to_json());
            }
        } else {
            arr.push(json!({
                "role": "user",
                "content": content
            }));
            for entry in &self.messages {
                arr.push(entry.to_json());
            }
        }

        Value::Array(arr)
    }

    // create string without task description and ast
    pub fn to_short_string(&self) -> String {
        let mut content = String::with_capacity(10 * 1024);

        for entry in &self.subtask {
            content.push_str(entry);
            content.push('\n');
        }

        if !self.files.is_empty() {
            let fdata = format!(
                "=== FILES ===\n{}",
                self.files
                    .iter()
                    .map(|f| f.path.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            println!("{}", fdata);

            let fdata = format!(
                "=== FILES ===\n{}",
                self.files
                    .iter()
                    .map(|f| f.to_string())
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            content.push_str(&fdata);
            content.push('\n');
        }

        if let Some(ref faults) = self.faults {
            content.push_str(faults);
            content.push('\n');
        }

        if !self.note.is_empty() {
            let fdata = format!("=== NOTE ===\n{}", self.note);
            println!("{}", fdata);
            content.push_str(&fdata);
            content.push('\n');
        }

        if !self.focus.is_empty() {
            let fdata = format!("=== FOCUS ===\n{}", self.focus);
            content.push_str(&fdata);
            content.push('\n');
        }

        let prepend_user = self
            .messages
            .first()
            .is_some_and(|m| m.serializes_as_user());
        if prepend_user {
            let mut first = self.messages[0].clone();
            content.push_str(&first.data);
            first.data = content;
            content = "==1= ".to_string();
            content.push_str(&first.to_short_string());
            content.push('\n');
            for entry in self.messages.iter().skip(1) {
                content.push_str("==1= ");
                content.push_str(&entry.to_short_string());
                content.push('\n');
            }
        } else {
            for entry in &self.messages {
                content.push_str("==2= ");
                content.push_str(&entry.to_short_string());
                content.push('\n');
            }
        }

        content
    }

    pub fn cut_to_depth(&mut self) {
        if self.messages.len() > self.depth {
            let start = self.messages.len() - self.depth;
            self.messages = self.messages[start..].to_vec();
        }
    }

    pub fn remove_type(&mut self, t: AIMessageType) {
        self.messages.retain(|m| m.msgtype != t);
    }
}
