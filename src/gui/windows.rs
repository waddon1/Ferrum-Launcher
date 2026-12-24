//! The per-modpack Mods window and Settings window, and the state behind them.

use super::*;

#[derive(PartialEq, Clone, Copy)]
pub(super) enum ModsTab {
    Installed,
    Add,
}

/// State of the per-modpack Mods window.
pub(super) struct ModsState {
    pub(super) inst: Instance,
    pub(super) tab: ModsTab,
    pub(super) entries: Vec<ModEntry>,
    pub(super) loading: bool,
    pub(super) filter: String,
    pub(super) query: String,
    pub(super) results: Vec<ModHit>,
    pub(super) searched: bool,
    pub(super) searching: bool,
    pub(super) working: bool,
    pub(super) message: Option<(bool, String)>,
    pub(super) confirm_remove: Option<String>,
}


/// State for managing mods in a Theseus-owned Minecraft instance.
pub(super) struct TheseusModsState {
    pub(super) instance: crate::module_system::minecraft_client::TheseusModpackInstance,
    pub(super) entries: Vec<crate::module_system::minecraft_client::TheseusModEntry>,
    pub(super) loading: bool,
    pub(super) working: bool,
    pub(super) filter: String,
    pub(super) message: Option<(bool, String)>,
    pub(super) confirm_remove: Option<String>,
    pub(super) add_query: String,
    pub(super) add_results: Vec<crate::mods::ModHit>,
    pub(super) versions: HashMap<String, Vec<(String, String, String)>>,
    pub(super) selected_versions: HashMap<String, String>,
    pub(super) loading_versions: HashSet<String>,
    pub(super) searching: bool,
    pub(super) previewing: bool,
    pub(super) preview: Option<(String, String, serde_json::Value)>,
    pub(super) installing: bool,
}

enum TheseusModAction {
    Toggle(String, bool),
    Remove(String),
    Search(String),
    LoadVersions(String),
    Preview(String, String),
    Install(String, String, serde_json::Value),
}

fn theseus_preview_item_summary(item: &serde_json::Value) -> String {
    let name = item.pointer("/project/title").and_then(serde_json::Value::as_str)
        .or_else(|| item.get("title").and_then(serde_json::Value::as_str))
        .or_else(|| item.get("name").and_then(serde_json::Value::as_str))
        .or_else(|| item.get("project_id").and_then(serde_json::Value::as_str))
        .or_else(|| item.get("slug").and_then(serde_json::Value::as_str))
        .unwrap_or("Unidentified project");
    let version = item.get("version_number").and_then(serde_json::Value::as_str)
        .or_else(|| item.pointer("/version/version_number").and_then(serde_json::Value::as_str))
        .or_else(|| item.get("version_id").and_then(serde_json::Value::as_str));
    let file = item.get("file_name").and_then(serde_json::Value::as_str);
    let mut details = vec![name.to_owned()];
    if let Some(version) = version { details.push(format!("v{version}")); }
    if let Some(file) = file { details.push(file.to_owned()); }
    details.join(" · ")
}

pub(super) enum ModAction {
    Toggle(String, bool),
    Remove(String),
    EnableAll,
    Search,
    Add(String, String),
    OpenFolder,
    OpenPage(String),
}



pub(super) struct InstanceDialog {
    pub(super) source: Instance,
    pub(super) name: String,
    pub(super) duplicate: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ContentKind {
    ResourcePacks,
    ShaderPacks,
}

impl ContentKind {
    fn folder(self) -> &'static str {
        match self { Self::ResourcePacks => "resourcepacks", Self::ShaderPacks => "shaderpacks" }
    }
    fn api_kind(self) -> &'static str {
        match self { Self::ResourcePacks => "resourcepack", Self::ShaderPacks => "shader" }
    }
    fn label(self) -> &'static str {
        match self { Self::ResourcePacks => "Resource packs", Self::ShaderPacks => "Shader packs" }
    }
}

pub(super) struct ContentState {
    pub(super) inst: Instance,
    pub(super) kind: ContentKind,
    pub(super) entries: Vec<(String, bool)>,
    pub(super) query: String,
    pub(super) results: Vec<crate::modrinth::ContentHit>,
    pub(super) searching: bool,
    pub(super) working: bool,
    pub(super) message: Option<(bool, String)>,
    pub(super) confirm_remove: Option<String>,
}

pub(super) fn content_entries_for_ui(inst: &Instance, kind: ContentKind) -> Vec<(String, bool)> {
    let dir = inst.game_dir().join(kind.folder());
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new(); };
    let mut entries: Vec<(String, bool)> = read.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let enabled = if let Some(base) = name.strip_suffix(".disabled") {
                if !base.to_ascii_lowercase().ends_with(".zip") { return None; }
                false
            } else if name.to_ascii_lowercase().ends_with(".zip") {
                true
            } else { return None; };
            Some((name, enabled))
        }).collect();
    entries.sort_by_key(|(name, _)| name.to_lowercase());
    entries
}

/// State of the per-modpack settings window.
pub(super) struct EditState {
    pub(super) name: String,
    pub(super) java_path: String,
    pub(super) override_max: bool,
    pub(super) max_mb: u32,
    pub(super) override_min: bool,
    pub(super) min_mb: u32,
    pub(super) jvm_args: String,
    pub(super) game_args: String,
    pub(super) javas: Vec<(String, String)>,
}

impl EditState {
    pub(super) fn new(i: &Instance, default_gb: u32) -> Self {
        let l = &i.launch;
        Self {
            name: i.name.clone(),
            java_path: l.java_path.clone(),
            override_max: l.memory_mb.is_some(),
            max_mb: l.memory_mb.unwrap_or(default_gb * 1024),
            override_min: l.min_memory_mb.is_some(),
            min_mb: l.min_memory_mb.unwrap_or(1024),
            jvm_args: l.jvm_args.clone(),
            game_args: l.game_args.clone(),
            javas: crate::java::detect()
                .into_iter()
                .map(|(label, p)| (label, p.display().to_string()))
                .collect(),
        }
    }

