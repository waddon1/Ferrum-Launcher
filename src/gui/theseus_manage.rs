//! Settings and management window for one installed modpack.

use super::theme::{DANGER, accent, danger, dialog_frame, dim, primary, responsive_dialog_min_width};
use super::App;
use crate::module_system::minecraft_client::{self as client, TheseusModpackInstance};
use eframe::egui;
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, channel};

pub(super) struct ManageState {
    instance: TheseusModpackInstance,
    name: String,
    memory: String,
    java: String,
    fullscreen: Option<bool>,
    loaded: bool,
    confirm_delete: bool,
    message: Option<Result<String, String>>,
    pending: Option<Receiver<Result<Done, String>>>,
}

enum Done {
    Loaded(Value),
    Folder(String),
    Changed(&'static str),
    Deleted,
}

impl ManageState {
    fn run<F>(&mut self, app_handle: tokio::runtime::Handle, ctx: egui::Context, work: F)
    where F: std::future::Future<Output = anyhow::Result<Done>> + Send + 'static {
        let (send, receive) = channel();
        self.pending = Some(receive);
        self.message = None;
        std::thread::spawn(move || {
            let _ = send.send(app_handle.block_on(work).map_err(|error| format!("{error:#}")));
            ctx.request_repaint();
        });
    }
}

/// Explicit nulls reset a value to the default; Theseus keeps omitted fields.
fn settings_patch(memory: &str, java: &str, fullscreen: Option<bool>) -> Result<Value, String> {
    let memory = match memory.trim() {
        "" => Value::Null,
        text => match text.parse::<u32>() {
            Ok(value) if (512..=65536).contains(&value) => json!({ "maximum": value }),
            _ => return Err("Memory must be a number from 512 to 65536 MiB.".into()),
        },
    };
    let java = match java.trim() { "" => Value::Null, path => json!(path) };
    Ok(json!({ "launch_overrides": { "memory": memory, "java_path": java, "force_fullscreen": fullscreen } }))
}

impl App {
    pub(super) fn open_theseus_manage(&mut self, instance: TheseusModpackInstance) {
        self.theseus_manage = Some(ManageState {
            name: instance.name.clone(), instance, memory: String::new(), java: String::new(),
            fullscreen: None, loaded: false, confirm_delete: false, message: None, pending: None,
        });
    }

    pub(super) fn theseus_manage_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.theseus_manage.take() else { return };
        let handle = self.handle.clone();
        let id = state.instance.id.clone();
        let mut open = true;
        let mut reload_library = false;

        if let Some(result) = state.pending.as_ref().and_then(|receiver| receiver.try_recv().ok()) {
            state.pending = None;
            match result {
                Ok(Done::Loaded(settings)) => {
                    let launch = &settings["launch_overrides"];
                    state.memory = launch["memory"]["maximum"].as_u64().map(|v| v.to_string()).unwrap_or_default();
                    state.java = launch["java_path"].as_str().unwrap_or_default().to_owned();
                    state.fullscreen = launch["force_fullscreen"].as_bool();
                    state.loaded = true;
                }
                Ok(Done::Folder(path)) => super::open_url(&path),
                Ok(Done::Changed(message)) => {
                    state.message = Some(Ok(message.into()));
                    reload_library = true;
                }
                Ok(Done::Deleted) => {
                    open = false;
                    reload_library = true;
                }
                Err(error) => state.message = Some(Err(error)),
            }
        }
        if !state.loaded && state.pending.is_none() && state.message.is_none() {
            let id = id.clone();
            state.run(handle.clone(), ctx.clone(), async move {
                client::manage_theseus_instance(&crate::util::root(), "settings.get", json!({ "instance_id": id }))
                    .await.map(Done::Loaded)
            });
        }

        let idle = state.pending.is_none();
        let editable = idle && !self.playing;
        egui::Window::new(format!("{} — Modpack settings", state.instance.name))
            .id(egui::Id::new("theseus-manage"))
            .frame(dialog_frame())
            .open(&mut open).collapsible(false).resizable(true)
            .default_size([560.0, 520.0])
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(responsive_dialog_min_width(ui.ctx(), 520.0));
                if !idle { ui.spinner(); }
                match &state.message {
                    Some(Ok(text)) => { ui.colored_label(accent(), text); }
                    Some(Err(text)) => { ui.colored_label(DANGER, text); }
                    None => {}
                }
                if self.playing { ui.label(dim("Close the game to change this modpack.")); }

