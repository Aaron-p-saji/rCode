//! Complete typed parsers for VS Code `extension/package.json` and `extension.vsixmanifest`.

use crate::ConverterError;
use oxide_platform::UntrustedWorkspaceSupport;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

/// Parsed metadata from OPC `extension.vsixmanifest` XML.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VsixManifestMetadata {
    pub publisher: Option<String>,
    pub id: Option<String>,
    pub version: Option<String>,
    pub target_platform: Option<String>,
    pub display_name: Option<String>,
}

impl VsixManifestMetadata {
    pub fn parse_xml(xml: &str) -> Result<Self, ConverterError> {
        let doc = roxmltree::Document::parse(xml)
            .map_err(|e| ConverterError::InvalidXml(e.to_string()))?;
        let mut meta = Self::default();

        for node in doc.descendants() {
            if node.tag_name().name() == "Identity" {
                meta.publisher = node.attribute("Publisher").map(str::to_string);
                meta.id = node.attribute("Id").map(str::to_string);
                meta.version = node.attribute("Version").map(str::to_string);
                meta.target_platform = node.attribute("TargetPlatform").map(str::to_string);
            } else if node.tag_name().name() == "DisplayName" {
                meta.display_name = node.text().map(|t| t.trim().to_string());
            }
        }
        Ok(meta)
    }
}

/// Complete typed representation of VS Code `extension/package.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VsCodePackageJson {
    pub name: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub main: Option<String>,
    #[serde(default)]
    pub browser: Option<String>,
    #[serde(rename = "type", default)]
    pub module_type: Option<String>,
    #[serde(default)]
    pub engines: HashMap<String, String>,
    #[serde(default)]
    pub activation_events: Vec<String>,
    #[serde(default)]
    pub extension_dependencies: Vec<String>,
    #[serde(default)]
    pub extension_pack: Vec<String>,
    #[serde(default)]
    pub enabled_api_proposals: Vec<String>,
    #[serde(default)]
    pub capabilities: Option<PackageCapabilities>,
    #[serde(default)]
    pub contributes: VsCodeContributes,
}

impl VsCodePackageJson {
    pub fn canonical_id(&self) -> String {
        if self.publisher.is_empty() {
            self.name.clone()
        } else {
            format!("{}.{}", self.publisher, self.name)
        }
    }

    pub fn untrusted_workspace_support(&self) -> UntrustedWorkspaceSupport {
        let Some(caps) = &self.capabilities else {
            return UntrustedWorkspaceSupport::Unsupported;
        };
        let Some(untrusted) = &caps.untrusted_workspaces else {
            return UntrustedWorkspaceSupport::Unsupported;
        };
        match &untrusted.supported {
            Value::Bool(true) => UntrustedWorkspaceSupport::Supported,
            Value::String(s) if s == "limited" => UntrustedWorkspaceSupport::Limited,
            _ => UntrustedWorkspaceSupport::Unsupported,
        }
    }

    /// Combines explicit `activationEvents` with VS Code 1.74+ implicit activation triggers
    /// synthesized directly from `contributes` (Rule 03).
    pub fn synthesize_activation_events(&self) -> Vec<String> {
        let mut events = BTreeSet::new();
        for ev in &self.activation_events {
            events.insert(ev.clone());
        }
        for cmd in &self.contributes.commands {
            events.insert(format!("onCommand:{}", cmd.command));
        }
        for lang in &self.contributes.languages {
            events.insert(format!("onLanguage:{}", lang.id));
        }
        for views in self.contributes.views.values() {
            for view in views {
                events.insert(format!("onView:{}", view.id));
            }
        }
        for ce in &self.contributes.custom_editors {
            events.insert(format!("onCustomEditor:{}", ce.view_type));
        }
        for nb in &self.contributes.notebooks {
            events.insert(format!("onNotebook:{}", nb.notebook_type));
        }
        for auth in &self.contributes.authentication {
            events.insert(format!("onAuthenticationRequest:{}", auth.id));
        }
        events.into_iter().collect()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageCapabilities {
    #[serde(default)]
    pub untrusted_workspaces: Option<UntrustedWorkspaceCapability>,
    #[serde(default)]
    pub virtual_workspaces: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UntrustedWorkspaceCapability {
    #[serde(default)]
    pub supported: Value,
    #[serde(default)]
    pub description: Option<String>,
}

/// Captures all standard & modern VS Code contribution points while retaining unknown/proposed keys.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VsCodeContributes {
    #[serde(default)]
    pub commands: Vec<ContributedCommand>,
    #[serde(default)]
    pub menus: HashMap<String, Value>,
    #[serde(default)]
    pub submenus: Vec<Value>,
    #[serde(default)]
    pub keybindings: Vec<ContributedKeybinding>,
    #[serde(default)]
    pub views_containers: HashMap<String, Value>,
    #[serde(default)]
    pub views: HashMap<String, Vec<ContributedView>>,
    #[serde(default)]
    pub themes: Vec<ContributedTheme>,
    #[serde(default)]
    pub icon_themes: Vec<ContributedIconTheme>,
    #[serde(default)]
    pub product_icon_themes: Vec<ContributedIconTheme>,
    #[serde(default)]
    pub languages: Vec<ContributedLanguage>,
    #[serde(default)]
    pub grammars: Vec<ContributedGrammar>,
    #[serde(default)]
    pub snippets: Vec<ContributedSnippet>,
    #[serde(default)]
    pub configuration: Option<Value>,
    #[serde(default)]
    pub configuration_defaults: HashMap<String, Value>,
    #[serde(default)]
    pub debuggers: Vec<Value>,
    #[serde(default)]
    pub task_definitions: Vec<Value>,
    #[serde(default)]
    pub custom_editors: Vec<ContributedCustomEditor>,
    #[serde(default)]
    pub notebooks: Vec<ContributedNotebook>,
    #[serde(default)]
    pub notebook_renderer: Vec<Value>,
    #[serde(default)]
    pub authentication: Vec<ContributedAuthentication>,
    #[serde(default)]
    pub chat_agents: Vec<Value>,
    #[serde(default)]
    pub language_model_tools: Vec<Value>,
    #[serde(default)]
    pub mcp_server_definition_providers: Vec<Value>,
    #[serde(default)]
    pub localizations: Vec<Value>,
    /// Preserves all remaining standard or proposed contribution points losslessly.
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributedCommand {
    pub command: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributedKeybinding {
    pub command: String,
    pub key: String,
    #[serde(default)]
    pub mac: Option<String>,
    #[serde(default)]
    pub win: Option<String>,
    #[serde(default)]
    pub linux: Option<String>,
    #[serde(default)]
    pub when: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributedView {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type", default)]
    pub view_type: Option<String>,
    #[serde(default)]
    pub when: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributedTheme {
    #[serde(default)]
    pub id: Option<String>,
    pub label: String,
    pub ui_theme: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributedIconTheme {
    pub id: String,
    pub label: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributedLanguage {
    pub id: String,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub configuration: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributedGrammar {
    #[serde(default)]
    pub language: Option<String>,
    pub scope_name: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributedSnippet {
    pub language: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributedCustomEditor {
    pub view_type: String,
    #[serde(default)]
    pub display_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributedNotebook {
    #[serde(rename = "type")]
    pub notebook_type: String,
    #[serde(default)]
    pub display_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributedAuthentication {
    pub id: String,
    #[serde(default)]
    pub label: String,
}
