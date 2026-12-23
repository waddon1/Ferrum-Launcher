//! Versioned, game-neutral messages exchanged between Ferrum Core and module processes.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The protocol version implemented by this host.
pub const HOST_PROTOCOL: ProtocolVersion = ProtocolVersion { major: 1, minor: 0 };

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProtocolVersion {
    pub major: u16,
    pub minor: u16,
}

impl ProtocolVersion {
    /// Minor versions are backward-compatible within the same major version.
    pub fn is_compatible_with(self, supported: ProtocolRange) -> bool {
        supported.supports(self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProtocolRange {
    pub major: u16,
    pub min_minor: u16,
    pub max_minor: u16,
}

impl ProtocolRange {
    pub fn supports(self, version: ProtocolVersion) -> bool {
        self.major == version.major && (self.min_minor..=self.max_minor).contains(&version.minor)
    }

    pub fn validate(self) -> Result<(), &'static str> {
        if self.min_minor > self.max_minor {
            return Err("minimum protocol minor version exceeds maximum");
        }
        Ok(())
    }
}

/// First message sent by a module after the host starts its process.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InitializeRequest {
    pub module_id: String,
    pub module_version: String,
    pub supported_protocols: Vec<ProtocolRange>,
    pub host_version: String,
}

/// Module's response to initialization and protocol negotiation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InitializeResponse {
    pub module_id: String,
    pub module_version: String,
    pub protocol: ProtocolVersion,
    #[serde(default)]
    pub capabilities: Vec<String>,
}


/// Versioned declarative UI contribution returned by a module. The host owns
/// rendering; modules provide data and actions, never executable UI code.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiContribution {
    pub schema_version: u16,
    pub module_id: String,
    pub screens: Vec<UiScreen>,
}

/// A top-level page contributed to the host application's navigation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiScreen {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub nodes: Vec<UiNode>,
}

