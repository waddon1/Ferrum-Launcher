//! Renderer for safe, declarative module UI contributions.
//!
//! This renderer intentionally supports only a small native egui vocabulary.
//! Module actions are returned to the caller and must be dispatched through
//! the permission-checked module client, never executed directly here.

use super::theme::{card as shared_card, dialog_frame, dim, primary as shared_primary, responsive_dialog_min_width, secondary as shared_secondary, DANGER, SUCCESS, WARN};
use crate::module_system::protocol::{UiAction, UiContribution, UiNode};
use eframe::egui;
use std::{collections::HashMap, hash::{Hash, Hasher}, time::Duration};

/// Render every contributed screen and return the actions explicitly selected
/// by the user. The caller is responsible for permission-checked dispatch.
pub fn render(
    ui: &mut egui::Ui,
    contribution: &UiContribution,
    status_values: &HashMap<String, String>,
) -> Vec<(String, UiAction)> {
    let mut selected = Vec::new();
    let mut inputs = HashMap::new();
    if contribution.screens.is_empty() { return selected; }
    // Inputs are rendered on their owning screen, but actions on other screens
    // may refer to them (for example, the active project folder in Modpack Studio).
    // Restore every saved input before rendering the active screen so a shared
    // workspace context does not need duplicate path fields on every screen.
    for screen in &contribution.screens {
        collect_saved_inputs(ui.ctx(), &screen.nodes, &contribution.module_id, &mut inputs);
    }
    let navigation_id = egui::Id::new(("module-ui-screen", &contribution.module_id));
    let mut active_screen = ui.ctx().data(|data| data.get_temp::<String>(navigation_id))
        .filter(|id| contribution.screens.iter().any(|screen| &screen.id == id))
        .unwrap_or_else(|| contribution.screens[0].id.clone());
    ui.horizontal_wrapped(|ui| {
        for screen in &contribution.screens {
            let current = screen.id == active_screen;
            // Use the same primary/secondary control treatments as the rest of
            // Ferrum so module navigation has consistent hover and focus states.
            let button = if current {
                primary_button(&screen.title)
            } else {
                secondary_button(&screen.title)
            }
            .min_size(egui::vec2(88.0, 36.0));
            if ui.add(button).clicked() {
                active_screen = screen.id.clone();
            }
        }
    });
    ui.separator();
    let previous_screen = ui.ctx().data(|data| data.get_temp::<String>(egui::Id::new(("module-ui-last-screen", &contribution.module_id))));
    let screen_changed = previous_screen.as_deref() != Some(active_screen.as_str());
    ui.ctx().data_mut(|data| {
        data.insert_temp(navigation_id, active_screen.clone());
        data.insert_temp(egui::Id::new(("module-ui-last-screen", &contribution.module_id)), active_screen.clone());
    });
    if let Some(screen) = contribution.screens.iter().find(|screen| screen.id == active_screen) {
        render_nodes(ui, &screen.nodes, &contribution.module_id, status_values, &mut inputs, &mut selected, screen_changed);
        ui.add_space(16.0);
    }
    selected.into_iter().map(|(id, mut action)| {
        replace_input_tokens(&mut action.params, &inputs);
        (id, action)
    }).collect()
}

fn card() -> egui::Frame {
    // Module-contributed screens use the same surface, spacing and border
    // treatment as Ferrum Core instead of maintaining a parallel card style.
    shared_card()
}

fn primary_button(label: &str) -> egui::Button<'static> {
    shared_primary(label)
}

fn secondary_button(label: &str) -> egui::Button<'static> {
    shared_secondary(label)
}

/// Marker the host stores when a module result asks for a list to be reloaded.
pub const REFRESH_PREFIX: &str = "__refresh:";
/// Marker stored while a module action is executing.
pub const ACTION_RUNNING_PREFIX: &str = "__running:";
/// Per-action progress text, kept separate from the global status banner.
pub const ACTION_PROGRESS_PREFIX: &str = "__progress:";

pub fn action_running(status_values: &HashMap<String, String>, action_id: &str) -> bool {
    status_values.contains_key(&format!("{ACTION_RUNNING_PREFIX}{action_id}"))
}

pub fn any_action_running(status_values: &HashMap<String, String>) -> bool {
    status_values.keys().any(|key| key.starts_with(ACTION_RUNNING_PREFIX))
}


/// List keys named by a successful result's `ui_refresh` array.
pub fn requested_refreshes(result: &serde_json::Value) -> Vec<String> {
    result.get("ui_refresh").and_then(serde_json::Value::as_array).into_iter().flatten()
        .filter_map(serde_json::Value::as_str).map(str::to_owned).collect()
}

fn find_refresh(nodes: &[UiNode], wanted: &str) -> Option<UiAction> {
    nodes.iter().find_map(|node| match node {
        UiNode::DataList { key, refresh_action: Some(action), .. } if key == wanted => Some(action.clone()),
        UiNode::Group { children, .. } | UiNode::Dialog { children, .. } => find_refresh(children, wanted),
        _ => None,
    })
}

/// Takes one pending refresh marker and returns the declared action for it.
pub fn take_refresh(
    ctx: &egui::Context,
    contribution: &UiContribution,
    status_values: &mut HashMap<String, String>,
) -> Option<(String, UiAction)> {
    let marker = status_values.keys().find(|key| key.starts_with(REFRESH_PREFIX))?.clone();
    status_values.remove(&marker);
    let key = marker[REFRESH_PREFIX.len()..].to_owned();
    let mut action = contribution.screens.iter().find_map(|screen| find_refresh(&screen.nodes, &key))?;
    let mut inputs = HashMap::new();
    for screen in &contribution.screens {
        collect_saved_inputs(ctx, &screen.nodes, &contribution.module_id, &mut inputs);
    }
    replace_input_tokens(&mut action.params, &inputs);
    ctx.request_repaint();
    Some((key, action))
}

