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
                self.tab = Tab::Featured;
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

    pub(super) fn load_minecraft_studio_ui(&mut self) {
        if self.minecraft_studio_ui_loading || self.minecraft_studio_ui.is_some() {
            return;
        }
        self.minecraft_studio_ui_loading = true;
        self.minecraft_studio_ui_error = None;
        let handle = self.handle.clone();
        let root = crate::util::root();
        std::thread::spawn(move || {
            let result = handle.block_on(crate::module_system::minecraft_client::describe_studio_ui(&root))
                .map_err(|error| format!("{error:#}"))
                .and_then(|value| value.ok_or_else(|| "Minecraft module is not installed or its required permission has not been approved.".to_owned()));
            events::emit(Event::MinecraftStudioUi(result));
        });
    }

    pub(super) fn refresh_module_inventory(&mut self) {
        match crate::module_system::manager::installed_modules(&crate::util::root()) {
            Ok(report) => {
                let count = report.modules.len();
                let issues = report.issues.len();
                self.module_report = Some(report);
                self.module_status = if issues == 0 {
                    format!("{count} installed module version(s).")
                } else {
                    format!("{count} installed module version(s); {issues} issue(s) need attention.")
                };
            }
            Err(error) => {
                self.module_report = None;
                self.module_status = format!("Could not scan installed modules: {error:#}");
            }
        }
        self.module_ui_report = None;
        self.module_ui_registry = crate::module_system::ui_registry::UiContributionRegistry::default();
        self.refresh_module_ui();
    }

    /// Refresh all enabled modules' declarative UI through the generic host
    /// protocol. Individual module failures are retained in the discovery report.
    pub(super) fn refresh_module_ui(&mut self) {
        if self.module_ui_loading {
            return;
        }
        self.module_ui_loading = true;
        let handle = self.handle.clone();
        let root = crate::util::root();
        std::thread::spawn(move || {
            let result = handle.block_on(crate::module_system::module_client::discover_ui_contributions(&root))
                .map_err(|error| format!("{error:#}"));
            events::emit(Event::ModuleUiDiscovered(result));
        });
    }

    pub(super) fn refresh_module_catalogue(&mut self) {
        if self.module_catalogue_loading {
            return;
        }
        self.module_catalogue_loading = true;
        self.module_status = "Loading the official module catalogue…".into();
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let result = handle.block_on(crate::module_system::catalogue::fetch_official_catalogue())
                .map_err(|error| format!("{error:#}"));
            events::emit(Event::ModuleCatalogue(result));
        });
    }

    pub(super) fn preview_module_release(&mut self, module_id: String, version: String, metadata_url: String) {
        if self.module_preview_loading {
            return;
        }
        self.module_preview_loading = true;
        self.module_preview = None;
        self.module_status = format!("Fetching {module_id} {version} metadata…");
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let result = handle.block_on(async move {
                let release = crate::module_system::release::fetch_release(&metadata_url).await?;
                if release.module_id != module_id || release.version != version {
                    anyhow::bail!("catalogue entry and release metadata identity/version do not match");
                }
                let (os, architecture) = crate::module_system::release::current_platform();
                if release.asset_for(os, architecture).is_none() {
                    anyhow::bail!("this release has no package for the current platform");
                }
                let bytes = crate::util::get_bytes_capped(&release.manifest_url, 1024 * 1024).await?;
                let manifest: crate::module_system::manifest::ModuleManifest =
                    serde_json::from_slice(&bytes).map_err(|error| anyhow::anyhow!("module manifest is invalid JSON: {error}"))?;
                manifest.validate().map_err(anyhow::Error::msg)?;
                if manifest.id != release.module_id || manifest.version != release.version {
                    anyhow::bail!("release metadata and manifest identity/version do not match");
                }
                if !manifest.targets.iter().any(|target| target.os == os && target.architecture == architecture) {
                    anyhow::bail!("module manifest does not declare support for the current platform");
                }
                Ok((release, manifest))
            }).map_err(|error| format!("{error:#}"));
            events::emit(Event::ModuleReleasePreview(result));
        });
    }

    pub(super) fn install_module_release(
        &mut self,
        release: crate::module_system::release::ModuleRelease,
        manifest: crate::module_system::manifest::ModuleManifest,
        selected: Vec<crate::module_system::manifest::ModulePermission>,
    ) {
        if self.module_install_loading {
            return;
        }
        let root = crate::util::root();
        if let Err(error) = crate::module_system::permissions::PermissionStore::load(&root)
            .and_then(|mut store| store.set_permissions(&manifest, &selected, &root))
        {
            self.module_status = format!("Could not save permission approvals: {error:#}");
            self.push_log(format!("Module permission approval error: {error:#}"));
            return;
        }
        self.module_install_loading = true;
        self.module_status = format!("Downloading and verifying {} {}…", release.module_id, release.version);
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let result = handle.block_on(crate::module_system::installer::install_module(&release, &root))
                .map(|path| path.display().to_string())
                .map_err(|error| format!("{error:#}"));
            events::emit(Event::ModuleInstalled(result));
        });
    }

    pub(super) fn modules_tab(&mut self, ui: &mut egui::Ui) {
        let mut refresh_catalogue = false;
        page_header(ui, "Modules", "Discover and manage independently installed game modules", |ui| {
            if ui.add_enabled(!self.module_catalogue_loading, egui::Button::new("Refresh catalogue")).clicked() {
                refresh_catalogue = true;
            }
            if ui.add_enabled(!self.module_catalogue_loading, egui::Button::new("Check for module updates")).clicked() {
                refresh_catalogue = true;
            }
            if ui.button("Refresh installed").clicked() {
                self.refresh_module_inventory();
            }
        });
        if refresh_catalogue {
            self.refresh_module_catalogue();
        }
        if self.module_ui_report.is_none() && !self.module_ui_loading {
            self.refresh_module_ui();
        }
        ui.label(dim("Modules extend Ferrum with support for individual games. The host remains usable without any modules installed."));
        ui.add_space(10.0);

        if self.module_catalogue_loading {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new());
                ui.label("Fetching the official catalogue…");
            });
        }
        if let Some(catalogue) = self.module_catalogue.as_ref() {
            let catalogue_name = catalogue.name.clone();
            let catalogue_description = catalogue.description.clone();
            if catalogue.modules.is_empty() {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("No modules have been published yet").strong());
                    ui.label(dim("The official repository is connected, but its catalogue is currently empty. Minecraft will be the first official module."));
                });
            }
            let modules: Vec<_> = catalogue.modules.iter().map(|module| {
                let versions: Vec<(String, String)> = catalogue.available_versions(&module.id)
                    .map(|version| (version.version.clone(), version.release_metadata.clone())).collect();
                (module.id.clone(), module.name.clone(), module.description.clone(),
                 module.homepage.clone(), module.source.clone(), versions)
            }).collect();
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(catalogue_name).strong());
                if !catalogue_description.is_empty() {
                    ui.label(dim(&catalogue_description));
                }
            });
            let mut preview_request: Option<(String, String, String)> = None;
            for (id, name, description, homepage, source, versions) in modules {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(name).size(17.0).strong());
                    ui.label(dim(&id));
                    ui.label(&description);
                    if versions.is_empty() {
                        ui.label(dim("No currently available versions."));
                    } else {
                        ui.label(RichText::new("Available versions").strong());
                        ui.horizontal_wrapped(|ui| {
                            for (version, metadata_url) in &versions {
                                if ui.button(format!("Review {version}")).clicked() {
                                    preview_request = Some((id.clone(), version.clone(), metadata_url.clone()));
                                }
                            }
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        if let Some(url) = homepage.as_deref()
                            && ui.link("Homepage").clicked()
                        {
                            open_url(url);
                        }
                        if let Some(url) = source.as_deref()
                            && ui.link("Source").clicked()
                        {
                            open_url(url);
                        }
                    });
                });
                ui.add_space(8.0);
            }
            if let Some((id, version, url)) = preview_request {
                self.preview_module_release(id, version, url);
            }
        } else if !self.module_catalogue_loading {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label("The module catalogue has not been loaded.");
                if ui.button("Load official catalogue").clicked() {
                    refresh_catalogue = true;
                }
            });
        }
        if refresh_catalogue && !self.module_catalogue_loading {
            self.refresh_module_catalogue();
        }

        if self.module_preview_loading {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new());
                ui.label("Validating release metadata and manifest…");
            });
        }
        let mut install_request: Option<(
            crate::module_system::release::ModuleRelease,
            crate::module_system::manifest::ModuleManifest,
            Vec<crate::module_system::manifest::ModulePermission>,
        )> = None;
        if let Some((release, manifest)) = self.module_preview.as_ref() {
            let release_version = release.version.clone();
            let module_name = manifest.name.clone();
            let module_id = manifest.id.clone();
            let module_description = manifest.description.clone();
            let minimum_core = manifest.core_compatibility.minimum_version.clone();
            let maximum_core = manifest.core_compatibility.maximum_version.clone();
            let entrypoint = manifest.entrypoint.clone();
            let permissions: Vec<_> = manifest.permissions.iter().map(|declaration| {
                (declaration.permission, declaration.reason.clone())
            }).collect();
            let has_signature = release.asset_for(
                crate::module_system::release::current_platform().0,
                crate::module_system::release::current_platform().1
            ).and_then(|asset| asset.signature_url.as_ref()).is_some();
            let mut save_permission_choices = false;
            let mut install_release = false;
            let mut dismiss_preview = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(format!("Release review: {module_name} {release_version}")).strong());
                ui.label(dim(&module_id));
                if !module_description.is_empty() {
                    ui.label(&module_description);
                }
                ui.label(format!("Ferrum Core compatibility: {} to {}", minimum_core,
                    maximum_core.as_deref().unwrap_or("no upper limit")));
                ui.label(format!("Entrypoint: {entrypoint}"));
                ui.label(if has_signature {
                    "A signature URL is supplied, but signature verification is not implemented."
                } else {
                    "No package signature is supplied. SHA-256 verifies integrity, not publisher identity."
                });
                ui.separator();
                ui.label(RichText::new("Permission approvals").strong());
                if permissions.is_empty() {
                    ui.label("This release declares no permissions.");
                } else {
                    ui.label(dim("Select only the access this module needs. Unchecked permissions will not be approved."));
                    for (permission, reason) in &permissions {
                        let label = match permission {
                            crate::module_system::manifest::ModulePermission::ReadGameDirectory => "Read game directory",
                            crate::module_system::manifest::ModulePermission::WriteGameDirectory => "Write game directory",
                            crate::module_system::manifest::ModulePermission::ReadModuleData => "Read module data",
                            crate::module_system::manifest::ModulePermission::WriteModuleData => "Write module data",
                            crate::module_system::manifest::ModulePermission::NetworkAccess => "Network access",
                            crate::module_system::manifest::ModulePermission::LaunchGameProcess => "Launch game process",
                            crate::module_system::manifest::ModulePermission::UseStoredCredentials => "Use stored credentials",
                        };
                        let mut selected = self.module_permission_selection.contains(permission);
                        if ui.checkbox(&mut selected, label).changed() {
                            if selected {
                                self.module_permission_selection.insert(*permission);
                            } else {
                                self.module_permission_selection.remove(permission);
                            }
                        }
                        ui.label(dim(reason));
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Save permission choices").clicked() {
                        save_permission_choices = true;
                    }
                    if ui.add_enabled(!self.module_install_loading, egui::Button::new("Approve selected permissions and install")).clicked() {
                        install_release = true;
                    }
                    if ui.button("Dismiss review").clicked() {
                        dismiss_preview = true;
                    }
                });
                ui.label(dim("Installation verifies the package SHA-256 and packaged manifest before publishing files. Publisher signature verification is not implemented; review the publisher and source before installing."));
            });
            if install_release {
                install_request = Some((
                    release.clone(),
                    manifest.clone(),
                    self.module_permission_selection.iter().copied().collect(),
                ));
            }
            if save_permission_choices {
                let selected: Vec<_> = self.module_permission_selection.iter().copied().collect();
                match crate::module_system::permissions::PermissionStore::load(&crate::util::root())
                    .and_then(|mut store| store.set_permissions(manifest, &selected, &crate::util::root()))
                {
                    Ok(()) => self.module_status = format!(
                        "Saved {} permission approval(s) for {module_id} {release_version}. No files were installed.",
                        selected.len()
                    ),
                    Err(error) => {
                        self.module_status = format!("Could not save permission choices: {error:#}");
                        self.push_log(format!("Module permission approval error: {error:#}"));
                    }
                }
            }
            if dismiss_preview {
                self.module_preview = None;
                self.module_permission_selection.clear();
            }
        }
        if let Some((release, manifest, selected)) = install_request {
            self.install_module_release(release, manifest, selected);
        }
        if self.module_install_loading {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new());
                ui.label("Installing module package…");
            });
        }
        if !self.module_status.is_empty() {
            ui.label(&self.module_status);
        }

        if let Some((module_id, version)) = self.module_remove_confirm.clone() {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Remove module version?").strong());
                ui.label(format!("{module_id} · {version}"));
                ui.label(dim("This deletes only the selected installed version. Other versions are kept."));
                ui.horizontal(|ui| {
                    if ui.add(danger("Remove version")).clicked() {
                        match crate::module_system::manager::remove_module_version(
                            &crate::util::root(), &module_id, &version
                        ) {
                            Ok(()) => self.module_status = format!("Removed {module_id} {version}."),
                            Err(error) => self.module_status = format!("Removal failed: {error:#}"),
                        }
                        self.module_remove_confirm = None;
                        self.refresh_module_inventory();
                    }
                    if ui.button("Cancel").clicked() {
                        self.module_remove_confirm = None;
                    }
                });
            });
            ui.add_space(8.0);
        }

        let Some(report) = self.module_report.as_ref() else {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label("Module inventory is not available.");
                if ui.button("Try again").clicked() {
                    self.refresh_module_inventory();
                }
            });
            return;
        };

        if report.modules.is_empty() && report.issues.is_empty() {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("No modules installed").strong());
                ui.label(dim("Browse the official catalogue above, review a release and install a module. Ferrum Core also works with no modules installed."));
            });
        }

        let lifecycle_root = crate::util::root();
        let mut lifecycle = match crate::module_system::lifecycle::ModuleLifecycleStore::load(&lifecycle_root) {
            Ok(store) => store,
            Err(error) => {
                self.module_status = format!("Could not load module activation state: {error:#}");
                return;
            }
        };
        let modules: Vec<_> = report.modules.iter().map(|module| {
            let update = self.module_catalogue.as_ref().and_then(|catalogue| {
                catalogue.available_versions(&module.manifest.id)
                    .filter(|candidate| module_version_is_newer(&candidate.version, &module.manifest.version))
                    .max_by(|a, b| compare_module_versions(&a.version, &b.version))
                    .map(|candidate| (candidate.version.clone(), candidate.release_metadata.clone()))
            });
            (
                module.manifest.id.clone(),
                module.manifest.name.clone(),
                module.manifest.version.clone(),
                module.manifest.description.clone(),
                lifecycle.is_enabled(&module.manifest.id).unwrap_or(true),
                module.manifest.permissions.iter().map(|permission| {
                    format!("{:?}: {}", permission.permission, permission.reason)
                }).collect::<Vec<_>>(),
                update,
            )
        }).collect();
        let mut activation_change: Option<(String, bool)> = None;
        let mut update_request: Option<(String, String, String)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            gutter(ui);
            for (id, name, version, description, mut enabled, permissions, update) in modules {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(name).size(17.0).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(dim(&format!("v{version}")));
                        });
                    });
                    ui.label(dim(&id));
                    if !description.is_empty() {
                        ui.label(&description);
                    }
                    if let Some((available_version, metadata_url)) = update.as_ref() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("Update available: {available_version}")).color(accent()).strong());
                            if ui.button("Review update").clicked() {
                                update_request = Some((id.clone(), available_version.clone(), metadata_url.clone()));
                            }
                        });
                    }
                    if ui.checkbox(&mut enabled, "Module enabled").changed() {
                        activation_change = Some((id.clone(), enabled));
                    }
                    if !enabled {
                        ui.label(dim("Disabled modules cannot receive RPC requests or contribute active module UI."));
                    }
                    if !permissions.is_empty() {
                        ui.collapsing("Declared permissions", |ui| {
                            for permission in &permissions {
                                ui.label(permission);
                            }
                        });
                    } else {
                        ui.label(dim("No permissions declared."));
                    }
                    ui.add_space(5.0);
                    if ui.add(danger("Uninstall version")).clicked() {
                        self.module_remove_confirm = Some((id.clone(), version.clone()));
                    }
                });
                ui.add_space(8.0);
            }
            if let Some(report) = self.module_report.as_ref() {
                for issue in &report.issues {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("Installation issue").color(WARN).strong());
                        ui.label(issue.path.display().to_string());
                        ui.label(dim(&issue.message));
                    });
                    ui.add_space(6.0);
                }
            }
        });
        if let Some((module_id, version, metadata_url)) = update_request {
            self.preview_module_release(module_id, version, metadata_url);
        }
        if let Some((module_id, enabled)) = activation_change {
            match crate::module_system::manager::set_module_enabled(&lifecycle_root, &module_id, enabled) {
                Ok(()) => self.module_status = format!(
                    "{} {module_id}.",
                    if enabled { "Enabled" } else { "Disabled" }
                ),
                Err(error) => self.module_status = format!("Could not change module state: {error:#}"),
            }
            self.module_ui_report = None;
            self.module_ui_registry = crate::module_system::ui_registry::UiContributionRegistry::default();
            self.refresh_module_inventory();
        }

        ui.add_space(12.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.heading("Installed module interfaces");
            if self.module_ui_loading { ui.spinner(); }
            if ui.small_button("Refresh interfaces").clicked() {
                self.module_ui_report = None;
                self.module_ui_registry = crate::module_system::ui_registry::UiContributionRegistry::default();
                self.refresh_module_ui();
            }
        });
        if let Some(report) = &self.module_ui_report {
            ui.label(dim(&format!(
                "{} interface(s) loaded; {} disabled module(s) skipped.",
                report.registered, report.disabled
            )));
            for issue in &report.issues {
                ui.colored_label(WARN, issue);
            }
        }
        let contributions: Vec<_> = self.module_ui_registry.iter()
            .map(|(_, contribution)| contribution.clone())
            .collect();
        for contribution in contributions {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(&contribution.module_id).strong());
                let statuses = std::collections::HashMap::new();
                let actions = super::module_ui::render(ui, &contribution, &statuses);
                if let Some((action_id, action)) = actions.into_iter().next() {
                    let root = crate::util::root();
                    self.module_status = format!("Running module action: {}", action.method);
                    let handle = self.handle.clone();
                    std::thread::spawn(move || {
                        let result = handle.block_on(crate::module_system::module_client::dispatch_ui_action(
                            &root, &contribution, &action
                        )).map_err(|error| format!("{error:#}"));
                        events::emit(Event::ModuleUiAction(result.map(|value| (action_id.clone(), value))));
                    });
                }
            });
            ui.add_space(8.0);
        }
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
        ui.label(RichText::new("ACTIVE MODULE").size(10.0).color(DIM).strong());
        let available_modules: Vec<String> = self.module_ui_registry.iter()
            .map(|(id, _)| id.to_owned()).collect();
        if self.active_module.as_ref().is_none_or(|id| !available_modules.contains(id)) {
            self.active_module = available_modules.first().cloned();
            self.active_module_screen = None;
        }
        if available_modules.is_empty() {
            ui.label(dim("No enabled modules loaded"));
        } else {
            for module_id in &available_modules {
                let selected = self.active_module.as_ref() == Some(module_id);
                if nav_item(ui, selected && self.tab == Tab::ActiveModule, module_id, 0).clicked() {
                    self.active_module = Some(module_id.clone());
                    self.active_module_screen = None;
                    self.tab = Tab::ActiveModule;
                }
                if selected && let Some(contribution) = self.module_ui_registry.get(module_id) {
                    for screen in &contribution.screens {
                        let screen_selected = self.tab == Tab::ActiveModule
                            && self.active_module_screen.as_deref() == Some(screen.id.as_str());
                        if ui.selectable_label(screen_selected, format!("   {}", screen.title)).clicked() {
                            self.active_module = Some(module_id.clone());
                            self.active_module_screen = Some(screen.id.clone());
                            self.tab = Tab::ActiveModule;
                        }
                    }
                }
            }
        }
        ui.add_space(12.0);
        ui.separator();
        if nav_item(ui, self.tab == Tab::Modules, "Modules", 0).clicked() {
            self.tab = Tab::Modules;
            if self.module_report.is_none() { self.refresh_module_inventory(); }
            if self.module_catalogue.is_none() && !self.module_catalogue_loading {
                self.refresh_module_catalogue();
            }
        }
        if nav_item(ui, self.tab == Tab::Account, "Launcher Settings", 0).clicked() {
            self.tab = Tab::Account;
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

    pub(super) fn active_module_tab(&mut self, ui: &mut egui::Ui) {
        let Some(module_id) = self.active_module.clone() else {
            page_header(ui, "No active module", "Install and enable a module from the Modules page", |_| {});
            return;
        };
        let Some(contribution) = self.module_ui_registry.get(&module_id).cloned() else {
            page_header(ui, "Module unavailable", &module_id, |_| {});
            ui.label(dim("Refresh the module list or enable an installed module."));
            return;
        };
        let screen = self.active_module_screen.as_deref()
            .and_then(|id| contribution.screens.iter().find(|screen| screen.id == id))
            .or_else(|| contribution.screens.first());
        let Some(screen) = screen.cloned() else {
            page_header(ui, &module_id, "This module has not contributed any screens yet", |_| {});
            return;
        };
        page_header(ui, &screen.title, &module_id, |_| {});
        let selected_contribution = crate::module_system::protocol::UiContribution {
            schema_version: contribution.schema_version,
            module_id: contribution.module_id.clone(),
            screens: vec![screen],
        };
        let actions = super::module_ui::render(ui, &selected_contribution, &self.module_ui_status);
        if let Some((action_id, action)) = actions.into_iter().next() {
            self.module_status = format!("Running module action: {}", action.method);
            let root = crate::util::root();
            let handle = self.handle.clone();
            std::thread::spawn(move || {
                let result = handle.block_on(crate::module_system::module_client::dispatch_ui_action(
                    &root, &selected_contribution, &action
                )).map_err(|error| format!("{error:#}"));
                events::emit(Event::ModuleUiAction(result.map(|value| (action_id, value))));
            });
        }
        if !self.module_status.is_empty() {
            ui.add_space(8.0);
            ui.label(dim(&self.module_status));
        }
    }

    pub(super) fn reload_minecraft_studio_project(&mut self) {
        let Some(path_text) = self.minecraft_studio_project_path.clone() else { return; };
        if self.minecraft_studio_project_loading { return; }
        self.minecraft_studio_project_loading = true;
        let handle = self.handle.clone();
        let root = crate::util::root();
        std::thread::spawn(move || {
            let result = handle.block_on(async move {
                let request = crate::module_system::minecraft::StudioProjectPathRequest { project_path: path_text.clone() };
                let opened = crate::module_system::minecraft_client::open_studio_project(&root, request.clone()).await?
                    .ok_or_else(|| anyhow::anyhow!("Minecraft module is unavailable or read permission has not been approved"))?;
                let validation = crate::module_system::minecraft_client::validate_studio_project(&root, request).await?
                    .ok_or_else(|| anyhow::anyhow!("Minecraft module did not return project validation"))?;
                let inventory = crate::module_system::minecraft_client::list_studio_mods(&root,
                    crate::module_system::minecraft::StudioModsListRequest { project_path: path_text }).await?
                    .ok_or_else(|| anyhow::anyhow!("Minecraft module did not return the project inventory"))?;
                Ok::<_, anyhow::Error>((opened, validation, inventory))
            }).map_err(|error| format!("{error:#}"));
            events::emit(Event::MinecraftStudioProject(result));
        });
    }

    /// Module-backed mod discovery and exact-version installation for the active Packwiz project.
    fn module_studio_sources(&mut self, ui: &mut egui::Ui) {
        let Some(project_path) = self.minecraft_studio_project_path.clone() else { return; };
        let studio = &mut self.packwiz_studio;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("Discover mods through the Minecraft module");
            ui.label(dim("Searches are filtered against this project's Minecraft version and loader. Adding a mod resolves required dependencies in the module."));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut studio.source, "Modrinth".to_owned(), "Modrinth");
                ui.selectable_value(&mut studio.source, "CurseForge".to_owned(), "CurseForge");
            });
            let mut do_search = false;
            if studio.source == "Modrinth" {
                ui.horizontal(|ui| {
                    ui.label("Search");
                    ui.text_edit_singleline(&mut studio.query);
                    if ui.add_enabled(!studio.module_searching && !studio.module_adding, egui::Button::new("Search Modrinth")).clicked() { do_search = true; }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.label("Search");
                    ui.text_edit_singleline(&mut studio.curseforge_query);
                    if ui.add_enabled(!studio.module_searching && !studio.module_adding, egui::Button::new("Search CurseForge")).clicked() { do_search = true; }
                });
                if !studio.curseforge_key_configured {
                    ui.label(dim("CurseForge requires an API key saved in Account & Settings. The key is supplied by Core and is not shown to the module UI."));
                }
            }
            let mut check_updates = false;
            if ui.button("Check managed-mod updates").clicked() && !studio.module_checking_updates && !studio.module_adding {
                check_updates = true;
            }
            if check_updates {
                studio.module_checking_updates = true;
                studio.module_modrinth_updates.clear();
                studio.module_curseforge_updates.clear();
                let source = studio.source.clone();
                let handle = self.handle.clone();
                let root = crate::util::root();
                let update_path = project_path.clone();
                std::thread::spawn(move || {
                    if source == "Modrinth" {
                        let result = handle.block_on(crate::module_system::minecraft_client::check_studio_modrinth_updates(&root,
                            crate::module_system::minecraft::StudioModrinthCheckUpdatesRequest { project_path: update_path }))
                            .map_err(|error| format!("{error:#}"))
                            .and_then(|value| value.ok_or_else(|| "Minecraft module is unavailable or update/network permissions are not approved".to_owned()));
                        events::emit(Event::MinecraftStudioModrinthUpdates(result));
                    } else {
                        let result = handle.block_on(crate::module_system::minecraft_client::check_studio_curseforge_updates(&root,
                            crate::module_system::minecraft::StudioCurseForgeCheckUpdatesRequest { project_path: update_path, api_key: String::new() }))
                            .map_err(|error| format!("{error:#}"))
                            .and_then(|value| value.ok_or_else(|| "Minecraft module is unavailable or CurseForge credential/network permissions are not approved".to_owned()));
                        events::emit(Event::MinecraftStudioCurseForgeUpdates(result));
                    }
                });
            }
            if studio.module_checking_updates { ui.horizontal(|ui| { ui.spinner(); ui.label("Checking for compatible updates…"); }); }
            if studio.source == "Modrinth" {
                for proposal in studio.module_modrinth_updates.clone() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{}: {} → {}", proposal.project_title, proposal.current_version_number.as_deref().unwrap_or(&proposal.current_version_id), proposal.available_version_number));
                        if ui.add_enabled(!studio.module_adding, egui::Button::new("Apply this update")).clicked() {
                            studio.module_adding = true;
                            let handle = self.handle.clone();
                            let root = crate::util::root();
                            let path = project_path.clone();
                            std::thread::spawn(move || {
                                let result = handle.block_on(crate::module_system::minecraft_client::apply_studio_modrinth_update(&root,
                                    crate::module_system::minecraft::StudioModrinthApplyUpdateRequest {
                                        project_path: path, metafile_path: proposal.metafile_path, project_id: proposal.project_id, version_id: proposal.available_version_id
                                    }))
                                    .map_err(|error| format!("{error:#}"))
                                    .and_then(|value| value.map(|r| r.message).ok_or_else(|| "Minecraft module is unavailable or write/network permissions are not approved".to_owned()));
                                events::emit(Event::MinecraftStudioModAdded(result));
                            });
                        }
                    });
                }
            } else {
                for proposal in studio.module_curseforge_updates.clone() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{}: {} → {}", proposal.project_name, proposal.current_file_name, proposal.available_display_name));
                        if ui.add_enabled(!studio.module_adding, egui::Button::new("Apply this update")).clicked() {
                            studio.module_adding = true;
                            let handle = self.handle.clone();
                            let root = crate::util::root();
                            let path = project_path.clone();
                            std::thread::spawn(move || {
                                let result = handle.block_on(crate::module_system::minecraft_client::apply_studio_curseforge_update(&root,
                                    crate::module_system::minecraft::StudioCurseForgeApplyUpdateRequest {
                                        project_path: path, metafile_path: proposal.metafile_path, project_id: proposal.project_id, file_id: proposal.available_file_id, api_key: String::new()
                                    }))
                                    .map_err(|error| format!("{error:#}"))
                                    .and_then(|value| value.map(|r| r.message).ok_or_else(|| "Minecraft module is unavailable or CurseForge credential/write/network permissions are not approved".to_owned()));
                                events::emit(Event::MinecraftStudioModAdded(result));
                            });
                        }
                    });
                }
            }
            if studio.module_searching || studio.module_loading_versions || studio.module_adding {
                ui.horizontal(|ui| { ui.spinner(); ui.label(if studio.module_adding { "Adding mod and resolving dependencies…" } else if studio.module_loading_versions { "Loading compatible versions…" } else { "Searching…" }); });
            }
            if do_search {
                studio.module_searching = true;
                studio.module_modrinth_results.clear();
                studio.module_curseforge_results.clear();
                let handle = self.handle.clone();
                let root = crate::util::root();
                let query = if studio.source == "Modrinth" { studio.query.trim().to_owned() } else { studio.curseforge_query.trim().to_owned() };
                let source = studio.source.clone();
                let event_source = source.clone();
                let search_path = project_path.clone();
                std::thread::spawn(move || {
                    if event_source == "Modrinth" {
                        let result = handle.block_on(async move {
                            crate::module_system::minecraft_client::search_studio_modrinth(&root,
                                crate::module_system::minecraft::StudioModrinthSearchRequest { project_path: search_path, query, limit: 30 })
                                .await?.ok_or_else(|| anyhow::anyhow!("Minecraft module is unavailable or network/read permissions are not approved"))
                        }).map_err(|error| format!("{error:#}"));
                        events::emit(Event::MinecraftStudioModrinthSearch(result));
                    } else {
                        let result = handle.block_on(async move {
                            crate::module_system::minecraft_client::search_studio_curseforge(&root,
                                crate::module_system::minecraft::StudioCurseForgeSearchRequest { project_path: search_path, query, limit: 30, api_key: String::new() })
                                .await?.ok_or_else(|| anyhow::anyhow!("Minecraft module is unavailable or CurseForge credential/network permissions are not approved"))
                        }).map_err(|error| format!("{error:#}"));
                        events::emit(Event::MinecraftStudioCurseForgeSearch(result));
                    }
                });
            }
            if studio.source == "Modrinth" {
                let mut selected: Option<String> = None;
                egui::ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                    for item in &studio.module_modrinth_results {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&item.title).strong());
                            ui.label(dim(&format!("{} downloads", compact(item.downloads))));
                            if ui.small_button("Versions…").clicked() { selected = Some(item.project_id.clone()); }
                        });
                        ui.label(dim(&item.description));
                        ui.separator();
                    }
                });
                if let Some(project_id) = selected {
                    studio.module_selected_project = Some(project_id.clone());
                    studio.module_selected_version = None;
                    studio.module_modrinth_versions.clear();
                    studio.module_loading_versions = true;
                    let handle = self.handle.clone();
                    let root = crate::util::root();
                    let versions_path = project_path.clone();
                    std::thread::spawn(move || {
                        let result = handle.block_on(crate::module_system::minecraft_client::list_studio_modrinth_versions(&root,
                            crate::module_system::minecraft::StudioModrinthVersionsRequest { project_path: versions_path, project_id, limit: 50 }))
                            .map_err(|error| format!("{error:#}"))
                            .and_then(|value| value.ok_or_else(|| "Minecraft module is unavailable or version lookup was not approved".to_owned()));
                        events::emit(Event::MinecraftStudioModrinthVersions(result));
                    });
                }
                if let Some(project_id) = studio.module_selected_project.clone() {
                    ui.label("Select an exact compatible version");
                    egui::ComboBox::from_id_salt("module-studio-modrinth-version")
                        .selected_text(studio.module_modrinth_versions.iter().find(|v| Some(&v.id) == studio.module_selected_version.as_ref()).map(|v| format!("{} · {}", v.version_number, v.version_type)).unwrap_or_else(|| "Choose version".into()))
                        .show_ui(ui, |ui| for version in &studio.module_modrinth_versions {
                            ui.selectable_value(&mut studio.module_selected_version, Some(version.id.clone()), format!("{} · {} · {}", version.version_number, version.version_type, version.game_versions.join(", ")));
                        });
                    if ui.add_enabled(studio.module_selected_version.is_some() && !studio.module_adding, egui::Button::new("Add selected Modrinth version")).clicked() {
                        let version_id = studio.module_selected_version.clone().unwrap();
                        studio.module_adding = true;
                        let handle = self.handle.clone();
                        let root = crate::util::root();
                        let add_path = project_path.clone();
                        std::thread::spawn(move || {
                            let result = handle.block_on(crate::module_system::minecraft_client::add_studio_modrinth(&root,
                                crate::module_system::minecraft::StudioModrinthAddRequest { project_path: add_path, project_id, version_id: Some(version_id) }))
                                .map_err(|error| format!("{error:#}"))
                                .and_then(|value| value.map(|r| r.message).ok_or_else(|| "Minecraft module is unavailable or write/network permissions are not approved".to_owned()));
                            events::emit(Event::MinecraftStudioModAdded(result));
                        });
                    }
                }
            } else {
                let mut selected: Option<u64> = None;
                egui::ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                    for item in &studio.module_curseforge_results {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&item.name).strong());
                            ui.label(dim(&format!("{} downloads", compact(item.downloads))));
                            if ui.small_button("Files…").clicked() { selected = Some(item.project_id); }
                        });
                        ui.label(dim(&item.summary));
                        ui.separator();
                    }
                });
                if let Some(project_id) = selected {
                    studio.module_selected_cf_project = Some(project_id);
                    studio.module_selected_cf_version = None;
                    studio.module_curseforge_versions.clear();
                    studio.module_loading_versions = true;
                    let handle = self.handle.clone();
                    let root = crate::util::root();
                    let versions_path = project_path.clone();
                    std::thread::spawn(move || {
                        let result = handle.block_on(crate::module_system::minecraft_client::list_studio_curseforge_versions(&root,
                            crate::module_system::minecraft::StudioCurseForgeVersionsRequest { project_path: versions_path, project_id, limit: 50, api_key: String::new() }))
                            .map_err(|error| format!("{error:#}"))
                            .and_then(|value| value.ok_or_else(|| "Minecraft module is unavailable or CurseForge credential/version permissions are not approved".to_owned()));
                        events::emit(Event::MinecraftStudioCurseForgeVersions(result));
                    });
                }
                if let Some(project_id) = studio.module_selected_cf_project {
                    ui.label("Select an exact compatible file");
                    egui::ComboBox::from_id_salt("module-studio-curseforge-version")
                        .selected_text(studio.module_curseforge_versions.iter().find(|v| Some(v.file_id) == studio.module_selected_cf_version).map(|v| v.display_name.clone()).unwrap_or_else(|| "Choose file".into()))
                        .show_ui(ui, |ui| for version in &studio.module_curseforge_versions {
                            ui.selectable_value(&mut studio.module_selected_cf_version, Some(version.file_id), format!("{} · {}", version.display_name, version.file_name));
                        });
                    if ui.add_enabled(studio.module_selected_cf_version.is_some() && !studio.module_adding, egui::Button::new("Add selected CurseForge file")).clicked() {
                        let file_id = studio.module_selected_cf_version.unwrap();
                        studio.module_adding = true;
                        let handle = self.handle.clone();
                        let root = crate::util::root();
                        let add_path = project_path.clone();
                        std::thread::spawn(move || {
                            let result = handle.block_on(crate::module_system::minecraft_client::add_studio_curseforge_file(&root,
                                crate::module_system::minecraft::StudioCurseForgeAddRequest { project_path: add_path, project_id, file_id, api_key: String::new() }))
                                .map_err(|error| format!("{error:#}"))
                                .and_then(|value| value.map(|r| r.message).ok_or_else(|| "Minecraft module is unavailable or CurseForge credential/write/network permissions are not approved".to_owned()));
                            events::emit(Event::MinecraftStudioModAdded(result));
                        });
                    }
                }
            }
            if let Some((success, message)) = &studio.message {
                ui.colored_label(if *success { accent() } else { DANGER }, message);
            }
        });
    }

    /// Native Packwiz project workspace: create, search, maintain and validate local modpack projects.
    pub(super) fn packwiz_tab(&mut self, ui: &mut egui::Ui) {
        if self.minecraft_studio_ui.is_none() && !self.minecraft_studio_ui_loading && self.minecraft_studio_ui_error.is_none() {
            self.load_minecraft_studio_ui();
        }
        if self.minecraft_studio_ui_loading || self.minecraft_studio_ui.is_some() || self.minecraft_studio_ui_error.is_some() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Minecraft module interface");
                    if self.minecraft_studio_ui_loading { ui.spinner(); }
                    if ui.small_button("Reload").clicked() {
                        self.minecraft_studio_ui = None;
                        self.minecraft_studio_ui_error = None;
                        self.load_minecraft_studio_ui();
                    }
                });
                if let Some(error) = &self.minecraft_studio_ui_error {
                    ui.label(egui::RichText::new(error).color(egui::Color32::LIGHT_RED));
                } else if let Some(contribution) = &self.minecraft_studio_ui {
                    let statuses = std::collections::HashMap::new();
                    let selected_actions = super::module_ui::render(ui, contribution, &statuses);
                    if let Some((action_id, action)) = selected_actions.into_iter().next() {
                        let contribution = contribution.clone();
                        let root = crate::util::root();
                        self.module_status = format!("Running module action: {}", action.method);
                        self.handle.spawn(async move {
                            let result = crate::module_system::module_client::dispatch_ui_action(
                                &root, &contribution, &action
                            ).await.map_err(|error| format!("{error:#}"));
                            events::emit(Event::ModuleUiAction(result.map(|value| (action_id.clone(), value))));
                        });
                    }
                    if !self.module_status.is_empty() {
                        ui.label(dim(&self.module_status));
                    }
                    ui.separator();
                    ui.strong("Project workspace");
                    ui.horizontal(|ui| {
                        if ui.button("Open Packwiz project…").clicked() && !self.minecraft_studio_project_loading {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_title("Open an existing Packwiz project")
                                .pick_folder()
                            {
                                let path_text = path.display().to_string();
                                self.minecraft_studio_project_path = Some(path_text.clone());
                                self.minecraft_studio_project = None;
                                self.minecraft_studio_project_loading = true;
                                let handle = self.handle.clone();
                                let root = crate::util::root();
                                std::thread::spawn(move || {
                                    let result = handle.block_on(async move {
                                        let request_path = path_text.clone();
                                        let request = crate::module_system::minecraft::StudioProjectPathRequest {
                                            project_path: path_text,
                                        };
                                        let opened = crate::module_system::minecraft_client::open_studio_project(&root, request.clone())
                                            .await?
                                            .ok_or_else(|| anyhow::anyhow!("Minecraft module is unavailable or read permission has not been approved"))?;
                                        let validation = crate::module_system::minecraft_client::validate_studio_project(&root, request)
                                            .await?
                                            .ok_or_else(|| anyhow::anyhow!("Minecraft module did not return project validation"))?;
                                        let inventory = crate::module_system::minecraft_client::list_studio_mods(
                                            &root,
                                            crate::module_system::minecraft::StudioModsListRequest { project_path: request_path },
                                        ).await?
                                            .ok_or_else(|| anyhow::anyhow!("Minecraft module did not return the project inventory"))?;
                                        Ok::<_, anyhow::Error>((opened, validation, inventory))
                                    }).map_err(|error| format!("{error:#}"));
                                    events::emit(Event::MinecraftStudioProject(result));
                                });
                            }
                        }
                        if self.minecraft_studio_project_loading { ui.spinner(); }
                        if let Some(path) = &self.minecraft_studio_project_path {
                            ui.label(path);
                        }
                    });
                    egui::CollapsingHeader::new("Create a new Packwiz project")
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Destination");
                                ui.text_edit_singleline(&mut self.packwiz_studio.directory);
                                if ui.button("Choose…").clicked() {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .set_title("Choose project folder")
                                        .pick_folder()
                                    {
                                        self.packwiz_studio.directory = path.display().to_string();
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Project name");
                                ui.text_edit_singleline(&mut self.packwiz_studio.name);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Minecraft");
                                ui.text_edit_singleline(&mut self.packwiz_studio.minecraft);
                                ui.label("Loader");
                                egui::ComboBox::from_id_salt("module-studio-loader")
                                    .selected_text(&self.packwiz_studio.loader)
                                    .show_ui(ui, |ui| {
                                        for loader in ["fabric", "quilt", "forge", "neoforge"] {
                                            ui.selectable_value(&mut self.packwiz_studio.loader, loader.to_owned(), loader);
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.label("Loader version");
                                ui.text_edit_singleline(&mut self.packwiz_studio.loader_version);
                                ui.label("Author");
                                ui.text_edit_singleline(&mut self.packwiz_studio.author);
                            });
                            if ui.add_enabled(!self.minecraft_studio_project_loading && !self.packwiz_studio.name.trim().is_empty(), egui::Button::new("Create project through Minecraft module")).clicked() {
                                let path_text = self.packwiz_studio.directory.clone();
                                let request = crate::module_system::minecraft::CreateStudioProjectRequest {
                                    project_path: path_text.clone(),
                                    name: self.packwiz_studio.name.trim().to_owned(),
                                    minecraft_version: self.packwiz_studio.minecraft.trim().to_owned(),
                                    loader: Some(self.packwiz_studio.loader.clone()),
                                    loader_version: if self.packwiz_studio.loader_version.trim().is_empty() { None } else { Some(self.packwiz_studio.loader_version.trim().to_owned()) },
                                    author: if self.packwiz_studio.author.trim().is_empty() { None } else { Some(self.packwiz_studio.author.trim().to_owned()) },
                                };
                                self.minecraft_studio_project_path = Some(path_text.clone());
                                self.minecraft_studio_project = None;
                                self.minecraft_studio_project_loading = true;
                                let handle = self.handle.clone();
                                let root = crate::util::root();
                                std::thread::spawn(move || {
                                    let result = handle.block_on(async move {
                                        let opened = crate::module_system::minecraft_client::create_studio_project(&root, request)
                                            .await?
                                            .ok_or_else(|| anyhow::anyhow!("Minecraft module is unavailable or write permission has not been approved"))?;
                                        let request_path = path_text.clone();
                                        let validation = crate::module_system::minecraft_client::validate_studio_project(
                                            &root,
                                            crate::module_system::minecraft::StudioProjectPathRequest { project_path: request_path.clone() },
                                        ).await?
                                            .ok_or_else(|| anyhow::anyhow!("Minecraft module did not return project validation"))?;
                                        let inventory = crate::module_system::minecraft_client::list_studio_mods(
                                            &root,
                                            crate::module_system::minecraft::StudioModsListRequest { project_path: request_path },
                                        ).await?
                                            .ok_or_else(|| anyhow::anyhow!("Minecraft module did not return the project inventory"))?;
                                        Ok::<_, anyhow::Error>((opened, validation, inventory))
                                    }).map_err(|error| format!("{error:#}"));
                                    events::emit(Event::MinecraftStudioProject(result));
                                });
                            }
                        });
                    if self.minecraft_studio_project.is_some() {
                        if ui.button("Refresh project inventory").clicked() && !self.minecraft_studio_project_loading {
                            if let Some(path_text) = self.minecraft_studio_project_path.clone() {
                                self.minecraft_studio_project_loading = true;
                                let handle = self.handle.clone();
                                let root = crate::util::root();
                                std::thread::spawn(move || {
                                    let result = handle.block_on(async move {
                                        let request = crate::module_system::minecraft::StudioProjectPathRequest {
                                            project_path: path_text.clone(),
                                        };
                                        let opened = crate::module_system::minecraft_client::open_studio_project(&root, request.clone())
                                            .await?
                                            .ok_or_else(|| anyhow::anyhow!("Minecraft module is unavailable or read permission has not been approved"))?;
                                        let validation = crate::module_system::minecraft_client::validate_studio_project(&root, request)
                                            .await?
                                            .ok_or_else(|| anyhow::anyhow!("Minecraft module did not return project validation"))?;
                                        let inventory = crate::module_system::minecraft_client::list_studio_mods(
                                            &root,
                                            crate::module_system::minecraft::StudioModsListRequest { project_path: path_text },
                                        ).await?
                                            .ok_or_else(|| anyhow::anyhow!("Minecraft module did not return the project inventory"))?;
                                        Ok::<_, anyhow::Error>((opened, validation, inventory))
                                    }).map_err(|error| format!("{error:#}"));
                                    events::emit(Event::MinecraftStudioProject(result));
                                });
                            }
                        }
                    }
                    if let Some((project, validation, inventory)) = &self.minecraft_studio_project {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.heading(&project.name);
                            ui.label(format!("Minecraft {}", project.minecraft_version));
                            ui.label(format!("Pack format: {}", project.pack_format));
                            ui.label(format!("Indexed files: {}", project.mod_count));
                            ui.label(format!("Index validation: {}", if validation.valid { "Valid" } else { "Invalid" }));
                            if let Some(message) = &validation.message {
                                ui.label(message);
                            }
                            ui.separator();
                            ui.strong(format!("Tracked files ({})", inventory.mods.len()));
                            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                                let mut pin_change: Option<(String, String, bool)> = None;
                                for item in &inventory.mods {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(if item.detail.is_empty() { &item.file } else { &item.detail }).strong());
                                            ui.weak(format!("{} · {} · {} bytes", if item.exists { &item.source } else { "Missing" }, item.file, item.bytes));
                                        });
                                        if item.metafile && item.exists && (item.source == "Modrinth" || item.source == "CurseForge") {
                                            if ui.small_button(if item.pinned { "Unpin" } else { "Pin" }).clicked() {
                                                pin_change = Some((item.file.clone(), item.source.clone(), !item.pinned));
                                            }
                                        }
                                    });
                                    ui.separator();
                                }
                                if let Some((metafile_path, source, pinned)) = pin_change {
                                    let handle = self.handle.clone();
                                    let root = crate::util::root();
                                    let pin_project_path = self.minecraft_studio_project_path.clone().unwrap_or_default();
                                    std::thread::spawn(move || {
                                        let result = handle.block_on(async move {
                                            if source == "Modrinth" {
                                                let response = crate::module_system::minecraft_client::set_studio_modrinth_pin(&root,
                                                    crate::module_system::minecraft::StudioModrinthSetPinRequest { project_path: pin_project_path, metafile_path, pinned }).await?
                                                    .ok_or_else(|| anyhow::anyhow!("Minecraft module is unavailable or write permission has not been approved"))?;
                                                Ok::<String, anyhow::Error>(response.message)
                                            } else {
                                                let response = crate::module_system::minecraft_client::set_studio_curseforge_pin(&root,
                                                    crate::module_system::minecraft::StudioCurseForgeSetPinRequest { project_path: pin_project_path, metafile_path, pinned }).await?
                                                    .ok_or_else(|| anyhow::anyhow!("Minecraft module is unavailable or write permission has not been approved"))?;
                                                Ok::<String, anyhow::Error>(response.message)
                                            }
                                        }).map_err(|error| format!("{error:#}"));
                                        events::emit(Event::MinecraftStudioModAdded(result));
                                    });
                                }
                            });
                        });
                    }
                } else {
                    ui.label("Loading screens from the installed Minecraft module…");
                }
            });
            ui.add_space(10.0);
        }
        if self.minecraft_studio_project.is_some() { self.module_studio_sources(ui); }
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