    pub(super) fn to_settings(&self) -> LaunchSettings {
        LaunchSettings {
            java_path: self.java_path.trim().to_string(),
            memory_mb: self.override_max.then_some(self.max_mb),
            min_memory_mb: self.override_min.then_some(self.min_mb),
            jvm_args: self.jvm_args.trim().to_string(),
            game_args: self.game_args.trim().to_string(),
        }
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        let path = self.java_path.trim();
        if !path.is_empty() && !std::path::Path::new(path).is_file() {
            return Err("That Java path doesn't exist.".into());
        }
        crate::args::split_args(&self.jvm_args).map_err(|e| format!("JVM arguments: {e}"))?;
        crate::args::split_args(&self.game_args).map_err(|e| format!("Game arguments: {e}"))?;
        if self.override_max && self.override_min && self.min_mb > self.max_mb {
            return Err("The initial heap can't be larger than the max heap.".into());
        }
        Ok(())
    }
}

impl App {

    pub(super) fn open_theseus_mods(&mut self, instance: crate::module_system::minecraft_client::TheseusModpackInstance) {
        self.theseus_mods = Some(TheseusModsState {
            instance,
            entries: Vec::new(),
            loading: false,
            working: false,
            filter: String::new(),
            message: None,
            confirm_remove: None,
            add_query: String::new(),
            add_results: Vec::new(),
            versions: HashMap::new(),
            selected_versions: HashMap::new(),
            loading_versions: HashSet::new(),
            searching: false,
            previewing: false,
            preview: None,
            installing: false,
        });
        self.reload_theseus_mods();
    }