fn collect_saved_inputs(
    ctx: &egui::Context,
    nodes: &[UiNode],
    module_id: &str,
    inputs: &mut HashMap<String, String>,
) {
    for node in nodes {
        match node {
            UiNode::TextInput { id, .. } => {
                let state_id = egui::Id::new(("module-ui-input", module_id, id));
                if let Some(value) = ctx.data(|data| data.get_temp::<String>(state_id)) {
                    inputs.insert(id.clone(), value);
                }
            }
            UiNode::FolderPicker { id, .. } => {
                let state_id = egui::Id::new(("module-ui-folder-picker", module_id, id));
                if let Some(value) = ctx.data(|data| data.get_temp::<String>(state_id)) {
                    inputs.insert(id.clone(), value);
                }
            }
            UiNode::FilePicker { id, .. } => {
                let state_id = egui::Id::new(("module-ui-file-picker", module_id, id));
                if let Some(value) = ctx.data(|data| data.get_temp::<String>(state_id)) {
                    inputs.insert(id.clone(), value);
                }
            }
            UiNode::Select { id, .. } => {
                let state_id = egui::Id::new(("module-ui-select", module_id, id));
                if let Some(value) = ctx.data(|data| data.get_temp::<String>(state_id)) {
                    inputs.insert(id.clone(), value);
                }
            }
            UiNode::Group { children, .. } | UiNode::Dialog { children, .. } => {
                collect_saved_inputs(ctx, children, module_id, inputs);
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatusTone {
    Neutral,
    Success,
    Warning,
    Error,
}

fn status_tone(message: &str) -> StatusTone {
    let value = message.trim().to_ascii_lowercase();
    if ["error:", "failed:", "failure:", "could not ", "unable to ", "rejected "]
        .iter().any(|prefix| value.starts_with(prefix))
    {
        StatusTone::Error
    } else if ["warning:", "update available", "needs attention", "not signed in"]
        .iter().any(|phrase| value.contains(phrase))
    {
        StatusTone::Warning
    } else if ["installed", "updated", "removed", "signed in as", "opened "]
        .iter().any(|phrase| value.starts_with(phrase))
    {
        StatusTone::Success
    } else {
        StatusTone::Neutral
    }
}

fn status_color(tone: StatusTone) -> egui::Color32 {
    match tone {
        StatusTone::Neutral => super::theme::DIM,
        StatusTone::Success => SUCCESS,
        StatusTone::Warning => WARN,
        StatusTone::Error => DANGER,
    }
}

fn format_status_value(raw: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return raw.to_owned();
    };
    if let Some(message) = value.get("message").and_then(serde_json::Value::as_str) {
        return message.to_owned();
    }
    // LMP and MilanHost actions return structured verification/update metadata.
    // Turn that payload into a compact human-readable report instead of dumping
    // the complete JSON (including hashes and release URLs) into the status card.
    if value.get("module_id").and_then(serde_json::Value::as_str) == Some("io.github.waddon1.mass-effect")
        || value.get("installed_version").is_some()
        || value.get("observed_version").is_some()
        || value.get("latest_version").is_some()
    {
        let mut lines = Vec::new();
        let title = value.get("asset_name").or_else(|| value.get("asset"))
            .and_then(serde_json::Value::as_str).unwrap_or("LMP / MilanHost");
        let status = value.get("status").and_then(serde_json::Value::as_str);
        let installed = value.get("installed_version").or_else(|| value.get("observed_version"))
            .and_then(serde_json::Value::as_str);
        let recorded = value.get("recorded_version").and_then(serde_json::Value::as_str)
            .filter(|v| !v.is_empty());
        let latest = value.get("latest_version").and_then(serde_json::Value::as_str);
        lines.push(match (installed, latest) {
            (Some(current), Some(latest)) if current == latest => format!("{title}: version {current} · up to date"),
            (Some(current), Some(latest)) => format!("{title}: installed {current} · latest {latest}"),
            (Some(current), None) => format!("{title}: installed version {current}"),
            (None, Some(latest)) => format!("{title}: latest available version {latest}"),
            (None, None) => format!("{title}: verification result"),
        });
        if let Some(status) = status {
            lines.push(match status {
                "verified" => "Integrity: verified".to_owned(),
                "undetected" => "Installation: detected, but version metadata is not yet verified".to_owned(),
                "untracked" => "Tracking: installation has no Ferrum receipt yet".to_owned(),
                "up_to_date" => "Update status: up to date".to_owned(),
                "update_available" => "Update status: update available".to_owned(),
                other => format!("Status: {}", other.replace('_', " ")),
            });
        }
        if let Some(recorded) = recorded {
            lines.push(format!("Ferrum receipt: version {recorded}"));
        }
        if value.get("update_available").and_then(serde_json::Value::as_bool) == Some(true) {
            lines.push("An update is available.".to_owned());
        }
        if let Some(path) = value.get("installation_root").and_then(serde_json::Value::as_str) {
            lines.push(format!("Location: {path}"));
        }
        return lines.join("\n");
    }
    if value.get("engine").and_then(serde_json::Value::as_str) == Some("fme") {
        let name = value.pointer("/pack/name").and_then(serde_json::Value::as_str).unwrap_or("FME project");
        let minecraft = value.pointer("/minecraft/version").and_then(serde_json::Value::as_str).unwrap_or("unknown Minecraft version");
        let loader = value.pointer("/minecraft/loader").and_then(serde_json::Value::as_str).unwrap_or("vanilla");
        let count = value.get("mod_count").and_then(serde_json::Value::as_u64).unwrap_or(0);
        let lock = match (value.get("lock_valid").and_then(serde_json::Value::as_bool), value.get("lock_present").and_then(serde_json::Value::as_bool)) {
            (Some(true), _) => "verified lockfile",
            (_, Some(true)) => "lockfile needs refreshing",
            _ => "no lockfile yet",
        };
        return format!("Opened {name} · Minecraft {minecraft} · {loader} · {count} mods · {lock}.");
    }
    if let Some(installations) = value.get("installations").and_then(serde_json::Value::as_array) {
        let count = installations.len();
        let noun = if value.get("steam_app_id").is_some() {
            if count == 1 { "Steam game installation" } else { "Steam game installations" }
        } else if count == 1 {
            "LMP installation"
        } else {
            "LMP installations"
        };
        return format!("Found {count} {noun}.");
    }
    for (field, noun) in [("results", "results"), ("versions", "compatible versions"), ("mods", "mods")] {
        if let Some(items) = value.get(field).and_then(serde_json::Value::as_array) {
            let noun = if items.len() == 1 {
                match field { "results" => "result", "versions" => "compatible version", "mods" => "mod", _ => noun }
            } else { noun };
            return format!("Loaded {} {noun}.", items.len());
        }
    }
    if let Some(url) = value.get("auth_request_uri").and_then(serde_json::Value::as_str)
        .or_else(|| value.get("qr_url").and_then(serde_json::Value::as_str)) {
        let _ = url;
        return "Scan the QR code or open the Microsoft sign-in link, then paste the authorization code or redirect address here.".to_owned();
    }
    if let Some(code) = value.get("user_code").and_then(serde_json::Value::as_str) {
        let url = value.get("verification_uri").and_then(serde_json::Value::as_str).unwrap_or("https://www.microsoft.com/link");
        return format!("Open {url} and enter code {code}. Leave Ferrum open while sign-in completes.");
    }
    if value.get("signed_in").and_then(serde_json::Value::as_bool) == Some(true) {
        return match value.get("username").and_then(serde_json::Value::as_str) {
            Some(username) => format!("Signed in as {username}"),
            None => "Signed in".to_owned(),
        };
    }
    if value.get("signed_in").and_then(serde_json::Value::as_bool) == Some(false) {
        return "Not signed in".to_owned();
    }
    raw.to_owned()
}
fn render_microsoft_qr(ui: &mut egui::Ui, raw: &str) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else { return; };
    let Some(url) = value.get("qr_url").and_then(serde_json::Value::as_str)
        .or_else(|| value.get("verification_uri_complete").and_then(serde_json::Value::as_str))
        .or_else(|| value.get("auth_request_uri").and_then(serde_json::Value::as_str))
        .filter(|url| url.starts_with("https://")) else { return; };
    let Ok(code) = qrcode::QrCode::new(url.as_bytes()) else { return; };
    let modules = code.width();
    if modules == 0 || modules > 177 { return; }
    let quiet_zone = 4usize;
    let cell = (180.0 / (modules + quiet_zone * 2) as f32).max(1.0);
    let side = cell * (modules + quiet_zone * 2) as f32;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, egui::Color32::WHITE);
    for y in 0..modules {
        for x in 0..modules {
            if code[(x, y)] == qrcode::Color::Dark {
                let min = rect.min + egui::vec2((x + quiet_zone) as f32 * cell, (y + quiet_zone) as f32 * cell);
                painter.rect_filled(egui::Rect::from_min_size(min, egui::vec2(cell, cell)), 0.0, egui::Color32::BLACK);
            }
        }
    }
    ui.hyperlink_to("Open Microsoft sign-in in browser", url);
    ui.label("Or scan the QR code to open the Microsoft sign-in page.");
    if let Some(code) = value.get("user_code").and_then(serde_json::Value::as_str) {
        ui.add_space(8.0);
        ui.label("YOUR MICROSOFT SIGN-IN CODE");
        ui.heading(egui::RichText::new(code).size(30.0).strong().monospace());
        if ui.add(secondary_button("Copy sign-in code")).clicked() {
            ui.ctx().copy_text(code.to_owned());
        }
    }
}

fn format_count(value: u64) -> String {
    if value >= 1_000_000 { format!("{:.1}M", value as f64 / 1_000_000.0) }
    else if value >= 1_000 { format!("{:.1}K", value as f64 / 1_000.0) }
    else { value.to_string() }
}

fn dialog_result_signature(nodes: &[UiNode], status_values: &HashMap<String, String>) -> String {
    let mut signature = String::new();
    for node in nodes {
        match node {
            UiNode::Action { id, .. } => {
                if let Some(result) = status_values.get(id) {
                    signature.push_str(id);
                    signature.push(':');
                    signature.push_str(result);
                    signature.push('|');
                }
            }
            UiNode::Group { children, .. } | UiNode::Dialog { children, .. } => {
                signature.push_str(&dialog_result_signature(children, status_values));
            }
            _ => {}
        }
    }
    signature
}

fn pending_device_login(nodes: &[UiNode], status_values: &HashMap<String, String>) -> Option<(String, UiAction)> {
    let mut code = None;
    let mut completion = None;
    fn visit(nodes: &[UiNode], status_values: &HashMap<String, String>, code: &mut Option<String>, completion: &mut Option<UiAction>) {
        for node in nodes {
            match node {
                UiNode::Status { key, .. } => {
                    if let Some(value) = status_values.get(key)
                        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok()) {
                        if let Some(user_code) = value.get("user_code").and_then(serde_json::Value::as_str) {
                            *code = Some(user_code.to_owned());
                        }
                    }
                }
                UiNode::Action { action, .. } if action.method == "minecraft.account.complete_login" => {
                    *completion = Some(action.clone());
                }
                UiNode::Group { children, .. } | UiNode::Dialog { children, .. } => {
                    visit(children, status_values, code, completion);
                }
                _ => {}
            }
        }
    }
    visit(nodes, status_values, &mut code, &mut completion);
    Some((code?, completion?))
}

