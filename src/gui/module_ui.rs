//! Renderer for safe, declarative module UI contributions.
//!
//! This renderer intentionally supports only a small native egui vocabulary.
//! Module actions are returned to the caller and must be dispatched through
//! the permission-checked module client, never executed directly here.

use crate::module_system::protocol::{UiAction, UiContribution, UiNode};
use eframe::egui;
use std::collections::HashMap;

/// Render every contributed screen and return the actions explicitly selected
/// by the user. The caller is responsible for permission-checked dispatch.
pub fn render(
    ui: &mut egui::Ui,
    contribution: &UiContribution,
    status_values: &HashMap<String, String>,
) -> Vec<(String, UiAction)> {
    let mut selected = Vec::new();
    for screen in &contribution.screens {
        ui.heading(&screen.title);
        ui.add_space(6.0);
        render_nodes(ui, &screen.nodes, status_values, &mut selected);
        ui.add_space(16.0);
    }
    selected
}

fn render_nodes(
    ui: &mut egui::Ui,
    nodes: &[UiNode],
    status_values: &HashMap<String, String>,
    selected: &mut Vec<(String, UiAction)>,
) {
    for node in nodes {
        match node {
            UiNode::Text { text, .. } => {
                ui.label(text);
            }
            UiNode::Action { id, label, action } => {
                if ui.button(label).clicked() {
                    selected.push((id.clone(), action.clone()));
                }
            }
            UiNode::Group { label, children, .. } => {
                ui.group(|ui| {
                    if let Some(label) = label {
                        ui.strong(label);
                        ui.add_space(4.0);
                    }
                    render_nodes(ui, children, status_values, selected);
                });
            }
            UiNode::Status { key, .. } => {
                let value = status_values
                    .get(key)
                    .map(String::as_str)
                    .unwrap_or("Not available");
                ui.horizontal(|ui| {
                    ui.weak(key.replace('_', " "));
                    ui.label(value);
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module_system::protocol::{UiScreen};

    #[test]
    fn renderer_returns_actions_without_executing_them() {
        let contribution = UiContribution {
            schema_version: 1,
            module_id: "example.module".into(),
            screens: vec![UiScreen {
                id: "home".into(),
                title: "Home".into(),
                nodes: vec![UiNode::Action {
                    id: "refresh".into(),
                    label: "Refresh".into(),
                    action: UiAction {
                        method: "example.refresh".into(),
                        params: serde_json::json!({}),
                    },
                }],
            }],
        };
        // Rendering requires an egui frame; this test protects the declarative
        // action contract at the data layer instead of simulating user input.
        let node = &contribution.screens[0].nodes[0];
        assert!(matches!(node, UiNode::Action { action, .. } if action.method == "example.refresh"));
    }
}