/// A deliberately small, renderer-neutral set of controls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiNode {
    Text { id: String, text: String },
    Link { id: String, label: String, url: String },
    ModpackCard { id: String, title: String, description: String, icon_data: Option<String>, #[serde(default)] downloads: Option<u64>, #[serde(default)] followers: Option<u64>, #[serde(default)] versions: Vec<String>, #[serde(default)] version_labels: Vec<String>, #[serde(default)] badges: Vec<String>, #[serde(default)] default_version: Option<String>, #[serde(default)] action_label: Option<String>, action: UiAction },
    Action { id: String, label: String, action: UiAction },
    TextInput { id: String, label: String, placeholder: Option<String>, #[serde(default)] secret: bool, #[serde(default)] value_from: Option<String>, #[serde(default)] value_path: Option<String> },
    FolderPicker { id: String, label: String, placeholder: Option<String> },
    FilePicker { id: String, label: String, placeholder: Option<String> },
    Select { id: String, label: String, options: Vec<String>, default: Option<String>, #[serde(default)] options_from: Option<String>, #[serde(default)] options_field: Option<String>, #[serde(default)] value_from: Option<String>, #[serde(default)] value_path: Option<String> },
    DataList { id: String, key: String, collection: String, primary_field: String, secondary_fields: Vec<String>, #[serde(default)] row_action: Option<UiAction>, #[serde(default)] row_action_label: Option<String>, #[serde(default)] row_actions: Vec<UiRowAction>, #[serde(default)] subtitle_field: Option<String>, #[serde(default)] badge_fields: Vec<String>, #[serde(default)] versions_field: Option<String>, #[serde(default)] default_version_field: Option<String>, #[serde(default)] refresh_action: Option<UiAction>, #[serde(default)] image_field: Option<String> },
    Group { id: String, label: Option<String>, children: Vec<UiNode> },
    Dialog { id: String, label: String, children: Vec<UiNode> },
    Status { id: String, key: String },
    AvatarPreview { id: String, key: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiRowAction { pub label: String, pub action: UiAction }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiAction {
    /// Stable RPC method. The host MUST run its normal permission checks.
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

impl UiContribution {
    /// Validate untrusted module-provided UI before displaying or invoking it.
    pub fn validate(&self, expected_module_id: &str) -> Result<(), &'static str> {
        if self.schema_version != 1 { return Err("unsupported UI schema version"); }
        if self.module_id != expected_module_id || self.module_id.is_empty() {
            return Err("UI contribution module identity mismatch");
        }
        if self.screens.len() > 32 { return Err("too many UI screens"); }
        let mut ids = std::collections::HashSet::new();
        for screen in &self.screens {
            if !valid_ui_id(&screen.id) || !ids.insert(screen.id.clone()) {
                return Err("invalid or duplicate UI element identifier");
            }
            if screen.title.trim().is_empty() || screen.title.len() > 120 {
                return Err("invalid UI screen title");
            }
            validate_ui_nodes(&screen.nodes, &mut ids, 0)?;
        }
        const MAX_UI_CONTRIBUTION_BYTES: usize = 4 * 1024 * 1024;
        if serde_json::to_vec(self).map_or(true, |encoded| encoded.len() > MAX_UI_CONTRIBUTION_BYTES) {
            return Err("UI contribution exceeds the 4 MiB size limit");
        }
        Ok(())
    }
}

fn valid_ui_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
}

fn validate_ui_nodes(
    nodes: &[UiNode],
    ids: &mut std::collections::HashSet<String>,
    depth: usize,
) -> Result<(), &'static str> {
    if depth > 8 { return Err("UI nesting limit exceeded"); }
    if nodes.len() > 256 { return Err("too many UI elements"); }
    for node in nodes {
        let (id, children) = match node {
            UiNode::Text { id, text } => {
                if text.len() > 16_384 { return Err("UI text is too long"); }
                (id, None)
            }
            UiNode::Link { id, label, url } => {
                if label.trim().is_empty() || label.len() > 120 || url.len() > 2048
                    || !(url.starts_with("https://") || url.starts_with("http://"))
                    || url.chars().any(char::is_control) {
                    return Err("invalid UI link");
                }
                (id, None)
            }
            UiNode::Action { id, label, action } => {
                if label.trim().is_empty() || label.len() > 120
                    || action.method.trim().is_empty() || action.method.len() > 160 {
                    return Err("invalid UI action");
                }
                (id, None)
            }
            UiNode::ModpackCard { id, title, description, icon_data, action, .. } => {
                if title.trim().is_empty() || title.len() > 160 || description.len() > 2048
                    || icon_data.as_ref().is_some_and(|data| data.len() > 1_400_000)
                    || action.method.trim().is_empty() || action.method.len() > 160 {
                    return Err("invalid modpack card");
                }
                (id, None)
            }
            UiNode::TextInput { id, label, placeholder, value_from, value_path, .. } => {
                if value_from.as_ref().is_some_and(|key| key.trim().is_empty() || key.len() > 120)
                    || value_path.as_ref().is_some_and(|path| !path.starts_with("/") || path.len() > 256) {
                    return Err("invalid text input value binding");
                }
                if label.trim().is_empty() || label.len() > 120 || placeholder.as_ref().is_some_and(|value| value.len() > 200) {
                    return Err("invalid text input");
                }
                (id, None)
            }
            UiNode::FolderPicker { id, label, placeholder }
            | UiNode::FilePicker { id, label, placeholder } => {
                if label.trim().is_empty() || label.len() > 120 || placeholder.as_ref().is_some_and(|value| value.len() > 200) {
                    return Err("invalid file or folder picker");
                }
                (id, None)
            }
            UiNode::Select { id, label, options, default, options_from, options_field, value_from, value_path } => {
                if label.trim().is_empty() || label.len() > 120 || options.is_empty()
                    || options.iter().any(|option| option.is_empty() || option.len() > 120)
                    || options.iter().collect::<std::collections::HashSet<_>>().len() != options.len()
                    || default.as_ref().is_some_and(|value| !options.contains(value))
                    || options_from.as_ref().is_some_and(|key| key.trim().is_empty() || key.len() > 120)
                    || options_field.as_ref().is_some_and(|field| field.trim().is_empty() || field.len() > 80)
                    || value_from.as_ref().is_some_and(|key| key.trim().is_empty() || key.len() > 120)
                    || value_path.as_ref().is_some_and(|path| !path.starts_with("/") || path.len() > 256) {
                    return Err("invalid select control");
                }
                (id, None)
            }
            UiNode::DataList { id, key, collection, primary_field, secondary_fields, row_action, row_action_label, image_field, .. } => {
                if key.trim().is_empty() || key.len() > 120 || !valid_ui_id(collection)
                    || !valid_ui_id(primary_field) || image_field.as_ref().is_some_and(|field| !valid_ui_id(field)) || secondary_fields.len() > 12
                    || secondary_fields.iter().any(|field| !valid_ui_id(field))
                    || row_action.as_ref().is_some_and(|action| action.method.trim().is_empty() || action.method.len() > 160)
                    || row_action_label.as_ref().is_some_and(|label| label.trim().is_empty() || label.len() > 120) {
                    return Err("invalid data list control");
                }
                (id, None)
            }
            UiNode::Group { id, children, .. } | UiNode::Dialog { id, children, .. } => (id, Some(children.as_slice())),
            UiNode::AvatarPreview { id, key } => {
                if key.trim().is_empty() || key.len() > 120 { return Err("invalid avatar preview data key"); }
                (id, None)
            }
            UiNode::Status { id, key } => {
                if key.trim().is_empty() || key.len() > 120 { return Err("invalid UI status key"); }
                (id, None)
            }
        };
        if !valid_ui_id(id) || !ids.insert(id.clone()) {
            return Err("invalid or duplicate UI element identifier");
        }
        if let Some(children) = children {
            validate_ui_nodes(children, ids, depth + 1)?;
        }
    }
    Ok(())
}

/// One newline-delimited request from the host to a module.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub protocol: ProtocolVersion,
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

/// Structured error returned for a failed request.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProtocolError {
    pub code: String,
    pub message: String,
}

/// Outcome carried by one module response.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
pub enum ResponseOutcome {
    Success(Value),
    Error(ProtocolError),
}

/// One newline-delimited response from a module.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub protocol: ProtocolVersion,
    pub id: u64,
    pub outcome: ResponseOutcome,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_contribution_round_trips_and_validates() {
        let contribution = UiContribution {
            schema_version: 1,
            module_id: "io.github.waddon1.minecraft".into(),
            screens: vec![UiScreen {
                id: "studio".into(),
                title: "Modpack Studio".into(),
                nodes: vec![
                    UiNode::Text { id: "project-summary".into(), text: "Open a project".into() },
                    UiNode::Action {
                        id: "refresh-project".into(),
                        label: "Refresh".into(),
                        action: UiAction { method: "minecraft.studio.project.refresh".into(), params: serde_json::json!({ "project_path": "/tmp/pack" }) },
                    },
                ],
            }],
        };
        contribution.validate("io.github.waddon1.minecraft").unwrap();
        let encoded = serde_json::to_string(&contribution).unwrap();
        let decoded: UiContribution = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, contribution);
    }

    #[test]
    fn select_control_accepts_large_version_lists_without_arbitrary_count_limit() {
        let options = (0..10_000).map(|version| format!("1.{}.0", version)).collect::<Vec<_>>();
        let contribution = UiContribution {
            schema_version: 1,
            module_id: "example.module".into(),
            screens: vec![UiScreen {
                id: "instances".into(),
                title: "Instances".into(),
                nodes: vec![UiNode::Select {
                    id: "minecraft-version".into(),
                    label: "Minecraft version".into(),
                    default: options.first().cloned(),
                    options,
                    options_from: None,
                    options_field: None,
                    value_from: None,
                    value_path: None,
                }],
            }],
        };
        contribution.validate("example.module").unwrap();
    }

    #[test]
    fn ui_contribution_rejects_identity_mismatch_and_duplicate_ids() {
        let mut contribution = UiContribution {
            schema_version: 1,
            module_id: "io.github.waddon1.minecraft".into(),
            screens: vec![UiScreen {
                id: "studio".into(),
                title: "Studio".into(),
                nodes: vec![UiNode::Text { id: "same".into(), text: "One".into() },
                    UiNode::Status { id: "same".into(), key: "busy".into() }],
            }],
        };
        assert!(contribution.validate("another.module").is_err());
        assert!(contribution.validate("io.github.waddon1.minecraft").is_err());
        contribution.schema_version = 2;
        assert!(contribution.validate("io.github.waddon1.minecraft").is_err());
    }

    #[test]
    fn avatar_preview_node_round_trips_and_validates() {
        let contribution = UiContribution {
            schema_version: 1,
            module_id: "example.module".into(),
            screens: vec![UiScreen {
                id: "profile".into(),
                title: "Profile".into(),
                nodes: vec![UiNode::AvatarPreview {
                    id: "avatar".into(),
                    key: "avatar-data".into(),
                }],
            }],
        };
        contribution.validate("example.module").unwrap();
        let encoded = serde_json::to_string(&contribution).unwrap();
        let decoded: UiContribution = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, contribution);
    }

    #[test]
    fn file_picker_node_round_trips_and_validates() {
        let contribution = UiContribution {
            schema_version: 1,
            module_id: "example.module".into(),
            screens: vec![UiScreen {
                id: "imports".into(),
                title: "Imports".into(),
                nodes: vec![UiNode::FilePicker {
                    id: "package-archive".into(),
                    label: "Package archive".into(),
                    placeholder: Some("Select a package".into()),
                }],
            }],
        };
        contribution.validate("example.module").unwrap();
        let encoded = serde_json::to_string(&contribution).unwrap();
        let decoded: UiContribution = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, contribution);
    }

    #[test]
    fn external_link_node_round_trips_and_rejects_unsafe_urls() {
        let contribution = UiContribution {
            schema_version: 1,
            module_id: "example.module".into(),
            screens: vec![UiScreen {
                id: "featured".into(),
                title: "Featured".into(),
                nodes: vec![UiNode::Link {
                    id: "modrinth-pack".into(),
                    label: "View on Modrinth".into(),
                    url: "https://modrinth.com/modpack/example".into(),
                }],
            }],
        };
        contribution.validate("example.module").unwrap();
        let encoded = serde_json::to_string(&contribution).unwrap();
        let decoded: UiContribution = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, contribution);

        let unsafe_link = UiContribution {
            screens: vec![UiScreen {
                nodes: vec![UiNode::Link {
                    id: "unsafe-link".into(),
                    label: "Unsafe".into(),
                    url: "javascript:alert(1)".into(),
                }],
                ..contribution.screens[0].clone()
            }],
            ..contribution
        };
        assert!(unsafe_link.validate("example.module").is_err());
    }

    #[test]
    fn negotiates_compatible_minor_version() {
        let range = ProtocolRange {
            major: 1,
            min_minor: 0,
            max_minor: 2,
        };
        assert!(range.supports(ProtocolVersion { major: 1, minor: 0 }));
        assert!(range.supports(ProtocolVersion { major: 1, minor: 2 }));
        assert!(!range.supports(ProtocolVersion { major: 1, minor: 3 }));
        assert!(!range.supports(ProtocolVersion { major: 2, minor: 0 }));
    }

    #[test]
    fn rejects_invalid_protocol_ranges() {
        let range = ProtocolRange {
            major: 1,
            min_minor: 3,
            max_minor: 2,
        };
        assert!(range.validate().is_err());
    }

    #[test]
    fn successful_null_response_round_trips_as_json() {
        let response = Response {
            protocol: HOST_PROTOCOL,
            id: 8,
            outcome: ResponseOutcome::Success(Value::Null),
        };
        let encoded = serde_json::to_string(&response).unwrap();
        let decoded: Response = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, response);
    }

    #[test]
    fn error_response_round_trips_as_json() {
        let response = Response {
            protocol: HOST_PROTOCOL,
            id: 9,
            outcome: ResponseOutcome::Error(ProtocolError {
                code: "unsupported_method".into(),
                message: "The requested method is not supported".into(),
            }),
        };
        let encoded = serde_json::to_string(&response).unwrap();
        let decoded: Response = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, response);
    }

    #[test]
    fn request_round_trips_as_json() {
        let request = Request {
            protocol: HOST_PROTOCOL,
            id: 42,
            method: "module.describe".into(),
            params: serde_json::json!({}),
        };
        let encoded = serde_json::to_string(&request).unwrap();
        let decoded: Request = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, request);
    }
}