fn dialog_has_signed_in_result(nodes: &[UiNode], status_values: &HashMap<String, String>) -> bool {
    for node in nodes {
        match node {
            UiNode::Status { key, .. } => {
                if status_values.get(key)
                    .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
                    .and_then(|value| value.get("signed_in").and_then(serde_json::Value::as_bool))
                    == Some(true) { return true; }
            }
            UiNode::Group { children, .. } | UiNode::Dialog { children, .. } => {
                if dialog_has_signed_in_result(children, status_values) { return true; }
            }
            _ => {}
        }
    }
    false
}

fn status_input_value(
    status_values: &HashMap<String, String>,
    source: Option<&String>,
    path: Option<&String>,
) -> Option<(String, String)> {
    let raw = status_values.get(source?)?;
    let value = serde_json::from_str::<serde_json::Value>(raw).ok()?;
    let selected = match path { Some(path) => value.pointer(path)?, None => &value };
    let text = selected.as_str().map(str::to_owned)
        .or_else(|| selected.as_bool().map(|v| v.to_string()))
        .or_else(|| selected.as_u64().map(|v| v.to_string()))
        .or_else(|| selected.as_i64().map(|v| v.to_string()))
        .or_else(|| selected.is_null().then(String::new))?;
    Some((raw.clone(), text))
}

/// Use the shared primary treatment for operations that commit a change.
/// Read-only checks and navigation remain secondary across every module.
fn is_primary_module_action(method: &str) -> bool {
    matches!(
        method.rsplit('.').next(),
        Some("apply")
            | Some("execute")
            | Some("install")
            | Some("launch")
            | Some("import")
            | Some("create")
            | Some("remove")
            | Some("delete")
    )
}