    pub(super) fn reload_theseus_mods(&mut self) {
        let Some(state) = self.theseus_mods.as_mut() else { return };
        if state.loading || state.working { return; }
        state.loading = true;
        let instance_id = state.instance.id.clone();
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let result = handle.block_on(
                crate::module_system::minecraft_client::list_theseus_mods(
                    &crate::util::root(), &instance_id
                )
            ).map_err(|error| format!("{error:#}"))
             .and_then(|entries| entries.ok_or_else(|| "Minecraft module is unavailable or its permissions are not approved.".into()));
            events::emit(Event::TheseusModsLoaded { instance_id, result });
        });
    }

    pub(super) fn theseus_mods_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.theseus_mods.take() else { return };
        let mut open = true;
        let mut action: Option<TheseusModAction> = None;
        let mut reload_requested = false;
        let mut clear_preview = false;
        let playing = self.playing;
        let instance_id = state.instance.id.clone();
        egui::Window::new(format!("{} — Manage mods", state.instance.name))
            .frame(dialog_frame())
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([760.0, 580.0])
            .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(dim(&format!("{} · Minecraft {} · {}", state.instance.pack_name,
                        state.instance.minecraft_version, pretty_loader(&state.instance.loader))));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add_enabled(!state.loading && !state.working, egui::Button::new("Reload")).clicked() {
                            reload_requested = true;
                        }
                    });
                });
                if playing {
                    ui.label(RichText::new("The game is running. Close it before changing mods.").color(WARN));
                }
                if let Some((ok, message)) = &state.message {
                    ui.label(RichText::new(message).color(if *ok { accent() } else { DANGER }));
                }
                ui.collapsing("Add a Modrinth mod", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut state.add_query)
                            .hint_text("Search compatible mods...")
                            .desired_width((ui.available_width() - 100.0).max(120.0)));
                        if ui.add_enabled(!playing && !state.searching && !state.previewing && !state.installing,
                            egui::Button::new("Search")).clicked() {
                            action = Some(TheseusModAction::Search(state.add_query.clone()));
                        }
                        if state.searching || state.previewing || state.installing { ui.add(egui::Spinner::new()); }
                    });
                    for hit in &state.add_results {
                        ui.group(|ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&hit.title).strong());
                                ui.label(dim(&format!("{} downloads", hit.downloads)));
                            });
                            ui.label(dim(&hit.description));
                            ui.horizontal_wrapped(|ui| {
                                let versions = state.versions.get(&hit.project_id);
                                if let Some(versions) = versions {
                                    let selected = state.selected_versions.entry(hit.project_id.clone())
                                        .or_insert_with(|| versions.first().map(|v| v.0.clone()).unwrap_or_default());
                                    let selected_label = versions.iter().find(|v| v.0 == *selected)
                                        .map(|v| format!("{} · {}", v.1, v.2))
                                        .unwrap_or_else(|| "Select version".into());
                                    let mut version_changed = false;
                                    egui::ComboBox::from_id_salt(("theseus-mod-version", &hit.project_id))
                                        .selected_text(selected_label)
                                        .show_ui(ui, |ui| {
                                            for (id, number, channel) in versions {
                                                version_changed |= ui.selectable_value(
                                                    selected, id.clone(), format!("{number} · {channel}")
                                                ).changed();
                                            }
                                        });
                                    if version_changed {
                                        state.preview = None;
                                    }
                                } else if state.loading_versions.contains(&hit.project_id) {
                                    ui.add(egui::Spinner::new());
                                    ui.label(dim("Loading compatible versions…"));
                                } else if ui.add_enabled(!playing && !state.previewing && !state.installing,
                                    egui::Button::new("Load versions")).clicked() {
                                    action = Some(TheseusModAction::LoadVersions(hit.project_id.clone()));
                                }
                                let selected_version = state.selected_versions.get(&hit.project_id).cloned();
                                if ui.add_enabled(!playing && !state.previewing && !state.installing
                                    && selected_version.is_some(), primary("Review selected version")).clicked()
                                    && let Some(version_id) = selected_version {
                                    action = Some(TheseusModAction::Preview(hit.project_id.clone(), version_id));
                                }
                            });
                        });
                    }
                    if let Some((project_id, version_id, plan)) = &state.preview {
                        ui.separator();
                        ui.label(RichText::new("Dependency review").strong());
                        ui.label(dim(&format!("Project {project_id} · version {version_id}")));
                        let primary = plan.get("primary")
                            .map(theseus_preview_item_summary)
                            .unwrap_or_else(|| "Unavailable".into());
                        ui.label(format!("Selected mod: {primary}"));
                        let dependencies = plan.get("dependencies").and_then(serde_json::Value::as_array)
                            .map_or(0, Vec::len);
                        let skipped = plan.get("skipped").and_then(serde_json::Value::as_array)
                            .map_or(0, Vec::len);
                        ui.label(format!("Resolved dependencies: {dependencies} · Skipped/conflicting items: {skipped}"));
                        if let Some(items) = plan.get("dependencies").and_then(serde_json::Value::as_array) {
                            if items.is_empty() {
                                ui.label(dim("No additional required dependencies."));
                            } else {
                                for item in items {
                                    ui.label(dim(&format!("+ {}", theseus_preview_item_summary(item))));
                                }
                            }
                        }
                        if let Some(items) = plan.get("skipped").and_then(serde_json::Value::as_array) {
                            for item in items {
                                let reason = item.get("reason").and_then(serde_json::Value::as_str)
                                    .map(str::to_owned)
                                    .or_else(|| item.get("reason").map(serde_json::Value::to_string))
                                    .unwrap_or_else(|| "No reason supplied".into());
                                ui.label(RichText::new(format!("Skipped: {} — {reason}",
                                    theseus_preview_item_summary(item))).color(WARN));
                            }
                        }
                        ui.horizontal_wrapped(|ui| {
                            if ui.add_enabled(!playing && !state.installing && !state.previewing,
                                egui::Button::new("Install reviewed mod and dependencies")).clicked() {
                                action = Some(TheseusModAction::Install(project_id.clone(), version_id.clone(),
                                    serde_json::json!({"project_id":project_id,"version_id":version_id,"content_type":"mod",
                                        "selected":{"game_versions":[state.instance.minecraft_version],"loaders":
                                            if state.instance.loader == "quilt" { vec!["quilt", "fabric"] } else { vec![state.instance.loader.as_str()] }}})));
                            }
                            if ui.button("Clear review").clicked() { clear_preview = true; }
                        });
                        ui.label(dim("Nothing is installed until you approve the reviewed plan. Installation is checked against the Theseus inventory."));
                    }
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut state.filter)
                        .hint_text("Filter installed mods...")
                        .desired_width((ui.available_width() - 100.0).max(120.0)));
                    ui.label(dim(&format!("{} mods", state.entries.len())));
                    if state.loading || state.working { ui.add(egui::Spinner::new()); }
                });
                ui.separator();
                if state.loading && state.entries.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(28.0);
                        ui.add(egui::Spinner::new());
                        ui.label(dim("Loading installed mods from Theseus..."));
                    });
                } else if state.entries.is_empty() {
                    ui.label(dim("No managed mods are installed in this modpack."));
                } else {
                    let filter = state.filter.to_lowercase();
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        for entry in &state.entries {
                            if !filter.is_empty() && !entry.title.to_lowercase().contains(&filter)
                                && !entry.file_name.to_lowercase().contains(&filter) {
                                continue;
                            }
                            egui::Frame::NONE.fill(BG).corner_radius(10)
                                .inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal_wrapped(|ui| {
                                        let mut enabled = entry.enabled;
                                        if ui.add_enabled(!playing && !entry.locked && !state.working,
                                            egui::Checkbox::without_text(&mut enabled)).changed() {
                                            action = Some(TheseusModAction::Toggle(entry.file_path.clone(), enabled));
                                        }
                                        self.icons.show(ui, entry.icon_url.as_deref(), &entry.title, 40.0);
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&entry.title).strong());
                                            let version = entry.version.as_deref().map(|v| format!("{v} · ")).unwrap_or_default();
                                            ui.label(dim(&format!("{version}{}", entry.file_name)));
                                            if entry.has_update {
                                                chip(ui, "Mod update available", WARN);
                                            }
                                            if entry.locked {
                                                chip(ui, "Locked", DIM);
                                            }
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if state.confirm_remove.as_deref() == Some(entry.file_path.as_str()) {
                                                if ui.button("Cancel").clicked() { state.confirm_remove = None; }
                                                if ui.add_enabled(!playing && !state.working && !entry.locked, danger("Confirm remove")).clicked() {
                                                    action = Some(TheseusModAction::Remove(entry.file_path.clone()));
                                                }
                                            } else if ui.add_enabled(!playing && !state.working && !entry.locked, danger("Remove")).clicked() {
                                                state.confirm_remove = Some(entry.file_path.clone());
                                            }
                                        });
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });
                }
                ui.separator();
                ui.label(dim("Mods locked by the modpack cannot be changed here. Independent mod updates are not checked automatically."));
            });

        if !open { self.theseus_mods = None; return; }
        if clear_preview { state.preview = None; }
        if reload_requested {
            state.loading = false;
            self.theseus_mods = Some(state);
            self.reload_theseus_mods();
            return;
        }
        if let Some(action) = action {
            state.message = None;
            let handle = self.handle.clone();
            let id = instance_id.clone();
            match action {
                TheseusModAction::Search(query) => {
                    state.searching = true;
                    state.add_results.clear();
                    state.versions.clear();
                    state.selected_versions.clear();
                    state.loading_versions.clear();
                    state.preview = None;
                    let mc = state.instance.minecraft_version.clone();
                    let loader = state.instance.loader.clone();
                    std::thread::spawn(move || {
                        let result = handle.block_on(crate::mods::search_mods(&query, &mc, &loader))
                            .map_err(|error| format!("{error:#}"));
                        events::emit(Event::TheseusModSearch { instance_id: id, result });
                    });
                }
                TheseusModAction::LoadVersions(project_id) => {
                    state.loading_versions.insert(project_id.clone());
                    let mc = state.instance.minecraft_version.clone();
                    let loader = state.instance.loader.clone();
                    std::thread::spawn(move || {
                        let result = handle.block_on(async {
                            let loaders: Vec<&str> = if loader == "quilt" { vec!["quilt", "fabric"] } else { vec![loader.as_str()] };
                            let versions = crate::modrinth::project_versions(&project_id, &loaders, Some(&mc)).await?;
                            Ok::<_, anyhow::Error>(versions.into_iter().map(|version|
                                (version.id, version.version_number, version.version_type)).collect::<Vec<_>>())
                        }).map_err(|error| format!("{error:#}"));
                        events::emit(Event::TheseusModVersions { instance_id: id, project_id, result });
                    });
                }
                TheseusModAction::Preview(project_id, version_id) => {
                    state.previewing = true;
                    let mc = state.instance.minecraft_version.clone();
                    let loader = state.instance.loader.clone();
                    std::thread::spawn(move || {
                        let result = handle.block_on(async {
                            let loaders: Vec<&str> = if loader == "quilt" { vec!["quilt", "fabric"] } else { vec![loader.as_str()] };
                            let request = serde_json::json!({"project_id":project_id,"version_id":version_id,"content_type":"mod",
                                "selected":{"game_versions":[mc],"loaders":loaders}});
                            let plan = crate::module_system::minecraft_client::preview_theseus_mod_install(
                                &crate::util::root(), &id, request
                            ).await?.ok_or_else(|| anyhow::anyhow!("Minecraft module unavailable or preview permissions not approved"))?;
                            Ok::<_, anyhow::Error>((project_id, version_id, plan))
                        }).map_err(|error| format!("{error:#}"));
                        events::emit(Event::TheseusModPreview { instance_id: id, result });
                    });
                }
                TheseusModAction::Install(project_id, version_id, request) => {
                    state.installing = true;
                    std::thread::spawn(move || {
                        let result = handle.block_on(async {
                            crate::module_system::minecraft_client::install_theseus_mod(
                                &crate::util::root(), &id, request
                            ).await?.ok_or_else(|| anyhow::anyhow!("Minecraft module unavailable or install permissions not approved"))?;
                            for _ in 0..300 {
                                let entries = crate::module_system::minecraft_client::list_theseus_mods(
                                    &crate::util::root(), &id
                                ).await?.ok_or_else(|| anyhow::anyhow!("Minecraft module became unavailable during installation"))?;
                                if entries.iter().any(|entry| entry.project_id.as_deref() == Some(project_id.as_str())) {
                                    return Ok::<_, anyhow::Error>(format!("Installed mod version {version_id}; verified in Theseus inventory."));
                                }
                                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                            }
                            anyhow::bail!("Install was submitted, but the selected mod did not appear in the inventory within 10 minutes. Check the Theseus job status before retrying.")
                        }).map_err(|error| format!("{error:#}"));
                        events::emit(Event::TheseusModAction { instance_id: id, result });
                    });
                }
                action @ (TheseusModAction::Toggle(_, _) | TheseusModAction::Remove(_)) => {
                    state.working = true;
                    std::thread::spawn(move || {
                        let result: std::result::Result<String, anyhow::Error> = handle.block_on(async {
                            match action {
                                TheseusModAction::Toggle(path, enabled) => {
                                    crate::module_system::minecraft_client::set_theseus_mod_enabled(
                                        &crate::util::root(), &id, &path, enabled
                                    ).await?.ok_or_else(|| anyhow::anyhow!("Minecraft module is unavailable or its permissions are not approved"))?;
                                    Ok(format!("Mod {}.", if enabled { "enabled" } else { "disabled" }))
                                }
                                TheseusModAction::Remove(path) => {
                                    crate::module_system::minecraft_client::remove_theseus_mod(
                                        &crate::util::root(), &id, &path
                                    ).await?.ok_or_else(|| anyhow::anyhow!("Minecraft module is unavailable or its permissions are not approved"))?;
                                    Ok("Mod removed.".to_owned())
                                }
                                _ => unreachable!(),
                            }
                        });
                        events::emit(Event::TheseusModAction { instance_id: id, result: result.map_err(|error| format!("{error:#}")) });
                    });
                }
            }
        }
        self.theseus_mods = Some(state);
    }

    /// The per-modpack Mods window: switch mods on and off, and search Modrinth to add more.
    pub(super) fn mods_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.mods.take() else {
            return;
        };
        let playing = self.playing;
        let mut open = true;
        let mut action: Option<ModAction> = None;
        let installed_projects: HashSet<String> = st
            .entries
            .iter()
            .filter_map(|e| e.project.as_ref().map(|p| p.project_id.clone()))
            .collect();

        egui::Window::new(format!("{} - mods", st.inst.name))
            .frame(dialog_frame())
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([800.0, 620.0])
            .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let n = st.entries.len();
                    ui.selectable_value(&mut st.tab, ModsTab::Installed, format!("Installed ({n})"));
                    ui.selectable_value(&mut st.tab, ModsTab::Add, "Add mods");
                });
                ui.separator();
                if playing {
                    ui.label(RichText::new("The game is running. Close it before changing mods.").color(WARN));
                }
                if let Some((ok, msg)) = &st.message {
                    ui.label(RichText::new(msg).color(if *ok { accent() } else { DANGER }));
                }

                match st.tab {
                    ModsTab::Installed => {
                        let disabled = st.entries.iter().filter(|e| !e.enabled).count();
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut st.filter)
                                    .hint_text("Filter mods...")
                                    .desired_width((ui.available_width() - 100.0).max(120.0)),
                            );
                            ui.label(dim(&format!("{} mods, {disabled} disabled", st.entries.len())));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Open folder").clicked() {
                                    action = Some(ModAction::OpenFolder);
                                }
                                if disabled > 0
                                    && ui.add_enabled(!playing, egui::Button::new("Enable all")).clicked()
                                {
                                    action = Some(ModAction::EnableAll);
                                }
                                if st.loading {
                                    ui.add(egui::Spinner::new());
                                }
                            });
                        });
                        ui.add_space(4.0);
                        let conflicts = mods::detect_conflicts(&st.entries);
                        if !conflicts.is_empty() {
                            egui::Frame::NONE.fill(Color32::from_rgb(66, 42, 24))
                                .corner_radius(8).inner_margin(Margin::same(10)).show(ui, |ui| {
                                    ui.label(RichText::new(format!("{} possible mod conflict(s)", conflicts.len())).strong().color(WARN));
                                    for conflict in &conflicts {
                                        ui.label(RichText::new(conflict).color(WARN));
                                    }
                                    ui.label(dim("These are local duplicate checks, not a guarantee of runtime incompatibility."));
                                });
                            ui.add_space(4.0);
                        }
                        let filter = st.filter.to_lowercase();
                        egui::ScrollArea::vertical().max_height(440.0).auto_shrink([false, false]).show(ui, |ui| {
                            gutter(ui);
                            if st.entries.is_empty() && !st.loading {
                                ui.label(dim("There are no mods in this pack's mods folder."));
                            }
                            for e in &st.entries {
                                if !filter.is_empty()
                                    && !e.display_name().to_lowercase().contains(&filter)
                                    && !e.file.to_lowercase().contains(&filter)
                                {
                                    continue;
                                }
                                egui::Frame::NONE
                                    .fill(BG)
                                    .corner_radius(10)
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal_wrapped(|ui| {
                                            let mut on = e.enabled;
                                            if ui
                                                .add_enabled(!playing, egui::Checkbox::without_text(&mut on))
                                                .on_hover_text(if e.enabled { "Enabled. Untick to disable." } else { "Disabled. Tick to enable." })
                                                .changed()
                                            {
                                                action = Some(ModAction::Toggle(e.file.clone(), on));
                                            }
                                            self.icons.show(
                                                ui,
                                                e.project.as_ref().and_then(|p| p.icon_url.as_deref()),
                                                e.display_name(),
                                                38.0,
                                            );
                                            ui.vertical(|ui| {
                                                let title = RichText::new(e.display_name()).size(15.0).strong();
                                                ui.label(if e.enabled { title } else { title.color(DIM).strikethrough() });
                                                let ver = if e.version.is_empty() {
                                                    String::new()
                                                } else {
                                                    format!("{}  -  ", e.version)
                                                };
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(RichText::new(format!("{ver}{}", e.file)).small().color(DIM));
                                                    if let Some(p) = &e.project
                                                        && ui.small_button("Modrinth page").clicked()
                                                    {
                                                        action = Some(ModAction::OpenPage(format!("https://modrinth.com/mod/{}", p.slug)));
                                                    }
                                                });
                                            });
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| match e.from_pack {
                                                Some(false) => {
                                                    if st.confirm_remove.as_deref() == Some(e.file.as_str()) {
                                                        if ui.button("Cancel").clicked() {
                                                            st.confirm_remove = None;
                                                        }
                                                        if ui.add(danger("Yes, remove")).clicked() {
                                                            action = Some(ModAction::Remove(e.file.clone()));
                                                        }
                                                    } else {
                                                        if ui.add_enabled(!playing, danger("Remove")).clicked() {
                                                            st.confirm_remove = Some(e.file.clone());
                                                        }
                                                        chip(ui, "Added by you", BLUE);
                                                    }
                                                }
                                                Some(true) => chip(ui, "From pack", DIM),
                                                None => {}
                                            });
                                        });
                                    });
                                ui.add_space(4.0);
                            }
                        });
                    }
                    ModsTab::Add => {
                        if st.inst.loader == "vanilla" {
                            ui.label(dim("This pack has no mod loader, so it can't have mods."));
                        } else {
                            ui.label(dim(&format!(
                                "Showing mods for Minecraft {} with {}. Required dependencies are added automatically.",
                                st.inst.mc_version,
                                pretty_loader(&st.inst.loader)
                            )));
                            let mut go = false;
                            ui.horizontal_wrapped(|ui| {
                                let r = ui.add(
                                    egui::TextEdit::singleline(&mut st.query)
                                        .hint_text("Search Modrinth mods, e.g. sodium")
                                        .desired_width((ui.available_width() - 150.0).max(150.0)),
                                );
                                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    go = true;
                                }
                                if ui.add_enabled(!st.searching && !st.working, primary("Search")).clicked() {
                                    go = true;
                                }
                                if st.searching || st.working {
                                    ui.add(egui::Spinner::new());
                                }
                            });
                            if go {
                                action = Some(ModAction::Search);
                            }
                            ui.add_space(4.0);
                            egui::ScrollArea::vertical().max_height(400.0).auto_shrink([false, false]).show(ui, |ui| {
                                gutter(ui);
                                if !st.searched && !st.searching {
                                    ui.label(dim("Search above, or press Search with an empty box to see popular mods."));
                                }
                                if st.results.is_empty() && st.searched {
                                    ui.label(dim("No mods found for this version and loader."));
                                }
                                for h in &st.results {
                                    egui::Frame::NONE
                                        .fill(BG)
                                        .corner_radius(10)
                                        .inner_margin(Margin::symmetric(12, 8))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal_wrapped(|ui| {
                                                self.icons.show(ui, h.icon_url.as_deref(), &h.title, 48.0);
                                                ui.vertical(|ui| {
                                                    ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                                    ui.label(RichText::new(&h.title).size(15.5).strong());
                                                    ui.label(dim(&h.description));
                                                    ui.horizontal_wrapped(|ui| {
                                                        chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                                                        if ui.small_button("Modrinth page").clicked() {
                                                            action = Some(ModAction::OpenPage(format!("https://modrinth.com/mod/{}", h.slug)));
                                                        }
                                                    });
                                                });
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    if installed_projects.contains(&h.project_id) {
                                                        chip(ui, "In pack", accent());
                                                    } else if ui
                                                        .add_enabled(!st.working && !playing, primary("Add"))
                                                        .clicked()
                                                    {
                                                        action = Some(ModAction::Add(h.project_id.clone(), h.title.clone()));
                                                    }
                                                });
                                            });
                                        });
                                    ui.add_space(4.0);
                                }
                            });
                        }
                    }
                }
            });

        let game_dir = st.inst.game_dir();
        match action {
            Some(ModAction::Toggle(file, on)) => match mods::set_enabled(&game_dir, &file, on) {
                Ok(new_file) => {
                    if let Some(e) = st.entries.iter_mut().find(|e| e.file == file) {
                        e.file = new_file;
                        e.enabled = on;
                    }
                    st.message = None;
                }
                Err(e) => st.message = Some((false, format!("{e:#}"))),
            },
            Some(ModAction::Remove(file)) => match mods::remove(&game_dir, &file) {
                Ok(()) => {
                    st.entries.retain(|e| e.file != file);
                    st.confirm_remove = None;
                    st.message = Some((true, "Mod removed.".into()));
                }
                Err(e) => st.message = Some((false, format!("{e:#}"))),
            },
            Some(ModAction::EnableAll) => {
                let mut failed = 0;
                for e in st.entries.iter_mut().filter(|e| !e.enabled) {
                    match mods::set_enabled(&game_dir, &e.file, true) {
                        Ok(n) => {
                            e.file = n;
                            e.enabled = true;
                        }
                        Err(_) => failed += 1,
                    }
                }
                st.message =
                    (failed > 0).then(|| (false, format!("{failed} mod(s) couldn't be enabled.")));
            }
            Some(ModAction::OpenFolder) => {
                let dir = mods::mods_dir(&game_dir);
                let _ = std::fs::create_dir_all(&dir);
                open_url(&dir.to_string_lossy());
            }
            Some(ModAction::Search) => {
                st.searching = true;
                st.message = None;
                let (q, mc, loader) = (
                    st.query.clone(),
                    st.inst.mc_version.clone(),
                    st.inst.loader.clone(),
                );
                let h = self.handle.clone();
                std::thread::spawn(
                    move || match h.block_on(mods::search_mods(&q, &mc, &loader)) {
                        Ok(hits) => events::emit(Event::ModHits(hits)),
                        Err(e) => events::emit(Event::ModsDone(Err(friendly(&format!("{e:#}"))))),
                    },
                );
            }
            Some(ModAction::Add(project_id, title)) => {
                st.working = true;
                st.message = Some((true, format!("Adding {title}...")));
                let inst = st.inst.clone();
                let installed = installed_projects.clone();
                let h = self.handle.clone();
                std::thread::spawn(move || {
                    let r = h
                        .block_on(mods::add_mod(&inst, &project_id, &installed))
                        .map_err(|e| friendly(&format!("{e:#}")));
                    events::emit(Event::ModsDone(r));
                });
            }
            Some(ModAction::OpenPage(url)) => open_url(&url),
            None => {}
        }
        if open {
            self.mods = Some(st);
        }
    }

    /// The per-modpack settings window (Java, memory, JVM and game arguments).
    pub(super) fn edit_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.editing.take() else {
            return;
        };
        let validation = st.validate();
        let java_test = self.java_test.clone();
        let default_gb = self.settings.memory_gb;
        let mut open = true;
        let (mut save, mut cancel, mut reset) = (false, false, false);
        let mut test: Option<String> = None;

        egui::Window::new(format!("{} - settings", st.name))
            .frame(dialog_frame())
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(600.0)
            .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(520.0).auto_shrink([false, true]).show(ui, |ui| {
                    section_title(ui, "Java");
                    ui.label(dim("Leave empty to use the managed Java that matches this Minecraft version (downloaded automatically)."));
                    ui.add(
                        egui::TextEdit::singleline(&mut st.java_path)
                            .hint_text("Managed Java (automatic)")
                            .desired_width(f32::INFINITY),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Use managed Java").clicked() {
                            st.java_path.clear();
                        }
                        for (label, path) in st.javas.clone() {
                            if ui.small_button(label).clicked() {
                                st.java_path = path;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        let path = st.java_path.trim().to_string();
                        if ui.add_enabled(!path.is_empty(), egui::Button::new("Test this Java")).clicked() {
                            test = Some(path);
                        }
                        if let Some(t) = &java_test {
                            let color = if t.starts_with("OK") { accent() } else { DIM };
                            ui.label(RichText::new(t).color(color));
                        }
                    });
                    ui.add_space(10.0);

                    section_title(ui, "Memory");
                    ui.checkbox(&mut st.override_max, format!("Set this pack's max memory (default is {default_gb} GB)"));
                    if st.override_max {
                        ui.horizontal_wrapped(|ui| {
                            ui.add(egui::Slider::new(&mut st.max_mb, 1024..=32768).step_by(256.0).suffix(" MB"));
                            ui.label(dim(&gb(st.max_mb)));
                        });
                    }
                    ui.checkbox(&mut st.override_min, "Set an initial heap size (-Xms)");
                    if st.override_min {
                        ui.horizontal_wrapped(|ui| {
                            ui.add(egui::Slider::new(&mut st.min_mb, 256..=32768).step_by(256.0).suffix(" MB"));
                            ui.label(dim(&gb(st.min_mb)));
                        });
                    }
                    ui.add_space(10.0);

                    section_title(ui, "JVM arguments");
                    ui.label(dim("Added after the launcher's own, so they can override them (for example -Xmx or GC flags)."));
                    ui.add(
                        egui::TextEdit::multiline(&mut st.jvm_args)
                            .font(TextStyle::Monospace)
                            .hint_text("-XX:+UseG1GC -Dsome.property=value")
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(10.0);

                    section_title(ui, "Game arguments");
                    ui.label(dim("Passed to Minecraft itself, e.g. --quickPlayMultiplayer play.example.com"));
                    ui.add(
                        egui::TextEdit::multiline(&mut st.game_args)
                            .font(TextStyle::Monospace)
                            .hint_text("--width 1920 --height 1080")
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    );
                    ui.label(dim("Arguments use shell-style quotes: --name \"two words\". They are never run through a shell."));
                });
                ui.add_space(8.0);
                if let Err(e) = &validation {
                    ui.label(RichText::new(e).color(DANGER));
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(validation.is_ok(), primary("Save")).clicked() {
                        save = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Reset to defaults").clicked() {
                            reset = true;
                        }
                    });
                });
            });

        if let Some(p) = test {
            self.test_java(p);
        }
        if reset {
            st.java_path.clear();
            st.override_max = false;
            st.override_min = false;
            st.jvm_args.clear();
            st.game_args.clear();
        }
        if save && validation.is_ok() {
            match Instance::load(&st.name) {
                Ok(mut inst) => {
                    inst.launch = st.to_settings();
                    match inst.save() {
                        Ok(()) => self.status = format!("Saved settings for '{}'.", st.name),
                        Err(e) => self.status = format!("Error: {e:#}"),
                    }
                }
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
            return;
        }
        if open && !cancel {
            self.editing = Some(st);
        }
    }
}


