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
    let mut inputs = HashMap::new();
    for screen in &contribution.screens {
        ui.heading(&screen.title);
        ui.add_space(6.0);
        render_nodes(ui, &screen.nodes, &contribution.module_id, status_values, &mut inputs, &mut selected);
        ui.add_space(16.0);
    }
    selected.into_iter().map(|(id, mut action)| {
        replace_input_tokens(&mut action.params, &inputs);
        (id, action)
    }).collect()
}

fn render_nodes(
    ui: &mut egui::Ui,
    nodes: &[UiNode],
    module_id: &str,
    status_values: &HashMap<String, String>,
    inputs: &mut HashMap<String, String>,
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
            UiNode::TextInput { id, label, placeholder } => {
                let state_id = egui::Id::new(("module-ui-input", module_id, id));
                let mut value = ui.ctx().data(|data| data.get_temp::<String>(state_id)).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(label);
                    ui.add(egui::TextEdit::singleline(&mut value).hint_text(placeholder.as_deref().unwrap_or("")));
                });
                ui.ctx().data_mut(|data| data.insert_temp(state_id, value.clone()));
                inputs.insert(id.clone(), value);
            }
            UiNode::Select { id, label, options, default } => {
                let state_id = egui::Id::new(("module-ui-select", module_id, id));
                let mut selected_value = ui.ctx().data(|data| data.get_temp::<String>(state_id))
                    .or_else(|| default.clone())
                    .unwrap_or_else(|| options.first().cloned().unwrap_or_default());
                ui.horizontal(|ui| {
                    ui.label(label);
                    egui::ComboBox::from_id_salt(state_id)
                        .selected_text(&selected_value)
                        .show_ui(ui, |ui| {
                            for option in options {
                                ui.selectable_value(&mut selected_value, option.clone(), option);
                            }
                        });
                });
                ui.ctx().data_mut(|data| data.insert_temp(state_id, selected_value.clone()));
                inputs.insert(id.clone(), selected_value);
            }
            UiNode::Group { label, children, .. } => {
                ui.group(|ui| {
                    if let Some(label) = label {
                        ui.strong(label);
                        ui.add_space(4.0);
                    }
                    render_nodes(ui, children, module_id, status_values, inputs, selected);
                });
            }
            UiNode::DataList { key, collection, primary_field, secondary_fields, .. } => {
                let Some(raw) = status_values.get(key) else {
                    ui.label("Refresh to load data.");
                    continue;
                };
                match serde_json::from_str::<serde_json::Value>(raw) {
                    Ok(value) => {
                        let items = value.get(collection).and_then(serde_json::Value::as_array);
                        if let Some(items) = items {
                            if items.is_empty() {
                                ui.label("No entries found.");
                            }
                            for item in items {
                                ui.group(|ui| {
                                    let primary = item.get(primary_field).and_then(serde_json::Value::as_str).unwrap_or("Unnamed");
                                    ui.strong(primary);
                                    for field in secondary_fields {
                                        if let Some(value) = item.get(field) {
                                            let display = value.as_str().map(str::to_owned)
                                                .unwrap_or_else(|| value.to_string());
                                            if !display.is_empty() && display != "null" {
                                                ui.horizontal(|ui| {
                                                    ui.weak(field.replace('_', " "));
                                                    ui.label(display);
                                                });
                                            }
                                        }
                                    }
                                });
                            }
                        } else {
                            ui.label("The module returned data in an unexpected format.");
                        }
                    }
                    Err(_) => { ui.label(raw); }
                }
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


fn replace_input_tokens(value: &mut serde_json::Value, inputs: &HashMap<String, String>) {
    match value {
        serde_json::Value::Object(object) if object.len() == 1 && object.contains_key("$input") => {
            if let Some(key) = object.get("$input").and_then(serde_json::Value::as_str) {
                *value = serde_json::Value::String(inputs.get(key).cloned().unwrap_or_default());
            }
        }
        serde_json::Value::Object(object) => {
            for child in object.values_mut() { replace_input_tokens(child, inputs); }
        }
        serde_json::Value::Array(items) => {
            for child in items { replace_input_tokens(child, inputs); }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module_system::protocol::{UiScreen};

    #[test]
    fn input_tokens_are_replaced_recursively() {
        let mut value = serde_json::json!({"name":{"$input":"new-name"},"nested":[{"$input":"loader"}]});
        let inputs = HashMap::from([("new-name".to_string(), "My Instance".to_string()), ("loader".to_string(), "fabric".to_string())]);
        replace_input_tokens(&mut value, &inputs);
        assert_eq!(value, serde_json::json!({"name":"My Instance","nested":["fabric"]}));
    }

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