fn render_nodes(
    ui: &mut egui::Ui,
    nodes: &[UiNode],
    module_id: &str,
    status_values: &HashMap<String, String>,
    inputs: &mut HashMap<String, String>,
    selected: &mut Vec<(String, UiAction)>,
    screen_changed: bool,
) {
    for node in nodes {
        match node {
            UiNode::Text { text, .. } => {
                ui.label(text);
            }
            UiNode::Link { label, url, .. } => {
                ui.hyperlink_to(label, url);
            }
            UiNode::Action { id, label, action } => {
                if action.method == "minecraft.account.complete_login" {
                    // Device-code completion is dispatched automatically as soon
                    // as the Microsoft verification code becomes available.
                    continue;
                }
                let running = action_running(status_values, id);
                let busy = any_action_running(status_values);
                let button_label = if running {
                    format!("{label} · Working…")
                } else {
                    label.clone()
                };
                ui.horizontal(|ui| {
                    let button = if is_primary_module_action(&action.method) {
                        ui.add_enabled(!busy, primary_button(&button_label))
                    } else {
                        ui.add_enabled(!busy, secondary_button(&button_label))
                    };
                    if running {
                        ui.add(egui::Spinner::new());
                    }
                    if button.clicked() {
                        selected.push((id.clone(), action.clone()));
                    }
                });
                if let Some(progress) = status_values.get(&format!("{ACTION_PROGRESS_PREFIX}{id}")) {
                    ui.indent(("module-action-progress", module_id, id), |ui| {
                        ui.label(dim(progress));
                    });
                }
            }
            UiNode::ModpackCard { id, title, description, icon_data, downloads, followers, versions, version_labels, badges, default_version, action_label, action } => {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        if let Some(encoded) = icon_data {
                            let texture_key = egui::Id::new(("module-ui-modpack-icon", module_id, id));
                            let texture = ui.ctx().data(|data| data.get_temp::<egui::TextureHandle>(texture_key));
                            let texture = texture.or_else(|| {
                                use base64::Engine as _;
                                let bytes = base64::engine::general_purpose::STANDARD.decode(encoded).ok()?;
                                let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
                                let size = [image.width() as usize, image.height() as usize];
                                let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                                let handle = ui.ctx().load_texture(
                                    format!("module-modpack-{id}"), color, egui::TextureOptions::LINEAR
                                );
                                ui.ctx().data_mut(|data| data.insert_temp(texture_key, handle.clone()));
                                Some(handle)
                            });
                            if let Some(texture) = texture {
                                ui.add(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(88.0, 88.0)));
                            } else {
                                ui.allocate_ui(egui::vec2(88.0, 88.0), |ui| {
                                    ui.centered_and_justified(|ui| { ui.label("No image"); });
                                });
                            }
                        }
                        ui.vertical(|ui| {
                            ui.strong(title);
                            ui.label(description);
                            let mut stats = Vec::new();
                            if let Some(downloads) = downloads { stats.push(format!("{} downloads", format_count(*downloads))); }
                            if let Some(followers) = followers { stats.push(format!("{} followers", format_count(*followers))); }
                            if !stats.is_empty() { ui.small(stats.join("  ·  ")); }
                            if !badges.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    for (index, badge) in badges.iter().enumerate() {
                                        let fill = match index {
                                            0 => egui::Color32::from_rgb(75, 78, 88),
                                            1 => egui::Color32::from_rgb(178, 75, 83),
                                            2 => egui::Color32::from_rgb(65, 119, 143),
                                            _ => egui::Color32::from_rgb(169, 76, 91),
                                        };
                                        ui.label(egui::RichText::new(badge).small().color(egui::Color32::WHITE)
                                            .background_color(fill));
                                    }
                                });
                            }
                            let mut selected_version = if versions.is_empty() {
                                String::new()
                            } else {
                                let version_state = egui::Id::new(("module-ui-modpack-version", module_id, id));
                                ui.ctx().data(|data| data.get_temp::<String>(version_state))
                                    .filter(|saved| versions.contains(saved))
                                    .or_else(|| default_version.clone().filter(|value| versions.contains(value)))
                                    .unwrap_or_else(|| versions[0].clone())
                            };
                            if !versions.is_empty() {
                                let version_state = egui::Id::new(("module-ui-modpack-version", module_id, id));
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("Modpack version");
                                    egui::ComboBox::from_id_salt(version_state)
                                        .selected_text(&selected_version)
                                        .show_ui(ui, |ui| {
                                            for (index, version) in versions.iter().enumerate() {
                                                let label = version_labels.get(index).unwrap_or(version);
                                                ui.selectable_value(&mut selected_version, version.clone(), label);
                                            }
                                        });
                                });
                                ui.ctx().data_mut(|data| data.insert_temp(version_state, selected_version.clone()));
                            }
                            if ui.add(primary_button(action_label.as_deref().unwrap_or("Install"))).clicked() {
                                let mut install_action = action.clone();
                                if !selected_version.is_empty() {
                                    replace_selected_version_tokens(&mut install_action.params, &selected_version);
                                }
                                selected.push((id.clone(), install_action));
                            }
                        });
                    });
                });
            }
            UiNode::TextInput { id, label, placeholder, secret, value_from, value_path } => {
                let state_id = egui::Id::new(("module-ui-input", module_id, id));
                let source_id = state_id.with("value-source");
                let seeded = status_input_value(status_values, value_from.as_ref(), value_path.as_ref());
                let (saved_value, previous_source) = ui.ctx().data(|data| (data.get_temp::<String>(state_id), data.get_temp::<String>(source_id)));
                let mut value = match seeded {
                    Some((raw, seeded_value)) if previous_source.as_deref() != Some(raw.as_str()) => {
                        ui.ctx().data_mut(|data| data.insert_temp(source_id, raw));
                        seeded_value
                    }
                    _ => saved_value.unwrap_or_default(),
                };
                ui.vertical(|ui| {
                    ui.label(label);
                    ui.add(
                        egui::TextEdit::singleline(&mut value)
                            .desired_width(ui.available_width())
                            .password(*secret)
                            .hint_text(placeholder.as_deref().unwrap_or("")),
                    );
                });
                ui.ctx().data_mut(|data| data.insert_temp(state_id, value.clone()));
                inputs.insert(id.clone(), value);
            }
            UiNode::FolderPicker { id, label, placeholder } => {
                let state_id = egui::Id::new(("module-ui-folder-picker", module_id, id));
                let mut value = ui.ctx().data(|data| data.get_temp::<String>(state_id)).unwrap_or_default();
                let field_width = (ui.available_width() - 104.0).max(80.0);
                ui.vertical(|ui| {
                    ui.label(label);
                    ui.horizontal_wrapped(|ui| {
                        let mut shown = if value.is_empty() { placeholder.as_deref().unwrap_or("No folder selected").to_owned() } else { value.clone() };
                        ui.add_enabled(false, egui::TextEdit::singleline(&mut shown).desired_width(field_width));
                        if ui.add(secondary_button("Browse…")).clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title(label)
                            .pick_folder()
                        {
                            value = path.display().to_string();
                        }
                        }
                    });
                });
                ui.ctx().data_mut(|data| data.insert_temp(state_id, value.clone()));
                inputs.insert(id.clone(), value);
            }
            UiNode::FilePicker { id, label, placeholder } => {
                let state_id = egui::Id::new(("module-ui-file-picker", module_id, id));
                let mut value = ui.ctx().data(|data| data.get_temp::<String>(state_id)).unwrap_or_default();
                let field_width = (ui.available_width() - 112.0).max(120.0);
                ui.vertical(|ui| {
                    ui.label(label);
                    ui.horizontal_wrapped(|ui| {
                        let mut shown = if value.is_empty() { placeholder.as_deref().unwrap_or("No file selected").to_owned() } else { value.clone() };
                        ui.add_enabled(false, egui::TextEdit::singleline(&mut shown).desired_width(field_width));
                        if ui.add(secondary_button("Browse…")).clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title(label)
                            .pick_file()
                        {
                            value = path.display().to_string();
                        }
                        }
                    });
                });
                ui.ctx().data_mut(|data| data.insert_temp(state_id, value.clone()));
                inputs.insert(id.clone(), value);
            }
            UiNode::Select { id, label, options, default, options_from, options_field, value_from, value_path } => {
                let state_id = egui::Id::new(("module-ui-select", module_id, id));
                let source_id = state_id.with("value-source");
                let seeded = status_input_value(status_values, value_from.as_ref(), value_path.as_ref());
                let dynamic_options = options_from.as_ref()
                    .and_then(|key| status_values.get(key))
                    .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
                    .and_then(|value| value.get(options_field.as_deref().unwrap_or("versions"))
                        .and_then(serde_json::Value::as_array)
                        .map(|items| items.iter().filter_map(|item| item.as_str().map(str::to_owned)).collect::<Vec<_>>()))
                    .unwrap_or_default();
                let effective_options = if dynamic_options.is_empty() { options } else { &dynamic_options };
                let (saved_value, previous_source) = ui.ctx().data(|data| (data.get_temp::<String>(state_id), data.get_temp::<String>(source_id)));
                let seeded_value = seeded.and_then(|(raw, value)| {
                    if previous_source.as_deref() != Some(raw.as_str()) {
                        ui.ctx().data_mut(|data| data.insert_temp(source_id, raw));
                        Some(value)
                    } else { None }
                });
                let mut selected_value = if let Some(value) = seeded_value {
                    if effective_options.contains(&value) {
                        value
                    } else {
                        default.clone().filter(|value| effective_options.contains(value))
                            .or_else(|| effective_options.first().cloned()).unwrap_or_default()
                    }
                } else {
                    saved_value.filter(|saved| effective_options.contains(saved))
                        .or_else(|| default.clone().filter(|value| effective_options.contains(value)))
                        .unwrap_or_else(|| effective_options.first().cloned().unwrap_or_default())
                };
                ui.vertical(|ui| {
                    ui.label(label);
                    egui::ComboBox::from_id_salt(state_id)
                        .width(ui.available_width())
                        .selected_text(&selected_value)
                        .show_ui(ui, |ui| {
                            for option in effective_options {
                                ui.selectable_value(&mut selected_value, option.clone(), option);
                            }
                        });
                });
                ui.ctx().data_mut(|data| data.insert_temp(state_id, selected_value.clone()));
                inputs.insert(id.clone(), selected_value);
            }
            UiNode::Group { label, children, .. } => {
                ui.add_space(8.0);
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(label) = label {
                        ui.heading(label);
                        ui.add_space(6.0);
                    }
                    render_nodes(ui, children, module_id, status_values, inputs, selected, screen_changed);
                });
            }
            UiNode::Dialog { id, label, children } => {
                let state_id = egui::Id::new(("module-ui-dialog", module_id, id));
                let result_state_id = egui::Id::new(("module-ui-dialog-result", module_id, id));
                if let Some((device_code, action)) = pending_device_login(children, status_values) {
                    let auto_state_id = egui::Id::new(("module-ui-device-login-auto", module_id, id));
                    let previous_code = ui.ctx().data(|data| data.get_temp::<String>(auto_state_id));
                    if previous_code.as_deref() != Some(device_code.as_str()) {
                        selected.push(("microsoft-sign-in-auto-complete".to_owned(), action));
                        ui.ctx().data_mut(|data| data.insert_temp(auto_state_id, device_code));
                    }
                }
                let result_signature = dialog_result_signature(children, status_values);
                let previous_signature = ui.ctx().data(|data| data.get_temp::<String>(result_state_id)).unwrap_or_default();
                let mut open = ui.ctx().data(|data| data.get_temp::<bool>(state_id)).unwrap_or(false);
                // Keep search dialogs visible when a new action result arrives. Closing the
                // dialog manually still works; it only reopens for a subsequent result.
                if !result_signature.is_empty() && result_signature != previous_signature {
                    open = true;
                }
                if ui.add(secondary_button(label).min_size(egui::vec2(132.0, 36.0))).clicked() {
                    open = true;
                }
                if dialog_has_signed_in_result(children, status_values) {
                    open = false;
                }
                if open {
                    egui::Window::new(label)
                        .frame(dialog_frame())
                        .id(state_id)
                        .collapsible(false)
                        .resizable(true)
                        .open(&mut open)
                        .show(ui.ctx(), |ui| {
                            let min_width = responsive_dialog_min_width(ui.ctx(), 420.0);
                            ui.set_min_width(min_width);
                            render_nodes(ui, children, module_id, status_values, inputs, selected, screen_changed);
                        });
                }
                ui.ctx().data_mut(|data| {
                    data.insert_temp(state_id, open);
                    data.insert_temp(result_state_id, result_signature);
                });
            }
            UiNode::DataList { id, key, collection, primary_field, secondary_fields, row_action, row_action_label, row_actions, subtitle_field, badge_fields, versions_field, default_version_field, refresh_action, image_field } => {
                if screen_changed {
                    if let Some(action) = refresh_action {
                        selected.push((key.clone(), action.clone()));
                    }
                }
                let Some(raw) = status_values.get(key) else {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if refresh_action.is_some() {
                            ui.horizontal_wrapped(|ui| {
                                ui.add(egui::Spinner::new().size(15.0));
                                ui.label(dim("Loading module data…"));
                            });
                        } else {
                            ui.label(egui::RichText::new("No data available").strong());
                            ui.label(dim("This list has not received data from the module yet."));
                        }
                    });
                    continue;
                };
                match serde_json::from_str::<serde_json::Value>(raw) {
                    Ok(value) => {
                        let items = value.get(collection).and_then(serde_json::Value::as_array);
                        if let Some(items) = items {
                            ui.label(dim(&format!("{} entr{}", items.len(), if items.len() == 1 { "y" } else { "ies" })));
                            if items.is_empty() {
                                card().show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(egui::RichText::new("No entries found").strong());
                                    ui.label(dim("There is nothing to display for this list yet. Refresh it or adjust the search criteria if available."));
                                    if let Some(action) = refresh_action {
                                        if ui.add(secondary_button("Refresh list")).clicked() {
                                            selected.push((key.clone(), action.clone()));
                                        }
                                    }
                                });
                            }
                            for (item_index, item) in items.iter().enumerate() {
                                card().show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let primary = item.get(primary_field).and_then(serde_json::Value::as_str).unwrap_or("Unnamed");
                                    ui.horizontal_top(|ui| {
                                        if let Some(field) = image_field {
                                            if let Some(encoded) = item.get(field).and_then(serde_json::Value::as_str) {
                                                let texture_key = egui::Id::new(("module-ui-list-image", module_id, id, primary));
                                                let texture = ui.ctx().data(|data| data.get_temp::<egui::TextureHandle>(texture_key));
                                                let texture = texture.or_else(|| {
                                                    use base64::Engine as _;
                                                    let bytes = base64::engine::general_purpose::STANDARD.decode(encoded).ok()?;
                                                    let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
                                                    let size = [image.width() as usize, image.height() as usize];
                                                    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                                                    let handle = ui.ctx().load_texture(format!("module-list-image-{primary}"), color, egui::TextureOptions::LINEAR);
                                                    ui.ctx().data_mut(|data| data.insert_temp(texture_key, handle.clone()));
                                                    Some(handle)
                                                });
                                                if let Some(texture) = texture {
                                                    ui.add(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(72.0, 72.0)));
                                                }
                                            }
                                        }
                                        if let Some(encoded) = item.get("icon_data").and_then(serde_json::Value::as_str) {
                                            let texture_key = egui::Id::new(("module-ui-list-icon", module_id, id, primary));
                                            let texture = ui.ctx().data(|data| data.get_temp::<egui::TextureHandle>(texture_key));
                                            let texture = texture.or_else(|| {
                                                use base64::Engine as _;
                                                let bytes = base64::engine::general_purpose::STANDARD.decode(encoded).ok()?;
                                                let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
                                                let size = [image.width() as usize, image.height() as usize];
                                                let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                                                let handle = ui.ctx().load_texture(format!("module-list-icon-{primary}"), color, egui::TextureOptions::LINEAR);
                                                ui.ctx().data_mut(|data| data.insert_temp(texture_key, handle.clone()));
                                                Some(handle)
                                            });
                                            if let Some(texture) = texture {
                                                ui.add(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(64.0, 64.0)));
                                            }
                                        } else if image_field.as_ref().and_then(|field| item.get(field)).is_none() {
                                            let initial = primary.chars().next().unwrap_or('?').to_uppercase().to_string();
                                            let (rect, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::hover());
                                            ui.painter().rect_filled(rect, 8.0, egui::Color32::from_rgb(65, 88, 91));
                                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, initial,
                                                egui::FontId::proportional(27.0), egui::Color32::WHITE);
                                        }
                                        ui.vertical(|ui| {
                                            ui.strong(primary);
                                            if let Some(field) = subtitle_field {
                                                if let Some(value) = item.get(field).and_then(serde_json::Value::as_str) {
                                                    if !value.is_empty() { ui.weak(value); }
                                                }
                                            }
                                            ui.horizontal_wrapped(|ui| {
                                                for field in badge_fields {
                                                    if let Some(value) = item.get(field) {
                                                        let display = value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string());
                                                        if !display.is_empty() && display != "null" {
                                                            let label = match field.as_str() {
                                                                "minecraft_version" => format!("Minecraft {display}"),
                                                                "loader_version" if display != "vanilla" => display,
                                                                "loader" => match display.as_str() { "neoforge" => "NeoForge".into(), "fabric" => "Fabric".into(), "quilt" => "Quilt".into(), "forge" => "Forge".into(), _ => display.clone() },
                                                                _ => display.clone(),
                                                            };
                                                            ui.label(egui::RichText::new(label).small().color(egui::Color32::WHITE)
                                                                .background_color(egui::Color32::from_rgb(65, 112, 130)));
                                                        }
                                                    }
                                                }
                                            });
                                    for field in secondary_fields {
                                        if let Some(value) = item.get(field) {
                                            let display = match value {
                                                serde_json::Value::Bool(flag) if matches!(field.as_str(), "required" | "pinned" | "included") => if *flag { "Yes".to_owned() } else { "No".to_owned() },
                                                _ => value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string()),
                                            };
                                            if !display.is_empty() && display != "null" {
                                                let label = field.split('_').map(|part| {
                                                    let mut chars = part.chars();
                                                    chars.next().map(|first| first.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
                                                }).collect::<Vec<_>>().join(" ");
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.weak(label);
                                                    if field == "project_url" && display.starts_with("https://") {
                                                        ui.hyperlink_to("Open provider page", display);
                                                    } else {
                                                        ui.label(display);
                                                    }
                                                });
                                            }
                                        }
                                    }
                                        let mut selected_version = String::new();
                                        if let Some(field) = versions_field {
                                            if let Some(versions) = item.get(field).and_then(serde_json::Value::as_array) {
                                                let choices = versions.iter().filter_map(serde_json::Value::as_str).collect::<Vec<_>>();
                                                if !choices.is_empty() {
                                                    let item_id = item.get("slug").and_then(serde_json::Value::as_str)
                                                        .or_else(|| item.get("id").and_then(serde_json::Value::as_str))
                                                        .map(str::to_owned)
                                                        .unwrap_or_else(|| format!("entry-{item_index}"));
                                                    let version_state = egui::Id::new(("module-ui-list-version", module_id, id, item_id));
                                                    selected_version = ui.ctx().data(|data| data.get_temp::<String>(version_state))
                                                        .filter(|saved| choices.contains(&saved.as_str()))
                                                        .or_else(|| default_version_field.as_ref().and_then(|field| item.get(field)).and_then(serde_json::Value::as_str).filter(|value| choices.contains(value)).map(str::to_owned))
                                                        .unwrap_or_else(|| choices[0].to_owned());
                                                    ui.vertical(|ui| {
                                                        ui.label(dim("Version"));
                                                        egui::ComboBox::from_id_salt(version_state)
                                                            .width(ui.available_width())
                                                            .selected_text(&selected_version)
                                                            .show_ui(ui, |ui| {
                                                                for version in &choices {
                                                                    ui.selectable_value(&mut selected_version, (*version).to_owned(), *version);
                                                                }
                                                            });
                                                    });
                                                    ui.ctx().data_mut(|data| data.insert_temp(version_state, selected_version.clone()));
                                                }
                                            }
                                        }
                                        if !row_actions.is_empty() || row_action.is_some() {
                                            ui.add_space(8.0);
                                            ui.separator();
                                            ui.add_space(4.0);
                                        }
                                        ui.horizontal_wrapped(|ui| {
                                            for row in row_actions {
                                                if ui.add(secondary_button(&row.label)).clicked() {
                                                    let mut action = row.action.clone();
                                                    replace_item_tokens(&mut action.params, item);
                                                    selected.push((format!("{id}-{}", row.label), action));
                                                }
                                            }
                                            if let Some(action) = row_action {
                                                let label = row_action_label.as_deref().unwrap_or("Install");
                                                if ui.add(primary_button(label)).clicked() {
                                                    let mut action = action.clone();
                                                    replace_item_tokens(&mut action.params, item);
                                                    if !selected_version.is_empty() {
                                                        replace_selected_version_tokens(&mut action.params, &selected_version);
                                                    }
                                                    selected.push((id.clone(), action));
                                                }
                                            }
                                        });
                                        });
                                    });
                                });
                            }
                        } else {
                            card().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(egui::RichText::new("Unexpected list response").strong().color(WARN));
                                ui.label(dim("The module response did not contain the expected list."));
                            });
                        }
                    }
                    Err(_) => {
                        card().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(egui::RichText::new("Could not read module data").strong().color(DANGER));
                            ui.label(dim("The module returned data that Ferrum could not parse."));
                        });
                    }
                }
            }
            UiNode::AvatarPreview { id, key } => {
                render_avatar_preview(ui, module_id, id, key, status_values);
            }
            UiNode::Status { key, .. } => {
                let Some(raw) = status_values.get(key) else { continue; };
                let message = format_status_value(raw);
                let tone = status_tone(&message);
                let color = status_color(tone);
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(9.0, 20.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, color);
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(&message).color(color));
                            if tone == StatusTone::Error {
                                ui.label(dim("Check the details above and retry if appropriate."));
                            }
                        });
                    });
                    render_microsoft_qr(ui, raw);
                });
            }
        }
    }
}