impl App {
    pub(super) fn open_content(&mut self, inst: &Instance, kind: ContentKind) {
        self.content = Some(ContentState {
            inst: inst.clone(),
            kind,
            entries: content_entries_for_ui(inst, kind),
            query: String::new(),
            results: Vec::new(),
            searching: false,
            working: false,
            message: None,
            confirm_remove: None,
        });
    }

    pub(super) fn content_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.content.take() else { return; };
        let mut open = true;
        let mut search = false;
        let mut add: Option<(String, String)> = None;
        let mut toggle: Option<(String, bool)> = None;
        let mut remove: Option<String> = None;
        let mut open_folder = false;
        egui::Window::new(format!("{} - {}", st.inst.name, st.kind.label()))
            .frame(dialog_frame())
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([760.0, 600.0])
            .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(dim(&format!("Manage {} for Minecraft {}. Files are stored separately for this instance.", st.kind.label().to_lowercase(), st.inst.mc_version)));
                if let Some((ok, msg)) = &st.message {
                    ui.label(RichText::new(msg).color(if *ok { accent() } else { DANGER }));
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("Installed ({})", st.entries.len())).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Open folder").clicked() { open_folder = true; }
                    });
                });
                egui::ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                    if st.entries.is_empty() {
                        ui.label(dim("No archives installed yet."));
                    }
                    for (file, enabled) in &st.entries {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(if *enabled { "●" } else { "○" });
                            ui.label(file);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if st.confirm_remove.as_deref() == Some(file.as_str()) {
                                    if ui.small_button("Cancel").clicked() { st.confirm_remove = None; }
                                    if ui.small_button("Confirm remove").clicked() { remove = Some(file.clone()); }
                                } else {
                                    if ui.small_button("Remove").clicked() { st.confirm_remove = Some(file.clone()); }
                                    if ui.small_button(if *enabled { "Disable" } else { "Enable" }).clicked() {
                                        toggle = Some((file.clone(), !*enabled));
                                    }
                                }
                            });
                        });
                    }
                });
                ui.separator();
                ui.label(RichText::new("Find on Modrinth").strong());
                let mut go = false;
                ui.horizontal_wrapped(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut st.query)
                        .hint_text(if st.kind == ContentKind::ResourcePacks { "Search resource packs..." } else { "Search shader packs..." })
                        .desired_width((ui.available_width() - 110.0).max(160.0)));
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { go = true; }
                    if ui.add_enabled(!st.searching && !st.working, primary("Search")).clicked() { go = true; }
                    if st.searching || st.working { ui.add(egui::Spinner::new()); }
                });
                if go { search = true; }
                egui::ScrollArea::vertical().max_height(270.0).show(ui, |ui| {
                    if st.results.is_empty() && !st.searching {
                        ui.label(dim("Search Modrinth for content compatible with this Minecraft version."));
                    }
                    for hit in &st.results {
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, hit.icon_url.as_deref(), &hit.title, 42.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&hit.title).strong());
                                ui.label(dim(&hit.description));
                                ui.label(dim(&format!("{} downloads", compact(hit.downloads))));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!st.working, primary("Install")).clicked() {
                                    add = Some((hit.project_id.clone(), hit.title.clone()));
                                }
                            });
                        });
                        ui.separator();
                    }
                });
            });
        if search {
            st.searching = true;
            st.message = None;
            let query = st.query.clone();
            let mc = st.inst.mc_version.clone();
            let kind = st.kind.api_kind().to_string();
            let h = self.handle.clone();
            std::thread::spawn(move || {
                let result = h.block_on(modrinth::search_content(&query, &mc, &kind))
                    .map_err(|e| friendly(&format!("{e:#}")));
                match result {
                    Ok(hits) => events::emit(Event::ContentHits(hits)),
                    Err(e) => events::emit(Event::ContentDone(Err(e))),
                }
            });
        }
        if let Some((project, title)) = add {
            st.working = true;
            st.message = Some((true, format!("Installing {title}...")));
            let inst = st.inst.clone();
            let kind = st.kind.api_kind().to_string();
            let h = self.handle.clone();
            std::thread::spawn(move || {
                let result = h.block_on(modrinth::install_content(&inst, &project, &kind))
                    .map_err(|e| friendly(&format!("{e:#}")));
                events::emit(Event::ContentDone(result));
            });
        }
        if let Some((file, enable)) = toggle {
            let dir = st.inst.game_dir().join(st.kind.folder());
            let new_name = if enable {
                file.strip_suffix(".disabled").map(str::to_owned)
            } else if file.to_ascii_lowercase().ends_with(".zip") {
                Some(format!("{file}.disabled"))
            } else { None };
            match new_name {
                Some(new_name) if std::path::Path::new(&new_name).file_name().and_then(|n| n.to_str()) == Some(new_name.as_str()) => {
                    if dir.join(&new_name).exists() {
                        st.message = Some((false, format!("{new_name} already exists.")));
                    } else if let Err(e) = std::fs::rename(dir.join(&file), dir.join(&new_name)) {
                        st.message = Some((false, format!("Couldn't change pack state: {e}")));
                    } else {
                        st.entries = content_entries_for_ui(&st.inst, st.kind);
                        st.message = Some((true, if enable { "Pack enabled." } else { "Pack disabled." }.into()));
                    }
                }
                _ => st.message = Some((false, "Invalid archive filename.".into())),
            }
        }
        if let Some(file) = remove {
            if std::path::Path::new(&file).file_name().and_then(|n| n.to_str()) == Some(file.as_str()) {
                match std::fs::remove_file(st.inst.game_dir().join(st.kind.folder()).join(&file)) {
                    Ok(()) => {
                        st.entries = content_entries_for_ui(&st.inst, st.kind);
                        st.confirm_remove = None;
                        st.message = Some((true, "Archive removed.".into()));
                    }
                    Err(e) => st.message = Some((false, format!("Couldn't remove archive: {e}"))),
                }
            }
        }
        if open_folder {
            let dir = st.inst.game_dir().join(st.kind.folder());
            let _ = std::fs::create_dir_all(&dir);
            open_url(&dir.to_string_lossy());
        }
        if open { self.content = Some(st); }
    }
}



