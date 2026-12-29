//! Modern P2 AI & Model Context Protocol (MCP) Registries (`vscode.lm`, `vscode.chat`, `vscode.mcp`, T063).
//!
//! Tracks registered language models, `languageModelTools`, `@participant` chat agents,
//! and stdio/HTTP MCP server definitions contributed by extensions or workspace config.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageModelInfo {
    pub id: String,
    pub vendor: String,
    pub family: String,
    pub name: String,
    pub max_input_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageModelToolDef {
    pub name: String,
    pub display_name: String,
    pub description: String,
    #[serde(default)]
    pub input_schema: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatParticipantRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub commands: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTurnRecord {
    pub participant_id: String,
    pub prompt: String,
    pub response: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerDefinition {
    pub id: String,
    pub label: String,
    /// `"stdio"` or `"http"`
    pub transport: String,
    pub command_or_url: String,
    #[serde(default)]
    pub args: Vec<String>,
}

/// Central store backing `vscode.lm`, `vscode.chat`, and `vscode.mcp` (`T063`).
#[derive(Debug, Default, Clone)]
pub struct AiMcpRegistry {
    models: HashMap<String, LanguageModelInfo>,
    tools: HashMap<String, LanguageModelToolDef>,
    chat_participants: HashMap<String, ChatParticipantRecord>,
    chat_history: Vec<ChatTurnRecord>,
    mcp_servers: HashMap<String, McpServerDefinition>,
}

impl AiMcpRegistry {
    pub fn register_model(&mut self, info: LanguageModelInfo) {
        self.models.insert(info.id.clone(), info);
    }

    pub fn select_models(
        &self,
        vendor: Option<&str>,
        family: Option<&str>,
    ) -> Vec<LanguageModelInfo> {
        let mut out: Vec<_> = self
            .models
            .values()
            .filter(|m| {
                vendor.map(|v| m.vendor == v).unwrap_or(true)
                    && family.map(|f| m.family == f).unwrap_or(true)
            })
            .cloned()
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    pub fn register_tool(&mut self, tool: LanguageModelToolDef) {
        self.tools.insert(tool.name.clone(), tool);
    }

    pub fn unregister_tool(&mut self, name: &str) {
        self.tools.remove(name);
    }

    pub fn list_tools(&self) -> Vec<LanguageModelToolDef> {
        let mut out: Vec<_> = self.tools.values().cloned().collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    pub fn register_chat_participant(&mut self, participant: ChatParticipantRecord) {
        self.chat_participants
            .insert(participant.id.clone(), participant);
    }

    pub fn unregister_chat_participant(&mut self, id: &str) {
        self.chat_participants.remove(id);
    }

    pub fn list_chat_participants(&self) -> Vec<ChatParticipantRecord> {
        let mut out: Vec<_> = self.chat_participants.values().cloned().collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    pub fn record_chat_turn(&mut self, turn: ChatTurnRecord) {
        self.chat_history.push(turn);
    }

    pub fn chat_history(&self) -> &[ChatTurnRecord] {
        &self.chat_history
    }

    pub fn register_mcp_server(&mut self, server: McpServerDefinition) {
        self.mcp_servers.insert(server.id.clone(), server);
    }

    pub fn unregister_mcp_server(&mut self, id: &str) {
        self.mcp_servers.remove(id);
    }

    pub fn list_mcp_servers(&self) -> Vec<McpServerDefinition> {
        let mut out: Vec<_> = self.mcp_servers.values().cloned().collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_models_tools_chat_participants_and_mcp_servers() {
        let mut reg = AiMcpRegistry::default();
        reg.register_model(LanguageModelInfo {
            id: "gemini-pro".into(),
            vendor: "google".into(),
            family: "gemini".into(),
            name: "Gemini Pro".into(),
            max_input_tokens: 1_000_000,
        });
        reg.register_tool(LanguageModelToolDef {
            name: "oxide_search".into(),
            display_name: "Oxide Search".into(),
            description: "Ripgrep workspace search".into(),
            input_schema: serde_json::json!({ "type": "object" }),
        });
        reg.register_chat_participant(ChatParticipantRecord {
            id: "oxide.architect".into(),
            name: "architect".into(),
            description: "Rust IDE architect".into(),
            commands: vec!["review".into()],
        });
        reg.register_mcp_server(McpServerDefinition {
            id: "mcp.filesystem".into(),
            label: "Workspace FS".into(),
            transport: "stdio".into(),
            command_or_url: "npx".into(),
            args: vec![
                "-y".into(),
                "@modelcontextprotocol/server-filesystem".into(),
            ],
        });

        assert_eq!(reg.select_models(Some("google"), None).len(), 1);
        assert_eq!(reg.list_tools().len(), 1);
        assert_eq!(reg.list_chat_participants().len(), 1);
        assert_eq!(reg.list_mcp_servers().len(), 1);
    }
}