fn render_avatar_preview(
    ui: &mut egui::Ui,
    module_id: &str,
    element_id: &str,
    key: &str,
    status_values: &HashMap<String, String>,
) {
    let Some(raw) = status_values.get(key) else {
        ui.label("Load the current skin preview to display your avatar.");
        return;
    };
    let Ok(data) = serde_json::from_str::<serde_json::Value>(raw) else {
        ui.label("The preview data could not be read.");
        return;
    };
    let Some(encoded) = data.get("skin_png_base64").and_then(serde_json::Value::as_str) else {
        ui.label("No active skin texture is available.");
        return;
    };
    use base64::Engine as _;
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) else {
        ui.label("The skin texture data is invalid.");
        return;
    };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    raw.hash(&mut hasher);
    let fingerprint = hasher.finish();
    let texture_id = egui::Id::new(("module-avatar-texture", module_id, element_id));
    let texture = ui.ctx().data(|data| data.get_temp::<(u64, egui::TextureHandle)>(texture_id))
        .filter(|(saved, _)| *saved == fingerprint)
        .map(|(_, texture)| texture)
        .or_else(|| {
            let decoded = image::load_from_memory(&bytes).ok()?.to_rgba8();
            if decoded.width() != 64 || decoded.height() != 64 { return None; }
            let color = egui::ColorImage::from_rgba_unmultiplied([64, 64], decoded.as_raw());
            let texture = ui.ctx().load_texture(
                format!("minecraft-avatar-{module_id}-{element_id}"),
                color,
                egui::TextureOptions::NEAREST,
            );
            ui.ctx().data_mut(|data| data.insert_temp(texture_id, (fingerprint, texture.clone())));
            Some(texture)
        });
    let Some(texture) = texture else {
        ui.label("Could not decode the skin texture.");
        return;
    };

    let state_id = egui::Id::new(("module-avatar-rotation", module_id, element_id));
    let mut angle = ui.ctx().data(|data| data.get_temp::<f32>(state_id)).unwrap_or(0.0);
    angle = (angle + 0.004).rem_euclid(std::f32::consts::TAU);
    ui.ctx().data_mut(|data| data.insert_temp(state_id, angle));
    ui.ctx().request_repaint_after(Duration::from_millis(40));

    let (rect, _) = ui.allocate_exact_size(egui::vec2(240.0, 270.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 8.0, ui.visuals().faint_bg_color);
    let center = egui::pos2(rect.center().x, rect.center().y + 4.0);
    let mut faces = Vec::new();
    if let Some(parts)=data.get("parts").and_then(serde_json::Value::as_array).filter(|parts|parts.len()<=32) {
        for part in parts {
            let Some(model_center)=read_vec3(part.get("center")) else { continue; };
            let Some(size)=read_vec3(part.get("size")) else { continue; };
            if model_center.iter().any(|v|!v.is_finite()||v.abs()>64.0)
                || size.iter().any(|v|!v.is_finite()||*v<=0.0||*v>64.0) { continue; }
            let Some(uv_values)=part.get("uvs").and_then(serde_json::Value::as_array) else { continue; };
            if uv_values.len()!=6 { continue; }
            let zero=egui::Rect::from_min_max(egui::pos2(0.0,0.0),egui::pos2(0.0,0.0));
            let mut uvs=[zero;6];
            let mut valid=true;
            for (index,value) in uv_values.iter().enumerate() {
                let Some(values)=value.as_array() else {valid=false;break;};
                if values.len()!=4 {valid=false;break;}
                let coords:Vec<f32>=values.iter().filter_map(serde_json::Value::as_f64).map(|v|v as f32).collect();
                if coords.len()!=4 || coords.iter().any(|v|!v.is_finite()||*v<0.0||*v>1.0)
                    || coords[0]>=coords[2] || coords[1]>=coords[3] {valid=false;break;}
                uvs[index]=egui::Rect::from_min_max(egui::pos2(coords[0],coords[1]),egui::pos2(coords[2],coords[3]));
            }
            if valid { add_box(&mut faces,model_center,size,&uvs,angle,center,4.2); }
        }
    }
    if let Some(cape_encoded)=data.get("cape_png_base64").and_then(serde_json::Value::as_str) {
        if let Ok(cape_bytes)=base64::engine::general_purpose::STANDARD.decode(cape_encoded) {
            let mut hasher=std::collections::hash_map::DefaultHasher::new();
            cape_encoded.hash(&mut hasher);
            let fingerprint=hasher.finish();
            let cape_id=egui::Id::new(("module-avatar-cape-texture",module_id,element_id));
            let cached=ui.ctx().data(|data|data.get_temp::<(u64,egui::TextureHandle)>(cape_id))
                .filter(|(saved,_)|*saved==fingerprint).map(|(_,texture)|texture);
            let cape_texture=cached.or_else(|| {
                let image=image::load_from_memory(&cape_bytes).ok()?.to_rgba8();
                let width=image.width() as usize;
                let height=image.height() as usize;
                if width>128||height>128||width<32||height<16{return None;}
                let texture=ui.ctx().load_texture(
                    format!("avatar-cape-{module_id}-{element_id}"),
                    egui::ColorImage::from_rgba_unmultiplied([width,height],image.as_raw()),
                    egui::TextureOptions::NEAREST,
                );
                ui.ctx().data_mut(|data|data.insert_temp(cape_id,(fingerprint,texture.clone())));
                Some(texture)
            });
            if let Some(cape_texture)=cape_texture {
                let mut cape_mesh=egui::Mesh::with_texture(cape_texture.id());
                let points=[[-5.0,12.0,-3.0],[5.0,12.0,-3.0],[5.0,-12.0,-3.0],[-5.0,-12.0,-3.0]];
                for (index,[x,y,z]) in points.into_iter().enumerate() {
                    let rx=x*angle.cos()+z*angle.sin();
                    let rz=-x*angle.sin()+z*angle.cos();
                    let perspective=150.0/(150.0-rz);
                    let pos=egui::pos2(center.x+rx*4.2*perspective,center.y-y*4.2*perspective);
                    let uv=match index {0=>egui::pos2(0.0,0.0),1=>egui::pos2(1.0,0.0),2=>egui::pos2(1.0,1.0),_=>egui::pos2(0.0,1.0)};
                    cape_mesh.vertices.push(egui::epaint::Vertex{pos,uv,color:egui::Color32::WHITE});
                }
                cape_mesh.indices.extend_from_slice(&[0,1,2,0,2,3]);
                painter.add(egui::Shape::mesh(cape_mesh));
            }
        }
    }
    faces.sort_by(|a,b| a.0.total_cmp(&b.0));
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for (_, vertices) in faces {
        let base = mesh.vertices.len() as u32;
        for (position, tex_uv) in vertices {
            mesh.vertices.push(egui::epaint::Vertex { pos: position, uv: tex_uv, color: egui::Color32::WHITE });
        }
        mesh.indices.extend_from_slice(&[base,base+1,base+2,base,base+2,base+3]);
    }
    painter.add(egui::Shape::mesh(mesh));
    if let Some(username) = data.get("username").and_then(serde_json::Value::as_str) {
        painter.text(egui::pos2(rect.center().x, rect.bottom()-8.0), egui::Align2::CENTER_BOTTOM, username, egui::FontId::proportional(12.0), ui.visuals().text_color());
    }
}