impl App {
    pub(super) fn open_instance_dialog(&mut self, inst: &Instance, duplicate: bool) {
        self.instance_dialog = Some(InstanceDialog {
            source: inst.clone(),
            name: if duplicate { format!("{} Copy", inst.name) } else { inst.name.clone() },
            duplicate,
        });
    }

    pub(super) fn instance_dialog_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.instance_dialog.take() else { return; };
        let mut open = true;
        let mut submit = false;
        let mut cancel = false;
        egui::Window::new(if state.duplicate { "Duplicate instance" } else { "Rename instance" })
            .frame(dialog_frame())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let min_width = responsive_dialog_min_width(ui.ctx(), 360.0);
                ui.set_min_width(min_width);
                ui.label(dim(if state.duplicate {
                    "A full copy is created, including mods, worlds, settings and resource packs."
                } else {
                    "The instance folder and its metadata will be renamed."
                }));
                ui.add_space(8.0);
                ui.label("New instance name");
                ui.text_edit_singleline(&mut state.name);
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Cancel").clicked() { cancel = true; }
                    if ui.add_enabled(!self.busy && !self.playing && !state.name.trim().is_empty(),
                        primary(if state.duplicate { "Duplicate" } else { "Rename" })).clicked() {
                        submit = true;
                    }
                });
            });
        if cancel { open = false; }
        if submit && !self.busy && !self.playing {
            let source = state.source.clone();
            let name = state.name.trim().to_string();
            let duplicate = state.duplicate;
            self.busy = true;
            self.status = if duplicate { format!("Duplicating '{}'...", source.name) } else { format!("Renaming '{}'...", source.name) };
            std::thread::spawn(move || {
                let result = if duplicate {
                    source.duplicate(&name).map(|_| format!("Duplicated '{}' as '{name}'.", source.name))
                } else {
                    let mut source = source;
                    source.rename(&name).map(|_| format!("Renamed instance to '{name}'."))
                }.map_err(|e| format!("{e:#}"));
                events::emit(Event::TaskDone(result));
            });
        } else if open {
            self.instance_dialog = Some(state);
        }
    }
}



