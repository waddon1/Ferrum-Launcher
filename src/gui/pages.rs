//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Browse, "Browse", 0).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Browse, "Browse", 0).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Studio, "Modpack Studio", 0).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Browse, "Browse", 0).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Browse, "Browse", 0).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Studio, "Modpack Studio", 0).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Account, "Account & Settings", 0).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Browse, "Browse", 0).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Browse, "Browse", 0).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Studio, "Modpack Studio", 0).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Browse, "Browse", 0).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {
//! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    //! The four pages (Featured, Library, Browse, Account & Settings) and the sidebar.

use super::*;

impl App {
    pub(super) fn featured_tab(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        page_header(
            ui,
            "Featured",
            "Hand-picked modpacks, ready to install",
            |ui| {
                if ui
                    .add_enabled(!self.featured_loading, egui::Button::new("Reload"))
                    .clicked()
                {
                    reload = true;
                }
                if self.featured_loading {
                    ui.add(egui::Spinner::new());
                }
            },
        );
        if reload {
            self.load_featured(true);
        }
        if self.featured.is_empty() && !self.featured_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    "Couldn't load the featured packs. Check your connection and press Reload.",
                );
            });
        }
        let packs = std::mem::take(&mut self.featured); // moved out while drawing: no per-frame copy
        let installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let can_install = !self.busy;
        let mut install: Option<(String, String, String)> = None;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for f in &packs {
                    let sel = self.featured_sel.entry(f.slug.clone()).or_insert(f.default);
                    if *sel >= f.versions.len() {
                        *sel = f.default;
                    }
                    let current = f.versions[*sel].clone();
                    let inst_name = modrinth::sanitize(&instance_name(&f.title, &current));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, f.icon_url.as_deref(), &f.title, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&f.title).size(20.0).strong());
                                ui.label(dim(&f.description));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("{} downloads", compact(f.downloads)), DIM);
                                    if let Some(version) = &f.latest_release {
                                        chip(ui, &format!("Latest release {version}"), accent());
                                    }
                                    chip(ui, &format!("Minecraft {}", current.mc.join(", ")), BLUE);
                                    for l in &current.loaders {
                                        chip(ui, pretty_loader(l), accent());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(&f.slug)
                                        .selected_text(version_label(&current))
                                        .width(330.0)
                                        .show_ui(ui, |ui| {
                                            for (i, pv) in f.versions.iter().enumerate() {
                                                ui.selectable_value(sel, i, version_label(pv));
                                            }
                                        });
                                    if installed.contains(&inst_name) {
                                        chip(ui, "Installed", accent());
                                    } else if ui
                                        .add_enabled(can_install, primary("Install"))
                                        .clicked()
                                    {
                                        install = Some((
                                            f.slug.clone(),
                                            inst_name.clone(),
                                            current.id.clone(),
                                        ));
                                    }
                                    if ui.button("Modrinth").clicked() {
                                        open = Some(format!(
                                            "https://modrinth.com/modpack/{}",
                                            f.slug
                                        ));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.featured = packs;
        if let Some(u) = open {
            open_url(&u);
        }
        if let Some((slug, name, vid)) = install {
            self.begin_install(slug, Some(name), Some(vid));
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut check = false;
        let mut pick = false;
        let mut create = false;
        page_header(ui, "Library", "Your installed modpacks and custom instances", |ui| {
            if ui.add_enabled(!self.busy && !self.playing, primary("Create instance")).clicked() { create = true; }
            if ui
                .add_enabled(!self.checking, egui::Button::new("Check for updates"))
                .clicked()
            {
                check = true;
            }
            if ui
                .add_enabled(
                    !self.busy && !self.picking,
                    egui::Button::new("Install from file..."),
                )
                .clicked()
            {
                pick = true;
            }
            if self.checking {
                ui.add(egui::Spinner::new());
            } else if self.check_failed > 0 {
                ui.label(
                    RichText::new(format!("Couldn't check {} pack(s)", self.check_failed))
                        .color(DANGER),
                );
            } else if updates.is_empty() && !self.instances.is_empty() {
                ui.label(dim("Everything is up to date"));
            }
        });
        if check {
            self.check_updates();
        }
        if pick { self.pick_file(); }
        if create { self.create_instance_open = true; }
        if self.create_instance_open && !self.create_instance_choices_loaded && !self.create_instance_choices_loading {
            self.load_instance_choices();
        }
        if self.create_instance_open {
            let mut open = true;
            let old_mc = self.create_instance_mc.clone();
            let old_loader = self.create_instance_loader.clone();
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Create a new instance").open(&mut open).collapsible(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    ui.label(dim("Create an isolated Minecraft installation. You can add mods and packs after creation."));
                    ui.add_space(8.0);
                    ui.label("Instance name"); ui.text_edit_singleline(&mut self.create_instance_name);
                    ui.add_space(4.0);
                    ui.label("Minecraft version");
                    if self.create_instance_versions.is_empty() {
                        ui.text_edit_singleline(&mut self.create_instance_mc);
                        ui.label(dim("Version list unavailable; enter an exact Mojang version ID."));
                    } else {
                        egui::ComboBox::from_id_salt("custom-instance-minecraft-version")
                            .selected_text(&self.create_instance_mc).width(260.0).show_ui(ui, |ui| {
                                for version in &self.create_instance_versions {
                                    ui.selectable_value(&mut self.create_instance_mc, version.id.clone(),
                                        format!("{} ({})", version.id, version.kind));
                                }
                            });
                    }
                    ui.add_space(4.0);
                    ui.label("Mod loader");
                    egui::ComboBox::from_id_salt("custom-instance-loader").selected_text(pretty_loader(&self.create_instance_loader)).show_ui(ui, |ui| {
                        for (id, label) in [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("quilt", "Quilt"), ("forge", "Forge"), ("neoforge", "NeoForge")] {
                            ui.selectable_value(&mut self.create_instance_loader, id.to_string(), label);
                        }
                    });
                    if self.create_instance_loader != "vanilla" {
                        ui.label("Loader version");
                        if self.create_instance_loader_versions.is_empty() {
                            ui.text_edit_singleline(&mut self.create_instance_loader_version);
                            ui.label(dim("No compatible versions were returned; enter a version manually."));
                        } else {
                            egui::ComboBox::from_id_salt("custom-instance-loader-version")
                                .selected_text(&self.create_instance_loader_version).width(260.0).show_ui(ui, |ui| {
                                    for version in &self.create_instance_loader_versions {
                                        ui.selectable_value(&mut self.create_instance_loader_version, version.clone(), version.as_str());
                                    }
                                });
                        }
                    }
                    if self.create_instance_choices_loading {
                        ui.horizontal(|ui| { ui.add(egui::Spinner::new()); ui.label(dim("Loading compatible versions...")); });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| { if ui.button("Cancel").clicked() { cancel = true; }
                        if ui.add_enabled(!self.busy, primary("Create")).clicked() { submit = true; } });
                });
            if cancel { open = false; }
            self.create_instance_open = open;
            if old_mc != self.create_instance_mc || old_loader != self.create_instance_loader {
                self.create_instance_loader_versions.clear();
                self.create_instance_loader_version.clear();
                self.create_instance_choices_loading = false;
                self.create_instance_choices_loaded = false;
                self.load_instance_choices();
            }
            if submit { self.start_custom_instance(); }
        }
        if self.instances.is_empty() {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No modpacks yet").size(20.0).strong());
                    ui.label(dim("Install one from Featured or Browse, or drop a .mrpack file onto this window."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Install from file...")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
    
            }
            if pick_empty {
                self.pick_file();
            }
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let instances = std::mem::take(&mut self.instances);
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                for i in &instances {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 56.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(&i.name).size(17.0).strong());
                                ui.label(dim(&format!("{} {}", i.pack_name, i.pack_version)));
                            });
                        });
                        ui.add_space(4.0);
                        // Keep action buttons on their own wrapping row. A single
                        // unwrapped row overflowed the card on 1280x800 displays.
                        ui.horizontal_wrapped(|ui| {
                            if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Yes, delete")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                                ui.label(dim("Delete this pack and its worlds?"));
                            } else {
                                if ui.add_enabled(can_play, primary("Play")).clicked() {
                                    play = Some(i.clone());
                                }
                                if updates.contains_key(&i.name)
                                    && ui.add_enabled(can_play, accent_outline("Update")).clicked()
                                {
                                    update_preview = updates.get(&i.name).cloned();
                                }
                                if ui.add(danger("Delete")).clicked() {
                                    ask_delete = Some(i.name.clone());
                                }
                                if ui.button("Folder").clicked() {
                                    open = Some(i.game_dir());
                                }
                                if ui.button("Settings").clicked() {
                                    edit = Some(i.clone());
                                }
                                if ui.button("Mods").clicked() {
                                    mods_open = Some(i.clone());
                                }
                                if ui.button("Resource packs").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ResourcePacks));
                                }
                                if ui.button("Shaders").clicked() {
                                    content_open = Some((i.clone(), ContentKind::ShaderPacks));
                                }
                                if ui.button("Rename").clicked() {
                                    instance_dialog = Some((i.clone(), false));
                                }
                                if ui.button("Duplicate").clicked() {
                                    instance_dialog = Some((i.clone(), true));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                            let loader = format!(
                                "{}{}",
                                pretty_loader(&i.loader),
                                i.loader_version
                                    .as_ref()
                                    .map_or_default(|v| format!(" {v}"))
                            );
                            chip(ui, &loader, accent());
                            if let Some(u) = updates.get(&i.name) {
                                chip(ui, &format!("Update: {}", u.version_number), WARN);
                            }
                            let l = &i.launch;
                            if let Some(m) = l.memory_mb {
                                chip(ui, &format!("RAM {}", gb(m)), DIM);
                            }
                            if !l.java_path.trim().is_empty() {
                                chip(ui, "Custom Java", DIM);
                            }
                            if !l.jvm_args.trim().is_empty() || !l.game_args.trim().is_empty() {
                                chip(ui, "Custom arguments", DIM);
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(360.0);
                    section_title(ui, "Pack version change");
                    ui.horizontal(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { cancel_update = true; }
                        if ui.add_enabled(!self.busy && !self.playing, primary("Back up and update")).clicked() {
                            confirm_update = true;
                        }
                    });
                });
            if cancel_update { open_preview = false; }
            if confirm_update {
                self.pending_update = None;
                self.start_update(info.instance);
            } else if !open_preview {
                self.pending_update = None;
            }
        }
        if let Some(i) = play {
            self.start_play(i);
        }
        if let Some(p) = open {
            open_url(&p.to_string_lossy());
        }
        if let Some(n) = ask_delete {
            self.confirm_delete = Some(n);
        }
        if let Some(i) = mods_open {
            self.open_mods(&i);
        }
        if let Some((i, kind)) = content_open {
            self.open_content(&i, kind);
        }
        if let Some((i, duplicate)) = instance_dialog {
            self.open_instance_dialog(&i, duplicate);
        }
        if let Some(i) = edit {
            self.java_test = None;
            self.editing = Some(EditState::new(&i, default_gb));
        }
        if let Some(n) = do_delete {
            self.confirm_delete = None;
            match Instance::dir_for(&n).and_then(|d| Ok(std::fs::remove_dir_all(d)?)) {
                Ok(()) => self.status = format!("Deleted '{n}'"),
                Err(e) => self.status = format!("Error: {e:#}"),
            }
            self.refresh();
        }
    }

    pub(super) fn browse_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Browse",
            "Search Modrinth or install from a link or file",
            |_| {},
        );

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "Install from a link or file");
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .hint_text("modpack slug, modrinth.com link, or path to a .mrpack")
                        .desired_width(380.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("name (optional)")
                        .desired_width(160.0),
                );
                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                    self.start_install();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.picking,
                        egui::Button::new("Choose file..."),
                    )
                    .clicked()
                {
                    self.pick_file();
                }
            });
            ui.label(dim(
                "Tip: you can also drag a .mrpack file onto this window.",
            ));
        });
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search modpacks, e.g. fabulously optimized")
                    .desired_width(ui.available_width() - 110.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if ui.add_enabled(!self.busy, primary("Search")).clicked() {
                go = true;
            }
        });
        if go {
            self.start_search();
        }
        ui.add_space(6.0);

        let hits = std::mem::take(&mut self.hits);
        let mut install = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if hits.is_empty() && self.searched {
                    ui.label(dim("No modpacks found."));
                }
                for h in &hits {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            self.icons.show(ui, h.icon_url.as_deref(), &h.title, 60.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                                ui.label(RichText::new(&h.title).size(17.0).strong());
                                ui.label(dim(&h.description));
                                chip(ui, &format!("{} downloads", compact(h.downloads)), DIM);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, primary("Install")).clicked() {
                                    install = Some(h.slug.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        self.hits = hits;
        if let Some(slug) = install {
            self.source = slug;
            self.start_install();
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        let acct = self.account.clone();
        let dev = self.device.clone();
        page_header(
            ui,
            "Account & Settings",
            "Sign in and set the defaults for playing",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Microsoft account");
                match &acct {
                    Some(a) => {
                        ui.horizontal(|ui| {
                            chip(ui, "Signed in", accent());
                            ui.label(RichText::new(&a.username).strong());
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            chip(ui, "Not signed in", WARN);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy, primary("Sign in with Microsoft")).clicked() {
                        self.start_login();
                    }
                    if acct.is_some() && ui.button("Sign out").clicked() {
                        let _ = auth::logout();
                        self.account = None;
                        self.status = "Signed out.".into();
                    }
                });
                if let Some((uri, code)) = dev {
                    egui::Frame::NONE
                        .fill(BG)
                        .corner_radius(10)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(dim(&format!("Open {uri} and enter this code:")));
                            ui.label(
                                RichText::new(&code)
                                    .monospace()
                                    .size(30.0)
                                    .strong()
                                    .color(accent()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Open sign-in page").clicked() {
                                    open_url(&uri);
                                }
                                if ui.button("Copy link").clicked() {
                                    ui.ctx().copy_text(uri.clone());
                                }
                                if ui.button("Copy code").clicked() {
                                    ui.ctx().copy_text(code.clone());
                                }
                            });
                        });
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Launcher updates");
                ui.label(dim(&format!("Installed version: {}", env!("CARGO_PKG_VERSION"))));
                if updater::is_flatpak_install() {
                    ui.label(dim("Updates are delivered through Flatpak. Use your software centre or run flatpak update."));
                } else {
                    ui.label(dim(&self.launcher_update_message));
                    let can_update = !self.busy && !self.playing && !self.launcher_update_checking && !self.launcher_update_installing;
                    let available_version = self.launcher_update.as_ref().map(|u| u.version.clone());
                    let release_notes = self.launcher_update.as_ref().map(|u| u.notes.clone());
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(can_update, egui::Button::new(if self.launcher_update_checking { "Checking..." } else { "Check for updates" })).clicked() {
                            self.check_launcher_update();
                        }
                        if let Some(version) = available_version.as_ref() {
                            if ui.add_enabled(can_update, primary(&format!("Install {version}"))).clicked() {
                                self.install_launcher_update();
                            }
                        }
                    });
                    if let Some(notes) = release_notes.filter(|n| !n.trim().is_empty()) {
                        ui.collapsing("Release notes", |ui| { ui.label(notes); });
                    }
                    if self.launcher_update_installing {
                        ui.horizontal(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft Skin Manager");
                if let Some(a) = &acct {
                    ui.horizontal(|ui| { chip(ui, "Minecraft account", accent()); ui.label(RichText::new(&a.username).strong()); });
                    ui.label(dim("Upload a 64 × 64 PNG skin to your signed-in Minecraft Java profile."));
                    ui.checkbox(&mut self.skin_slim, "Use Slim (Alex) arm model");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, primary("Choose PNG and upload")).clicked() {
                            if let Some(file) = rfd::FileDialog::new().add_filter("Minecraft skin (PNG)", &["png"]).pick_file() { self.start_skin_upload(file.display().to_string()); }
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Reset current skin")).clicked() { self.reset_skin(); }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin Library").strong());
                    let saved_skins = crate::skin::list_saved();
                    if !saved_skins.is_empty() {
                        let selected = self.selected_saved_skin.clone().filter(|s| saved_skins.contains(s)).unwrap_or_else(|| saved_skins[0].clone());
                        self.selected_saved_skin = Some(selected);
                        egui::ComboBox::from_id_salt("saved_minecraft_skins")
                            .selected_text(self.selected_saved_skin.as_deref().unwrap_or("Select a saved skin"))
                            .show_ui(ui, |ui| {
                                for name in &saved_skins {
                                    ui.selectable_value(&mut self.selected_saved_skin, Some(name.clone()), name);
                                }
                            });
                        let preview_path = self.selected_saved_skin.as_deref()
                            .and_then(|name| crate::skin::saved_path(name).ok());
                        self.skin_preview.show(ui, preview_path);
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Upload selected saved skin")).clicked() {
                            if let Some(name) = self.selected_saved_skin.clone() {
                                match crate::skin::saved_path(&name) {
                                    Ok(path) => self.start_skin_upload(path.display().to_string()),
                                    Err(e) => self.status = format!("{e:#}"),
                                }
                            }
                        }
                    } else {
                        ui.label(dim("Your skin library is empty. Import a skin by URL or username below."));
                    }
                    ui.label(dim("Import from HTTPS URL"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_url).hint_text("https://example.com/skin.png").desired_width(ui.available_width() * 0.62));
                        ui.add(egui::TextEdit::singleline(&mut self.skin_import_name).hint_text("Library name").desired_width(110.0));
                    });
                    if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Download into skin library")).clicked() {
                        self.import_skin_url();
                    }
                    ui.label(dim("Import another player's public skin"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.skin_lookup_username).hint_text("Minecraft username").desired_width(190.0));
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Look up skin")).clicked() {
                            self.import_skin_username();
                        }
                    });
                    ui.label(dim("Imported skins are saved locally in the launcher's skins folder. Username lookup uses mc-heads.net."));
                    ui.label(dim("Changes apply to your Microsoft/Minecraft account everywhere, not to one modpack."));
                    ui.separator();
                    ui.label(RichText::new("Official Cape Manager").strong());
                    ui.label(dim("View and switch capes already owned by this Minecraft account. Custom cape uploads are not supported by Minecraft Java."));
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Refresh owned capes")).clicked() {
                            self.refresh_capes();
                        }
                        if ui.add_enabled(!self.busy && !self.playing && self.selected_cape.is_some(), primary("Wear selected cape")).clicked() {
                            self.activate_selected_cape();
                        }
                        if ui.add_enabled(!self.busy && !self.playing, egui::Button::new("Hide cape")).clicked() {
                            self.hide_active_cape();
                        }
                    });
                    if !self.owned_capes.is_empty() {
                        let capes = &self.owned_capes;
                        let icons = &mut self.icons;
                        let mut selected = self.selected_cape.clone();
                        ui.horizontal_wrapped(|ui| {
                            for cape in capes {
                                ui.vertical(|ui| {
                                    icons.show_cape(ui, &cape.url, 76.0);
                                    let name = if cape.alias.is_empty() { "Unnamed cape" } else { &cape.alias };
                                    let label = if cape.state == "ACTIVE" {
                                        format!("{name} (active)")
                                    } else {
                                        name.to_string()
                                    };
                                    if ui.selectable_label(selected.as_deref() == Some(&cape.id), label).clicked() {
                                        selected = Some(cape.id.clone());
                                    }
                                });
                            }
                        });
                        self.selected_cape = selected;
                        if let Some(cape) = self.owned_capes.iter().find(|c| Some(&c.id) == self.selected_cape.as_ref()) {
                            ui.label(dim(if cape.state == "ACTIVE" { "This cape is currently active." } else { "This cape is owned but not currently active. Select it, then choose Wear selected cape to equip it." }));
                        }
                    } else {
                        ui.label(dim("No owned capes loaded. Select Refresh owned capes to check this account."));
                    }
                } else {
                    ui.label(dim("Sign in with Microsoft to manage your Minecraft Java skin."));
                    if ui.button("Sign in with Microsoft").clicked() { self.start_login(); }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 13.0, Color32::from_rgb(r, g, b));
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, TEXT));
                        }
                        let resp = resp.on_hover_text(a.name()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "CurseForge");
                ui.label(dim("Add your CurseForge API key to enable CurseForge mod searches and Packwiz imports. The key is stored in your operating system's secure credential store."));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.packwiz_studio.curseforge_api_key_input)
                        .password(true)
                        .hint_text("Paste CurseForge API key")
                        .desired_width(320.0));
                    if ui.add_enabled(!self.packwiz_studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                        match crate::secrets::set_curseforge_api_key(&self.packwiz_studio.curseforge_api_key_input) {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_api_key_input.clear();
                                self.packwiz_studio.curseforge_key_configured = true;
                                self.status = "CurseForge API key saved securely.".into();
                            }
                            Err(error) => self.status = format!("Could not save CurseForge API key: {error:#}"),
                        }
                    }
                    if self.packwiz_studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                        match crate::secrets::delete_curseforge_api_key() {
                            Ok(()) => {
                                self.packwiz_studio.curseforge_key_configured = false;
                                self.status = "Saved CurseForge API key removed.".into();
                            }
                            Err(error) => self.status = format!("Could not remove CurseForge API key: {error:#}"),
                        }
                    }
                });
                ui.label(dim(if self.packwiz_studio.curseforge_key_configured {
                    "A CurseForge API key is saved in the secure credential store."
                } else {
                    "No saved CurseForge API key. Paste one above to configure CurseForge."
                }));
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Playing");
                let mut changed = false;
                changed |= ui
                    .checkbox(
                        &mut self.settings.offline,
                        "Offline mode (no login needed; can't join online servers)",
                    )
                    .changed();
                if self.settings.offline {
                    ui.horizontal(|ui| {
                        ui.label(dim("Player name"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut self.settings.offline_name).desired_width(180.0))
                            .changed();
                    });
                    if self.settings.offline_name.trim().is_empty() {
                        self.settings.offline_name = "Player".into();
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    changed |= ui
                        .checkbox(&mut self.settings.sandbox, "Sandbox the game (experimental, needs bubblewrap)")
                        .on_hover_text("Mods can only write to their own folder and can't see the rest of your home directory.")
                        .changed();
                }
                ui.horizontal(|ui| {
                    ui.label(dim("Default memory"));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.settings.memory_gb, 1..=32).suffix(" GB"))
                        .changed();
                });
                ui.label(dim("Each modpack can override its memory, Java and arguments from its Settings button in the Library."));
                if changed {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            ui.label(dim(&format!("{TITLE} v{}", env!("CARGO_PKG_VERSION"))));
        });
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("FERRUM").size(12.0).color(DIM).strong());
                ui.label(RichText::new("Launcher").size(16.0).strong());
            });
        });
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if nav_item(ui, self.tab == Tab::Featured, "Featured", 0).clicked() {
            self.tab = Tab::Featured;
            if self.featured.is_empty() && !self.featured_loading {
                self.load_featured(false);
            }
        }
        if nav_item(ui, self.tab == Tab::Library, "Library", self.updates.len()).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Browse, "Browse", 0).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Studio, "Modpack Studio", 0).clicked() {

        }
        if nav_item(ui, self.tab == Tab::Account, "Account & Settings", 0).clicked() {

        }

        // Push the account box to the bottom of the sidebar.
        ui.add_space((ui.available_height() - 76.0).max(8.0));
        {
            let (line1, line2, color) = if self.settings.offline {
                (
                    "Offline mode".to_string(),
                    self.settings.offline_name.clone(),
                    WARN,
                )
            } else if let Some(a) = &self.account {
                ("Signed in".to_string(), a.username.clone(), accent())
            } else {
                (
                    "Not signed in".to_string(),
                    "Click to sign in".to_string(),
                    DIM,
                )
            };
            let skin_url = if !self.settings.offline {
                self.account
                    .as_ref()
                    .map(|a| format!("https://mc-heads.net/avatar/{}/64", a.uuid))
            } else {
                None
            };
            let resp = egui::Frame::NONE
                .fill(CARD)
                .corner_radius(10)
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if let Some(url) = skin_url.as_deref() {
                            self.icons.show(ui, Some(url), &line2, 36.0);
                        }
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(RichText::new(line1).size(12.0).color(color));
                            // Keep long usernames on one line; the full name remains
                            // available on the Account page.
                            ui.add(egui::Label::new(RichText::new(line2).strong()).truncate());
                        });
                    });
                })
                .response
                .interact(egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                self.tab = Tab::Account;
            }
        }
    }

    /// Native Packwiz project workspace: create, search, maintain and validate local modpack projects.
    pub(super) fn packwiz_tab(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Modpack Studio", "Build, manage and export your Packwiz modpack projects", |_| {});
        let mut action: Option<(u8, Option<String>)> = None;
        let is_busy = self.busy;
        let icon_handle = self.handle.clone();
        {
            let studio = &mut self.packwiz_studio;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                gutter(ui);
                egui::CollapsingHeader::new("Project setup")
                    .default_open(true)
                    .show(ui, |ui| {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Project setup").size(18.0).strong());
                    ui.label(dim("A development folder is separate from your installed game instances."));
                    ui.add_space(8.0);
                    ui.label("Project directory");
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut studio.directory);
                        if ui.button("Choose folder...").clicked() {
                            if let Some(path) = rfd::FileDialog::new().set_title("Open an existing Packwiz project").pick_folder() {
                                studio.directory = path.display().to_string();
                                match crate::packwiz::load_project(&path) {
                                    Ok(pack) => {
                                        studio.inventory = crate::packwiz::list_studio_mods(&path).unwrap_or_default();
                                        let icon_dir = path.clone();
                                        let handle = icon_handle.clone();
                                        handle.spawn(async move {
                                            if let Ok(items) = crate::packwiz::refresh_inventory(&icon_dir).await {
                                                events::emit(Event::PackwizInventory(items));
                                            }
                                        });
                                        studio.name = pack.name;
                                        studio.minecraft = pack.versions.minecraft;
                                        studio.author = pack.author.unwrap_or_default();
                                        let (loader, version) = [
                                            ("fabric", pack.versions.fabric),
                                            ("quilt", pack.versions.quilt),
                                            ("forge", pack.versions.forge),
                                            ("neoforge", pack.versions.neoforge),
                                            ("liteloader", pack.versions.liteloader),
                                        ].into_iter().find_map(|(name, value)| value.map(|v| (name.to_string(), v))).unwrap_or_default();
                                        studio.loader = loader;
                                        studio.loader_version = version;
                                        studio.loader_versions.clear();
                                        studio.message = Some((true, "Loaded existing Packwiz project.".into()));
                                    }
                                    Err(error) => studio.message = Some((false, format!("Could not open Packwiz project: {error:#}"))),
                                }
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Pack name");
                        ui.text_edit_singleline(&mut studio.name);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Minecraft");
                        ui.text_edit_singleline(&mut studio.minecraft);
                        ui.label("Author");
                        ui.text_edit_singleline(&mut studio.author);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Loader");
                        egui::ComboBox::from_id_salt("packwiz-loader")
                            .selected_text(if studio.loader.is_empty() { "None" } else { &studio.loader })
                            .show_ui(ui, |ui| {
                                for value in ["fabric", "quilt", "forge", "neoforge"] {
                                    ui.selectable_value(&mut studio.loader, value.to_string(), value);
                                }
                                ui.selectable_value(&mut studio.loader, String::new(), "None");
                            });
                        ui.label("Loader version");
                        egui::ComboBox::from_id_salt("packwiz-loader-version")
                            .selected_text(if studio.loader_version.is_empty() { "Select version" } else { &studio.loader_version })
                            .show_ui(ui, |ui| {
                                for version in &studio.loader_versions {
                                    ui.selectable_value(&mut studio.loader_version, version.clone(), version);
                                }
                            });
                        if ui.add_enabled(!studio.loader.is_empty() && !studio.loader_versions_loading, egui::Button::new(if studio.loader_versions_loading { "Loading..." } else { "Load compatible versions" })).clicked() {
                            action = Some((5, None));
                        }
                    });
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!is_busy, primary("Create project")).clicked() { action = Some((0, None)); }
                        if ui.add_enabled(!is_busy, egui::Button::new("Refresh index")).clicked() { action = Some((1, None)); }
                        if ui.add_enabled(!is_busy, egui::Button::new("Validate project")).clicked() { action = Some((2, None)); }
                        if is_busy { ui.add(egui::Spinner::new()); }
                    });
                });
                ui.add_space(8.0);
                egui::CollapsingHeader::new("Mod sources")
                    .default_open(true)
                    .show(ui, |ui| {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Mod sources").size(18.0).strong());
                    egui::ComboBox::from_id_salt("studio-source")
                        .selected_text(&studio.source)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut studio.source, "Modrinth".into(), "Modrinth");
                            ui.selectable_value(&mut studio.source, "CurseForge".into(), "CurseForge");
                        });
                    });
                    if studio.source == "CurseForge" {
                        ui.label(dim("Searches CurseForge for compatible files and adds the selected release plus required dependencies to this Packwiz project."));
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut studio.curseforge_query)
                                .hint_text("CurseForge project/file URL, slug or ID"));
                            if ui.add_enabled(!is_busy && !studio.curseforge_query.trim().is_empty(), primary("Add mod")).clicked() {
                                action = Some((6, None));
                            }
                        });
                        ui.separator();
                        ui.label(RichText::new("CurseForge API credentials").strong());
                        ui.label(dim("Stored in your operating system's secure credential store, not in the project or launcher settings."));
                        ui.horizontal_wrapped(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut studio.curseforge_api_key_input)
                                .password(true)
                                .hint_text("Paste CurseForge API key")
                                .desired_width(320.0));
                            if ui.add_enabled(!studio.curseforge_api_key_input.trim().is_empty(), primary("Save securely")).clicked() {
                                match crate::secrets::set_curseforge_api_key(&studio.curseforge_api_key_input) {
                                    Ok(()) => {
                                        studio.curseforge_api_key_input.clear();
                                        studio.curseforge_key_configured = true;
                                        studio.message = Some((true, "CurseForge API key saved to the secure credential store.".into()));
                                    }
                                    Err(error) => studio.message = Some((false, format!("Could not save API key: {error:#}"))),
                                }
                            }
                            if studio.curseforge_key_configured && ui.button("Remove saved key").clicked() {
                                match crate::secrets::delete_curseforge_api_key() {
                                    Ok(()) => {
                                        studio.curseforge_key_configured = false;
                                        studio.message = Some((true, "Saved CurseForge API key removed.".into()));
                                    }
                                    Err(error) => studio.message = Some((false, format!("Could not remove API key: {error:#}"))),
                                }
                            }
                        });
                        ui.label(dim(if studio.curseforge_key_configured {
                            "A saved key is available. WADDON1_CURSEFORGE_API_KEY, if set, takes priority."
                        } else {
                            "No saved key detected. You can also provide WADDON1_CURSEFORGE_API_KEY in the launcher's environment."
                        }));
                    }
                });
                if studio.source == "Modrinth" {
                    ui.add_space(8.0);
                    egui::CollapsingHeader::new("Find mods on Modrinth")
                    .default_open(true)
                    .show(ui, |ui| {
                card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("Find mods on Modrinth").size(18.0).strong());
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut studio.query).hint_text("Search mods"));
                        if ui.add_enabled(!is_busy && !studio.searching, primary("Search")).clicked() {
                            action = Some((3, None));
                        }
                        if studio.searching { ui.add(egui::Spinner::new()); }
                    });
                    });
                    for hit in &studio.results {
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&hit.title).strong());
                                ui.label(dim(&hit.description));
                                ui.label(dim(&format!("{} downloads", compact(hit.downloads))));
                            });
                            if ui.add_enabled(!is_busy, egui::Button::new("Add + dependencies")).clicked() {
                                action = Some((4, Some(hit.project_id.clone())));
                            }
                        });
                    }
                    });
                }
                ui.add_space(8.0);
                egui::CollapsingHeader::new("Project maintenance and mod inventory")
                    .default_open(true)
                    .show(ui, |ui| {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Project maintenance").size(16.0).strong());
                    ui.label(dim("Runs directly in Rust. No external Packwiz executable is required."));
                    ui.label("Refresh index rebuilds the standard Packwiz index natively.");
                    ui.label("Validate checks the index and every indexed file.");
                    ui.label(dim("The .mrpack exporter downloads and embeds CurseForge files in overrides when the project permits third-party distribution. API keys are stored in the operating system credential store; WADDON1_CURSEFORGE_API_KEY can override the saved key."));
                    if let Some((success, message)) = &studio.message {
                        ui.colored_label(if *success { accent() } else { DANGER }, message);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!is_busy, egui::Button::new("Refresh mod list")).clicked() { action = Some((7, None)); }
                        if ui.add_enabled(!is_busy && !studio.update_checking, primary("Check for all updates")).clicked() { action = Some((16, None)); }
                        if studio.update_checking { ui.add(egui::Spinner::new()); ui.label(dim("Checking supported mod sources...")); }
                        if ui.add_enabled(!is_busy, egui::Button::new("Export .mrpack")).clicked() { action = Some((8, None)); }
                        if ui.add_enabled(!is_busy, egui::Button::new("Export CurseForge ZIP")).clicked() { action = Some((9, None)); }
                    });
                    });
                    if !studio.updates.is_empty() || !studio.update_errors.is_empty() {
                        ui.add_space(8.0);
                        ui.separator();
                        ui.label(RichText::new(format!("Available mod updates ({})", studio.updates.len())).strong());
                        ui.label(dim("Each update is optional. Accept or cancel every mod separately; pinned mods are excluded."));
                        for update in &studio.updates {
                            card().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(&update.detail).strong());
                                        ui.label(dim(&format!("{} · {}", update.source, update.file)));
                                        ui.label(format!("{}  →  {}", update.current_version, update.available_version));
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.add_enabled(!is_busy, primary("Update")).clicked() {
                                            action = Some((17, Some(format!("{}\n{}", update.file, update.available_id))));
                                        }
                                        if ui.add_enabled(!is_busy, egui::Button::new("Cancel")).clicked() {
                                            action = Some((18, Some(update.file.clone())));
                                        }
                                    });
                                });
                            });
                            ui.add_space(3.0);
                        }
                        if !studio.update_errors.is_empty() {
                            egui::CollapsingHeader::new(format!("{} mod update check(s) failed", studio.update_errors.len()))
                                .show(ui, |ui| {
                                    for error in &studio.update_errors {
                                        ui.colored_label(DANGER, error);
                                    }
                                });
                        }
                    }
                    ui.separator();
                    ui.label(RichText::new(format!("Mods in this Packwiz project ({})", studio.inventory.len())).strong());
                    if studio.inventory.is_empty() {
                        ui.label(dim("No indexed mods found. Add a mod or refresh the mod list."));
                    }
                    for item in &mut studio.inventory {
                        card().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                self.icons.show(ui, item.icon_url.as_deref(), &item.detail, 44.0);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&item.detail).strong());
                                    ui.add(egui::Label::new(dim(&format!("{} · {}", item.source, item.file))).truncate());
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if item.pinned {
                                        ui.colored_label(accent(), "Pinned");
                                    }
                                });
                            });

                            if item.source != studio.source && matches!(item.source.as_str(), "Modrinth" | "CurseForge") {
                                ui.add_space(6.0);
                                ui.separator();
                                ui.label(RichText::new(format!("Migrate to {}", studio.source)).strong());
                                ui.label(dim("Enter the exact destination project ID. Check that it is the same mod and supports this pack's Minecraft version and loader."));
                                ui.horizontal_wrapped(|ui| {
                                    let migration_id = studio.migration_ids.entry(item.file.clone()).or_default();
                                    ui.add(egui::TextEdit::singleline(migration_id)
                                        .desired_width(190.0)
                                        .hint_text(if studio.source == "Modrinth" { "Modrinth project ID" } else { "CurseForge project ID" }));
                                    if ui.add_enabled(!is_busy && !migration_id.trim().is_empty(), primary("Migrate safely")).clicked() {
                                        action = Some((15, Some(format!("{}\n{}\n{}", item.file, studio.source, migration_id.trim()))));
                                    }
                                });
                            }
                            let has_version_controls = item.source != "Packwiz URL" && item.source != "Local file";
                            if item.source == "CurseForge" {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui.add_enabled(!is_busy, egui::Button::new("Browse versions")).clicked() {
                                        action = Some((13, Some(item.file.clone())));
                                    }
                                    if !item.available_versions.is_empty() {
                                        let mod_file = item.file.clone();
                                        egui::ComboBox::from_id_salt(("curseforge-version", &item.file))
                                            .selected_text(item.available_versions.iter().find(|v| v.id == item.version_id)
                                                .map(|v| v.label.as_str()).unwrap_or("Choose a release"))
                                            .width(240.0)
                                            .show_ui(ui, |ui| {
                                                for version in &item.available_versions {
                                                    let selected = ui.selectable_value(
                                                        &mut item.version_id, version.id.clone(), &version.label
                                                    );
                                                    if selected.clicked() {
                                                        action = Some((10, Some(format!("{}\n{}", mod_file, version.id))));
                                                    }
                                                }
                                            });
                                    }
                                    if item.versions_has_more {
                                        let next_page = item.versions_page + 1;
                                        if ui.add_enabled(!is_busy, egui::Button::new("Load more")).clicked() {
                                            action = Some((14, Some(format!("{}\n{}", item.file, next_page))));
                                        }
                                    }
                                });
                            }

                            if has_version_controls {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(dim("Version ID"));
                                    ui.add(egui::TextEdit::singleline(&mut item.version_id)
                                        .desired_width(180.0)
                                        .hint_text("Enter version or file ID"));
                                    if ui.add_enabled(!is_busy && !item.version_id.trim().is_empty(), egui::Button::new("Set version")).clicked() {
                                        action = Some((10, Some(format!("{}\n{}", item.file, item.version_id.trim()))));
                                    }
                                    let label = if item.pinned { "Unpin" } else { "Pin version" };
                                    if ui.add_enabled(!is_busy, egui::Button::new(label)).clicked() {
                                        action = Some((11, Some(format!("{}\n{}", item.file, !item.pinned))));
                                    }
                                });
                            }
                        });
                        ui.add_space(4.0);
                    }
                });
            });
            });
        }
        if let Some((action, project_id)) = action {
            let studio = &mut self.packwiz_studio;
            let dir = std::path::PathBuf::from(studio.directory.trim());
            let name = studio.name.trim().to_string();
            let minecraft = studio.minecraft.trim().to_string();
            let author = (!studio.author.trim().is_empty()).then(|| studio.author.trim().to_string());
            let loader_name = studio.loader.clone();
            let loader_version = studio.loader_version.trim().to_string();
            let cf_query = studio.curseforge_query.trim().to_string();
            if action == 0 && (name.is_empty() || minecraft.is_empty() || (!loader_name.is_empty() && loader_version.is_empty())) {
                self.status = "Enter a pack name, Minecraft version, and loader version.".into();
                return;
            }
            if matches!(action, 3 | 4 | 6 | 15 | 16) && loader_name.is_empty() {
                self.status = "Select a mod loader before searching for mods.".into();
                return;
            }
            match action {
                0 => {
                    self.busy = true;
                    self.handle.spawn(async move {
                        let result = tokio::task::spawn_blocking(move || {
                            crate::packwiz::init(&dir, &name, &minecraft,
                                (!loader_name.is_empty()).then_some((loader_name.as_str(), loader_version.as_str())),
                                author.as_deref())
                                .map(|_| format!("Created Packwiz project in {}", dir.display()))
                                .map_err(|e| format!("{e:#}"))
                        }).await.unwrap_or_else(|e| Err(format!("Packwiz task failed: {e}")));
                        events::emit(Event::TaskDone(result));
                    });
                }
                1 | 2 => {
                    self.busy = true;
                    self.handle.spawn(async move {
                        let result = if action == 1 {
                            crate::packwiz::refresh_with_packwiz(&dir).await
                        } else {
                            tokio::task::spawn_blocking(move || {
                                crate::packwiz::validate(&dir)
                                    .map(|n| format!("Packwiz project valid: {n} indexed file(s)"))
                            }).await.unwrap_or_else(|e| Err(anyhow::anyhow!("Packwiz validation task failed: {e}")))
                        }.map_err(|e| format!("{e:#}"));
                        events::emit(Event::PackwizDone(result));
                    });
                }
                3 => {
                    let query = studio.query.trim().to_string();
                    let loader = loader_name;
                    studio.searching = true;
                    studio.message = None;
                    self.handle.spawn(async move {
                        match crate::mods::search_mods(&query, &minecraft, &loader).await {
                            Ok(hits) => events::emit(Event::PackwizHits(hits)),
                            Err(error) => events::emit(Event::PackwizDone(Err(format!("{error:#}")))),
                        }
                    });
                }
                5 => {
                    let mc = minecraft.clone();
                    let loader = loader_name.clone();
                    studio.loader_versions_loading = true;
                    studio.message = None;
                    self.handle.spawn(async move {
                        match crate::loaders::available_versions(&loader, &mc).await {
                            Ok(versions) => events::emit(Event::PackwizLoaderVersions { mc, loader, versions, error: None }),
                            Err(error) => events::emit(Event::PackwizLoaderVersions { mc, loader, versions: Vec::new(), error: Some(format!("{error:#}")) }),
                        }
                    });
                }
                4 => {
                    let project_id = project_id.unwrap_or_default();
                    self.busy = true;
                    studio.message = None;
                    self.handle.spawn(async move {
                        let result = crate::packwiz::add_modrinth_project(&dir, &project_id)
                            .await.map_err(|e| format!("{e:#}"));
                        events::emit(Event::PackwizDone(result));
                    });
                }
                6 => {
                    if cf_query.is_empty() {
                        studio.message = Some((false, "Enter a CurseForge URL, slug, ID or search phrase.".into()));
                        return;
                    }
                    self.busy = true;
                    self.handle.spawn(async move {
                        let result = crate::packwiz::add_curseforge_mod(&dir, &cf_query)
                            .await.map_err(|e| format!("{e:#}"));
                        events::emit(Event::PackwizDone(result));
                    });
                }
                7 => {
                    self.busy = true;
                    self.handle.spawn(async move {
                        let result = crate::packwiz::refresh_inventory(&dir).await
                            .map_err(|e| format!("{e:#}"));
                        match result {
                            Ok(items) => events::emit(Event::PackwizInventory(items)),
                            Err(error) => events::emit(Event::PackwizDone(Err(error))),
                        }
                    });
                }
                8 | 9 => {
                    let Some(destination) = rfd::FileDialog::new()
                        .set_file_name(if action == 8 { "modpack.mrpack" } else { "modpack.zip" })
                        .save_file() else { return; };
                    studio.message = Some((true, if action == 8 { "Starting .mrpack export…".into() } else { "Starting CurseForge export…".into() }));
                    self.busy = true;
                    self.handle.spawn(async move {
                        let result = if action == 8 {
                            crate::packwiz::export_mrpack(&dir, &destination).await
                        } else {
                            crate::packwiz::export_curseforge(&dir, &destination).await
                        }.map_err(|e| format!("{e:#}"));
                        events::emit(Event::PackwizDone(result));
                    });
                }
                10 => {
                    let payload = project_id.unwrap_or_default();
                    let Some((file, version)) = payload.split_once('\n') else {
                        studio.message = Some((false, "Choose a mod and enter its version ID.".into()));
                        return;
                    };
                    let file = file.to_string();
                    let version = version.to_string();
                    self.busy = true;
                    self.handle.spawn(async move {
                        let result = crate::packwiz::set_mod_version(&dir, &file, &version)
                            .await.map_err(|e| format!("{e:#}"));
                        events::emit(Event::PackwizDone(result));
                    });
                }
                11 => {
                    let payload = project_id.unwrap_or_default();
                    let Some((file, pinned)) = payload.split_once('\n') else { return; };
                    let file = file.to_string();
                    let pinned = pinned == "true";
                    self.busy = true;
                    self.handle.spawn(async move {
                        let result = tokio::task::spawn_blocking(move || {
                            crate::packwiz::set_mod_pinned(&dir, &file, pinned)
                        }).await.unwrap_or_else(|e| Err(anyhow::anyhow!("pin operation failed: {e}")))
                            .map_err(|e| format!("{e:#}"));
                        events::emit(Event::PackwizDone(result));
                    });
                }
                16 => {
                    self.busy = true;
                    studio.update_checking = true;
                    studio.updates.clear();
                    studio.update_errors.clear();
                    studio.message = Some((true, "Checking supported mod sources for updates...".into()));
                    self.handle.spawn(async move {
                        match crate::packwiz::check_studio_updates(&dir).await {
                            Ok((updates, errors)) => events::emit(Event::PackwizUpdates { updates, errors }),
                            Err(error) => events::emit(Event::PackwizUpdates {
                                updates: Vec::new(),
                                errors: vec![format!("{error:#}")],
                            }),
                        }
                    });
                }
                17 => {
                    let payload = project_id.unwrap_or_default();
                    let Some((file, version_id)) = payload.split_once('\n') else {
                        studio.message = Some((false, "The selected mod update is invalid.".into()));
                        return;
                    };
                    let file = file.to_string();
                    let version_id = version_id.to_string();
                    self.busy = true;
                    studio.message = Some((true, format!("Applying update to {}...", file)));
                    self.handle.spawn(async move {
                        let result = crate::packwiz::apply_studio_mod_update(&dir, &file, &version_id).await
                            .map_err(|error| format!("{error:#}"));
                        events::emit(Event::PackwizModUpdate { file, result });
                    });
                }
                18 => {
                    let file = project_id.unwrap_or_default();
                    studio.updates.retain(|update| update.file != file);
                }
                13 | 14 => {
                    let payload = project_id.unwrap_or_default();
                    let (file, page) = if action == 13 {
                        (payload, 0usize)
                    } else if let Some((file, page)) = payload.split_once('\n') {
                        match page.parse::<usize>() {
                            Ok(page) => (file.to_string(), page),
                            Err(_) => {
                                studio.message = Some((false, "Invalid CurseForge release page.".into()));
                                return;
                            }
                        }
                    } else {
                        studio.message = Some((false, "Choose a mod before loading more releases.".into()));
                        return;
                    };
                    self.busy = true;
                    self.handle.spawn(async move {
                        match crate::packwiz::curseforge_mod_versions(&dir, &file, page).await {
                            Ok((versions, has_more)) => events::emit(Event::PackwizVersions { file, page, versions, has_more, error: None }),
                            Err(error) => events::emit(Event::PackwizVersions { file, page, versions: Vec::new(), has_more: false, error: Some(format!("{error:#}")) }),
                        }
                    });
                }
                15 => {
                    let payload = project_id.unwrap_or_default();
                    let mut parts = payload.splitn(3, '\n');
                    let file = parts.next().unwrap_or_default().to_string();
                    let target = parts.next().unwrap_or_default().to_string();
                    let target_id = parts.next().unwrap_or_default().to_string();
                    if file.is_empty() || target.is_empty() || target_id.trim().is_empty() {
                        studio.message = Some((false, "Select a mod and enter an exact destination project ID.".into()));
                        return;
                    }
                    self.busy = true;
                    studio.message = Some((true, format!("Migrating to {target}. The original entry will remain until the replacement is verified…")));
                    self.handle.spawn(async move {
                        let result = crate::packwiz::migrate_studio_mod(&dir, &file, &target, &target_id).await
                            .map_err(|e| format!("{e:#}"));
                        match result {
                            Ok(message) => {
                                events::emit(Event::PackwizDone(Ok(message)));
                                match crate::packwiz::refresh_inventory(&dir).await {
                                    Ok(items) => events::emit(Event::PackwizInventory(items)),
                                    Err(error) => events::emit(Event::PackwizDone(Err(format!("Migration succeeded, but inventory refresh failed: {error:#}")))),
                                }
                            }
                            Err(error) => events::emit(Event::PackwizDone(Err(error))),
                        }
                    });
                }
                _ => {}
            }
        }
    }

}