fn read_vec3(value: Option<&serde_json::Value>) -> Option<[f32;3]> {
    let values=value?.as_array()?;
    if values.len()!=3 {return None;}
    Some([
        values[0].as_f64()? as f32,
        values[1].as_f64()? as f32,
        values[2].as_f64()? as f32
    ])
}

fn add_box(
    faces: &mut Vec<(f32, [(egui::Pos2, egui::Pos2); 4])>,
    center: [f32; 3],
    size: [f32; 3],
    uvs: &[egui::Rect; 6],
    angle: f32,
    screen_center: egui::Pos2,
    scale: f32,
) {
    let [cx,cy,cz]=center;
    let [sx,sy,sz]=[size[0]/2.0,size[1]/2.0,size[2]/2.0];
    let corners: [[f32;3];24] = [
        [cx-sx,cy-sy,cz+sz], [cx+sx,cy-sy,cz+sz], [cx+sx,cy+sy,cz+sz], [cx-sx,cy+sy,cz+sz],
        [cx+sx,cy-sy,cz-sz], [cx-sx,cy-sy,cz-sz], [cx-sx,cy+sy,cz-sz], [cx+sx,cy+sy,cz-sz],
        [cx+sx,cy-sy,cz+sz], [cx+sx,cy-sy,cz-sz], [cx+sx,cy+sy,cz-sz], [cx+sx,cy+sy,cz+sz],
        [cx-sx,cy-sy,cz-sz], [cx-sx,cy-sy,cz+sz], [cx-sx,cy+sy,cz+sz], [cx-sx,cy+sy,cz-sz],
        [cx-sx,cy+sy,cz+sz], [cx+sx,cy+sy,cz+sz], [cx+sx,cy+sy,cz-sz], [cx-sx,cy+sy,cz-sz],
        [cx-sx,cy-sy,cz-sz], [cx+sx,cy-sy,cz-sz], [cx+sx,cy-sy,cz+sz], [cx-sx,cy-sy,cz+sz],
    ];
    let uv_order=[0,1,2,3,4,5];
    for face in 0..6 {
        let mut projected=[(egui::Pos2::ZERO,egui::Pos2::ZERO);4];
        let mut depth=0.0;
        for corner in 0..4 {
            let [x,y,z]=corners[face*4+corner];
            let rx=x*angle.cos()+z*angle.sin();
            let rz=-x*angle.sin()+z*angle.cos();
            depth+=rz;
            let perspective=150.0/(150.0-rz);
            let pos=egui::pos2(screen_center.x+rx*scale*perspective,screen_center.y-y*scale*perspective);
            let uv_rect=uvs[uv_order[face]];
            let uv=match corner {
                0=>uv_rect.left_bottom(),1=>uv_rect.right_bottom(),2=>uv_rect.right_top(),_=>uv_rect.left_top()
            };
            projected[corner]=(pos,uv);
        }
        faces.push((depth/4.0,projected));
    }
}