/// Compare dotted module versions numerically, ignoring prerelease/build suffixes.
fn compare_module_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let parts = |value: &str| -> Vec<u64> {
        value.split(['-', '+']).next().unwrap_or(value)
            .split('.')
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let a = parts(left);
    let b = parts(right);
    for index in 0..a.len().max(b.len()) {
        match a.get(index).copied().unwrap_or(0).cmp(&b.get(index).copied().unwrap_or(0)) {
            std::cmp::Ordering::Equal => {}
            ordering => return ordering,
        }
    }
    std::cmp::Ordering::Equal
}

fn module_version_is_newer(candidate: &str, installed: &str) -> bool {
    compare_module_versions(candidate, installed) == std::cmp::Ordering::Greater
}

#[cfg(test)]
mod module_update_version_tests {
    use super::{compare_module_versions, module_version_is_newer};
    use std::cmp::Ordering;

    #[test]
    fn compares_dotted_versions_numerically() {
        assert_eq!(compare_module_versions("1.10.0", "1.9.9"), Ordering::Greater);
        assert_eq!(compare_module_versions("2.0.0", "2.0"), Ordering::Equal);
        assert_eq!(compare_module_versions("0.9.0", "1.0.0"), Ordering::Less);
    }

    #[test]
    fn update_check_only_flags_newer_versions() {
        assert!(module_version_is_newer("1.2.0", "1.1.9"));
        assert!(!module_version_is_newer("1.1.0", "1.1.0"));
        assert!(!module_version_is_newer("1.0.9", "1.1.0"));
    }
}
