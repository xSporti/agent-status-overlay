//! `PermissionRequest` hook input and output.

use crate::language::tr;
use crate::transcript::tool_summary;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// A request that waits for the user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    pub id: u64,
    pub session_id: String,
    pub cwd: String,
    pub agent_type: Option<String>,
    pub tool_name: String,
    pub tool_input: Value,
    pub suggestions: Vec<Value>,
    pub received_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Permission,
    Question(Vec<Question>),
    Plan(String),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub question: String,
    #[serde(default)]
    pub header: String,
    #[serde(default)]
    pub options: Vec<Choice>,
    #[serde(default)]
    pub multi_select: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Choice {
    pub label: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allow,
    /// Allow and apply `suggestions[index]`.
    AllowAlways(usize),
    Deny(String),
    /// Question text and answer, one per question.
    Answer(Vec<(String, String)>),
}

impl Pending {
    pub fn from_hook(id: u64, input: &Value, received_ms: u64) -> Option<Self> {
        if input["hook_event_name"] != "PermissionRequest" {
            return None;
        }
        let text = |key: &str| input[key].as_str().map(str::to_owned);
        Some(Self {
            id,
            session_id: text("session_id")?,
            cwd: text("cwd").unwrap_or_default(),
            agent_type: text("agent_type"),
            tool_name: text("tool_name")?,
            tool_input: input["tool_input"].clone(),
            suggestions: input["permission_suggestions"].as_array().cloned().unwrap_or_default(),
            received_ms,
        })
    }

    pub fn kind(&self) -> Kind {
        match self.tool_name.as_str() {
            "AskUserQuestion" => match Vec::<Question>::deserialize(&self.tool_input["questions"]) {
                Ok(questions) if !questions.is_empty() => Kind::Question(questions),
                _ => Kind::Permission,
            },
            "ExitPlanMode" => Kind::Plan(self.tool_input["plan"].as_str().unwrap_or_default().to_owned()),
            _ => Kind::Permission,
        }
    }

    pub fn summary(&self) -> String {
        tool_summary(&self.tool_name, &self.tool_input)
    }

    /// Claude's own description of a command, apart from the rest of the input. A lone
    /// command needs no field name. Together both parts are complete, like `detail`.
    pub fn explained(&self) -> (Option<String>, String) {
        let mut rest = self.clone();
        let Some(fields) = rest.tool_input.as_object_mut() else { return (None, self.detail()) };
        if !fields.get("command").is_some_and(Value::is_string) {
            return (None, self.detail());
        }
        let description = match fields.get("description") {
            Some(Value::String(text)) if !text.trim().is_empty() => Some(text.clone()),
            _ => None,
        };
        if description.is_some() {
            fields.shift_remove("description");
        }
        let detail = match fields.get("command") {
            Some(Value::String(command)) if fields.len() == 1 => command.clone(),
            _ => rest.detail(),
        };
        (description, detail)
    }

    /// Everything the user approves, unshortened.
    pub fn detail(&self) -> String {
        match &self.tool_input {
            Value::Object(fields) => fields
                .iter()
                .map(|(key, value)| match value {
                    Value::String(text) => format!("{key}: {text}"),
                    other => format!("{key}: {other}"),
                })
                .collect::<Vec<_>>()
                .join("\n"),
            other => other.to_string(),
        }
    }

    /// The hook's stdout, or None if the decision does not fit this request.
    pub fn hook_output(&self, decision: &Decision) -> Option<Value> {
        let mut decision = match decision {
            Decision::Allow if matches!(self.kind(), Kind::Question(_)) => return None,
            Decision::Allow => json!({"behavior": "allow"}),
            Decision::AllowAlways(index) => {
                json!({"behavior": "allow", "updatedPermissions": [self.suggestions.get(*index)?]})
            }
            Decision::Deny(message) => {
                let message = if message.trim().is_empty() { tr("Vom Nutzer abgelehnt.", "Denied by the user.") } else { message.trim() };
                json!({"behavior": "deny", "message": message})
            }
            Decision::Answer(answers) => {
                let Kind::Question(questions) = self.kind() else { return None };
                let complete = questions
                    .iter()
                    .all(|q| answers.iter().any(|(text, answer)| *text == q.question && !answer.trim().is_empty()));
                if !complete {
                    return None;
                }
                let answers: Map<String, Value> =
                    answers.iter().map(|(text, answer)| (text.clone(), json!(answer))).collect();
                let mut input = self.tool_input.clone();
                input["answers"] = Value::Object(answers);
                json!({"behavior": "allow", "updatedInput": input})
            }
        };
        // Claude ignores a plain "allow" for plans, it wants the input echoed.
        if matches!(self.kind(), Kind::Plan(_)) && decision["behavior"] == "allow" {
            decision["updatedInput"] = self.tool_input.clone();
        }
        Some(json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}}))
    }
}

/// Says exactly what an "always allow" entry changes and where it is stored.
pub fn suggestion_label(suggestion: &Value) -> String {
    let scope = match suggestion["destination"].as_str() {
        Some("session") => tr("nur diese Sitzung", "this session only"),
        Some("localSettings") => tr("Projekt, lokal", "project, local"),
        Some("projectSettings") => tr("Projekt, geteilt", "project, shared"),
        Some("userSettings") => tr("alle Projekte", "all projects"),
        _ => tr("Ziel unbekannt", "unknown target"),
    };
    let what = match suggestion["type"].as_str() {
        Some("addRules") => {
            let rules = suggestion["rules"].as_array().map(Vec::as_slice).unwrap_or_default();
            let rules: Vec<String> = rules
                .iter()
                .map(|rule| {
                    let tool = rule["toolName"].as_str().unwrap_or("?");
                    match rule["ruleContent"].as_str() {
                        Some(content) => format!("{tool}({content})"),
                        None => format!("{tool} ({})", tr("alles", "everything")),
                    }
                })
                .collect();
            format!("{}: {}", suggestion["behavior"].as_str().unwrap_or("?"), rules.join(", "))
        }
        Some("addDirectories") => {
            let dirs = suggestion["directories"].as_array().map(Vec::as_slice).unwrap_or_default();
            format!("{}: {}", tr("Ordner", "Folders"), dirs.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))
        }
        Some("setMode") => format!("{}: {}", tr("Modus", "Mode"), suggestion["mode"].as_str().unwrap_or("?")),
        _ => suggestion.to_string(),
    };
    format!("{what} [{scope}]")
}