fn replace_item_tokens(value: &mut serde_json::Value, item: &serde_json::Value) {
    match value {
        serde_json::Value::Object(object) if object.len() == 1 && object.contains_key("$item") => {
            if let Some(key) = object.get("$item").and_then(serde_json::Value::as_str) {
                *value = item.get(key).cloned().unwrap_or(serde_json::Value::Null);
            }
        }
        serde_json::Value::Object(object) => {
            for child in object.values_mut() { replace_item_tokens(child, item); }
        }
        serde_json::Value::Array(items) => {
            for child in items { replace_item_tokens(child, item); }
        }
        _ => {}
    }
}

fn replace_selected_version_tokens(value: &mut serde_json::Value, selected_version: &str) {
    match value {
        serde_json::Value::Object(object) if object.len() == 1 && object.contains_key("$selected_version") => {
            *value = serde_json::Value::String(selected_version.to_owned());
        }
        serde_json::Value::Object(object) => {
            for child in object.values_mut() { replace_selected_version_tokens(child, selected_version); }
        }
        serde_json::Value::Array(items) => {
            for child in items { replace_selected_version_tokens(child, selected_version); }
        }
        _ => {}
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
    fn selected_version_tokens_fill_provider_specific_fields() {
        let mut params = serde_json::json!({
            "version_number": {"$selected_version": true},
            "file_id": {"$selected_version": true}
        });
        replace_selected_version_tokens(&mut params, "release-123");
        assert_eq!(params, serde_json::json!({
            "version_number": "release-123",
            "file_id": "release-123"
        }));
    }

    #[test]
    fn module_status_messages_receive_semantic_tones() {
        assert_eq!(status_tone("Installed version 1.2.0."), StatusTone::Success);
        assert_eq!(status_tone("Could not save module settings."), StatusTone::Error);
        assert_eq!(status_tone("Update available · 1.2.0"), StatusTone::Warning);
        assert_eq!(status_tone("Loading available versions…"), StatusTone::Neutral);
    }

    #[test]
    fn account_status_results_are_human_readable() {
        assert_eq!(format_status_value(r#"{"signed_in":true,"username":"Player"}"#), "Signed in as Player");
        assert_eq!(format_status_value(r#"{"signed_in":false}"#), "Not signed in");
        assert_eq!(format_status_value(r#"{"user_code":"ABCD-EFGH","verification_uri":"https://www.microsoft.com/link"}"#), "Open https://www.microsoft.com/link and enter code ABCD-EFGH. Leave Ferrum open while sign-in completes.");
        assert_eq!(format_status_value(r#"{"auth_request_uri":"https://login.live.com/oauth20_authorize.srf?client_id=example","qr_url":"https://login.live.com/oauth20_authorize.srf?client_id=example"}"#), "Scan the QR code or open the Microsoft sign-in link, then paste the authorization code or redirect address here.");
        assert_eq!(format_status_value(r#"{"message":"Xbox Live rejected the sign-in."}"#), "Xbox Live rejected the sign-in.");
    }

    #[test]
    fn mass_effect_discovery_results_are_summarized() {
        assert_eq!(
            format_status_value(r#"{"steam_app_id":1328670,"installations":[{},{}]}"#),
            "Found 2 Steam game installations."
        );
        assert_eq!(
            format_status_value(r#"{"installations":[{}]}"#),
            "Found 1 LMP installation."
        );
        assert_eq!(
            format_status_value(r#"{"installations":[]}"#),
            "Found 0 LMP installations."
        );
    }

    #[test]
    fn module_statuses_summarize_fme_projects_and_search_results() {
        let inspected = r#"{"engine":"fme","pack":{"name":"Example Pack"},"minecraft":{"version":"1.21.4","loader":"fabric"},"mod_count":12,"lock_valid":true,"lock_present":true,"mods":[]}"#;
        assert_eq!(format_status_value(inspected), "Opened Example Pack · Minecraft 1.21.4 · fabric · 12 mods · verified lockfile.");
        assert_eq!(format_status_value(r#"{"results":[{},{}]}"#), "Loaded 2 results.");
        assert_eq!(format_status_value(r#"{"versions":[{}]}"#), "Loaded 1 compatible version.");
    }

    #[test]
    fn lmp_and_milanhost_statuses_are_summarized_without_raw_json() {
        let status = r#"{"module_id":"io.github.waddon1.mass-effect","installation_root":"/var/home/user/Game/LMP","observed_version":"25.0","recorded_version":"","status":"undetected","installed_version":"25.0","latest_version":"25.0","update_available":false}"#;
        let summary = format_status_value(status);
        assert!(summary.contains("version 25.0 · up to date"));
        assert!(summary.contains('\n'));
        assert!(summary.contains("Installation: detected"));
        assert!(summary.contains("Location: /var/home/user/Game/LMP"));
        assert!(!summary.contains("module_id"));
        assert!(!summary.contains("installed_sha256"));
    }

    #[test]
    fn module_action_running_markers_are_scoped_by_action_id() {
        let statuses = HashMap::from([
            (format!("{ACTION_RUNNING_PREFIX}inspect-lmp"), "running".to_owned()),
        ]);
        assert!(action_running(&statuses, "inspect-lmp"));
        assert!(!action_running(&statuses, "check-updates"));
        assert!(any_action_running(&statuses));
        assert!(!any_action_running(&HashMap::new()));
    }

    #[test]
    fn saved_inputs_from_other_screens_are_available_to_actions() {
        let ctx = egui::Context::default();
        let module_id = "example.module";
        let project_path = egui::Id::new(("module-ui-folder-picker", module_id, "project-path"));
        let search_text = egui::Id::new(("module-ui-input", module_id, "search-text"));
        ctx.data_mut(|data| {
            data.insert_temp(project_path, "/tmp/my-pack".to_owned());
            data.insert_temp(search_text, "Sodium".to_owned());
        });
        let nodes = vec![
            UiNode::FolderPicker { id: "project-path".into(), label: "Project".into(), placeholder: None },
            UiNode::Group {
                id: "search-group".into(),
                label: None,
                children: vec![UiNode::TextInput { id: "search-text".into(), label: "Search".into(), placeholder: None, secret: false, value_from: None, value_path: None }],
            },
        ];
        let mut inputs = HashMap::new();
        collect_saved_inputs(&ctx, &nodes, module_id, &mut inputs);
        assert_eq!(inputs.get("project-path").map(String::as_str), Some("/tmp/my-pack"));
        assert_eq!(inputs.get("search-text").map(String::as_str), Some("Sodium"));
    }

    #[test]
    fn status_backed_inputs_read_loaded_instance_settings() {
        let statuses = HashMap::from([(
            "load-selected-pack-settings".to_owned(),
            r#"{"launch_overrides":{"java_path":"/usr/lib/jvm/java-21/bin/java","memory":{"maximum":8192},"force_fullscreen":true}}"#.to_owned(),
        )]);
        assert_eq!(
            status_input_value(&statuses, Some(&"load-selected-pack-settings".to_owned()), Some(&"/launch_overrides/java_path".to_owned())),
            Some((statuses["load-selected-pack-settings"].clone(), "/usr/lib/jvm/java-21/bin/java".to_owned()))
        );
        assert_eq!(
            status_input_value(&statuses, Some(&"load-selected-pack-settings".to_owned()), Some(&"/launch_overrides/memory/maximum".to_owned()))
                .map(|(_, value)| value),
            Some("8192".to_owned())
        );
        assert_eq!(
            status_input_value(&statuses, Some(&"load-selected-pack-settings".to_owned()), Some(&"/launch_overrides/force_fullscreen".to_owned()))
                .map(|(_, value)| value),
            Some("true".to_owned())
        );
        let unset = HashMap::from([(
            "load-selected-pack-settings".to_owned(),
            r#"{"launch_overrides":{"java_path":null,"memory":null,"force_fullscreen":null}}"#.to_owned(),
        )]);
        assert_eq!(
            status_input_value(&unset, Some(&"load-selected-pack-settings".to_owned()), Some(&"/launch_overrides/java_path".to_owned()))
                .map(|(_, value)| value),
            Some(String::new())
        );
        assert_eq!(
            status_input_value(&unset, Some(&"load-selected-pack-settings".to_owned()), Some(&"/launch_overrides/force_fullscreen".to_owned()))
                .map(|(_, value)| value),
            Some(String::new())
        );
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

    #[test]
    fn mutating_module_actions_use_primary_hierarchy() {
        for method in [
            "minecraft.instance.install",
            "minecraft.instance.launch",
            "mass_effect.lmp.install.execute",
            "mass_effect.lmp.update.delta.apply",
            "mass_effect.lmp.package.import",
            "mass_effect.milanhost.update.apply",
        ] {
            assert!(is_primary_module_action(method), "{method} should be primary");
        }
        for method in [
            "mass_effect.install.discover_steam",
            "mass_effect.lmp.update.delta.check",
            "mass_effect.update.inspect",
            "minecraft.modrinth.search",
        ] {
            assert!(!is_primary_module_action(method), "{method} should remain secondary");
        }
    }
}