/// Controls for the native Packwiz project workspace.
pub(super) struct PackwizStudioState {
    pub(super) directory: String,
    pub(super) name: String,
    pub(super) minecraft: String,
    pub(super) loader: String,
    pub(super) loader_version: String,
    pub(super) loader_versions: Vec<String>,
    pub(super) loader_versions_loading: bool,
    pub(super) author: String,
    pub(super) query: String,
    pub(super) results: Vec<crate::mods::ModHit>,
    pub(super) searching: bool,
    pub(super) message: Option<(bool, String)>,
    pub(super) source: String,
    pub(super) curseforge_query: String,
    pub(super) curseforge_api_key_input: String,
    pub(super) curseforge_key_configured: bool,
    pub(super) inventory: Vec<crate::packwiz::StudioMod>,
    pub(super) updates: Vec<crate::packwiz::StudioModUpdate>,
    pub(super) update_checking: bool,
    pub(super) update_errors: Vec<String>,
    pub(super) migration_ids: std::collections::HashMap<String, String>,
    pub(super) module_modrinth_results: Vec<crate::module_system::minecraft::StudioModrinthSearchResult>,
    pub(super) module_curseforge_results: Vec<crate::module_system::minecraft::StudioCurseForgeProject>,
    pub(super) module_modrinth_versions: Vec<crate::module_system::minecraft::StudioModrinthVersion>,
    pub(super) module_curseforge_versions: Vec<crate::module_system::minecraft::StudioCurseForgeVersion>,
    pub(super) module_selected_project: Option<String>,
    pub(super) module_selected_cf_project: Option<u64>,
    pub(super) module_selected_version: Option<String>,
    pub(super) module_selected_cf_version: Option<u64>,
    pub(super) module_searching: bool,
    pub(super) module_loading_versions: bool,
    pub(super) module_adding: bool,
    pub(super) module_modrinth_updates: Vec<crate::module_system::minecraft::StudioModrinthUpdateProposal>,
    pub(super) module_curseforge_updates: Vec<crate::module_system::minecraft::StudioCurseForgeUpdateProposal>,
    pub(super) module_checking_updates: bool,
}