                ui.strong("Java and window");
                egui::Grid::new("theseus-settings").num_columns(2).show(ui, |ui| {
                    ui.label("Maximum memory (MiB)");
                    ui.add(egui::TextEdit::singleline(&mut state.memory).hint_text("Default"));
                    ui.end_row();
                    ui.label("Java path");
                    ui.add(egui::TextEdit::singleline(&mut state.java).hint_text("Automatic"));
                    ui.end_row();
                    ui.label("Fullscreen");
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut state.fullscreen, None, "Default");
                        ui.selectable_value(&mut state.fullscreen, Some(true), "On");
                        ui.selectable_value(&mut state.fullscreen, Some(false), "Off");
                    });
                    ui.end_row();
                });
                if ui.add_enabled(editable && state.loaded, primary("Save settings")).clicked() {
                    match settings_patch(&state.memory, &state.java, state.fullscreen) {
                        Ok(patch) => {
                            let id = id.clone();
                            state.run(handle.clone(), ctx.clone(), async move {
                                client::manage_theseus_instance(&crate::util::root(), "settings.update",
                                    json!({ "instance_id": id, "patch": patch })).await?;
                                Ok(Done::Changed("Settings saved."))
                            });
                        }
                        Err(error) => state.message = Some(Err(error)),
                    }
                }

                ui.separator();
                ui.strong("Manage");
                ui.add(egui::TextEdit::singleline(&mut state.name).hint_text("Name"));
                ui.horizontal(|ui| {
                    let named = !state.name.trim().is_empty();
                    if ui.add_enabled(editable && named, egui::Button::new("Rename")).clicked() {
                        let (id, name) = (id.clone(), state.name.trim().to_owned());
                        state.run(handle.clone(), ctx.clone(), async move {
                            client::manage_theseus_instance(&crate::util::root(), "rename",
                                json!({ "instance_id": id, "name": name })).await?;
                            Ok(Done::Changed("Renamed."))
                        });
                    }
                    if ui.add_enabled(editable, egui::Button::new("Duplicate")).clicked() {
                        let id = id.clone();
                        let name = if state.name.trim() == state.instance.name { format!("{} copy", state.instance.name) }
                            else { state.name.trim().to_owned() };
                        state.run(handle.clone(), ctx.clone(), async move {
                            let root = crate::util::root();
                            let job = client::manage_theseus_instance(&root, "duplicate",
                                json!({ "instance_id": id, "name": name })).await?;
                            client::wait_for_theseus_job(&root, &job).await?;
                            Ok(Done::Changed("Duplicated."))
                        });
                    }
                    if ui.add_enabled(idle, egui::Button::new("Open folder")).clicked() {
                        let id = id.clone();
                        state.run(handle.clone(), ctx.clone(), async move {
                            let value = client::manage_theseus_instance(&crate::util::root(), "path",
                                json!({ "instance_id": id })).await?;
                            Ok(Done::Folder(value["path"].as_str().unwrap_or_default().to_owned()))
                        });
                    }
                    if self.playing && ui.add_enabled(idle, danger("Stop game")).clicked() {
                        let id = id.clone();
                        state.run(handle.clone(), ctx.clone(), async move {
                            client::manage_theseus_instance(&crate::util::root(), "stop",
                                json!({ "instance_id": id })).await?;
                            Ok(Done::Changed("Game stopped."))
                        });
                    }
                });
                ui.separator();
                if state.confirm_delete {
                    ui.colored_label(DANGER, "This permanently deletes the modpack and its worlds.");
                    ui.horizontal(|ui| {
                        if ui.add_enabled(editable, danger("Delete permanently")).clicked() {
                            let id = id.clone();
                            state.run(handle.clone(), ctx.clone(), async move {
                                client::manage_theseus_instance(&crate::util::root(), "remove",
                                    json!({ "instance_id": id })).await?;
                                Ok(Done::Deleted)
                            });
                        }
                        if ui.button("Cancel").clicked() { state.confirm_delete = false; }
                    });
                } else if ui.add_enabled(editable, danger("Delete modpack…")).clicked() {
                    state.confirm_delete = true;
                }
            });

        if reload_library { self.refresh_theseus_instances(); }
        // Stay open while a request is in flight so its result is not lost.
        if open || state.pending.is_some() { self.theseus_manage = Some(state); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_fields_reset_and_bad_memory_is_rejected() {
        let patch = settings_patch("", " ", None).unwrap();
        assert!(patch["launch_overrides"]["memory"].is_null());
        assert!(patch["launch_overrides"]["java_path"].is_null());
        assert_eq!(settings_patch("4096", "", Some(true)).unwrap()["launch_overrides"]["memory"]["maximum"], 4096);
        assert!(settings_patch("lots", "", None).is_err());
    }
}