impl Default for PackwizStudioState {
    fn default() -> Self {
        Self {
            directory: std::env::current_dir().unwrap_or_default().display().to_string(),
            name: String::new(),
            minecraft: "1.21.11".into(),
            loader: "fabric".into(),
            loader_version: String::new(),
            loader_versions: Vec::new(),
            loader_versions_loading: false,
            author: String::new(),
            query: String::new(),
            results: Vec::new(),
            searching: false,
            message: None,
            source: "Modrinth".into(),
            curseforge_query: String::new(),
            curseforge_api_key_input: String::new(),
            curseforge_key_configured: crate::secrets::has_curseforge_api_key(),
            inventory: Vec::new(),
            updates: Vec::new(),
            update_checking: false,
            update_errors: Vec::new(),
            migration_ids: std::collections::HashMap::new(),
            module_modrinth_results: Vec::new(),
            module_curseforge_results: Vec::new(),
            module_modrinth_versions: Vec::new(),
            module_curseforge_versions: Vec::new(),
            module_selected_project: None,
            module_selected_cf_project: None,
            module_selected_version: None,
            module_selected_cf_version: None,
            module_searching: false,
            module_loading_versions: false,
            module_adding: false,
            module_modrinth_updates: Vec::new(),
            module_curseforge_updates: Vec::new(),
            module_checking_updates: false,
        }
    }
}
