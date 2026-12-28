//! Core-owned Library, Modpacks, Modules and Settings pages, plus module destinations and sidebar navigation.

use super::*;

fn game_artwork_url(module_id: &str, title: &str) -> Option<&'static str> {
    let identity = format!("{module_id} {title}").to_lowercase();
    if module_id == crate::module_system::minecraft_client::MINECRAFT_MODULE_ID
        || identity.contains("minecraft")
    {
        Some("https://www.minecraft.net/content/dam/minecraftnet/games/minecraft/key-art/PDP-Hero_OV-Standard_16x9.jpg")
    } else if module_id == "io.github.waddon1.mass-effect" || identity.contains("mass effect") {
        Some("https://cdn.akamai.steamstatic.com/steam/apps/1328670/header.jpg")
    } else if identity.contains("red dead redemption") || identity.contains("rdr2") {
        Some("https://cdn.akamai.steamstatic.com/steam/apps/1174180/header.jpg")
    } else {
        None
    }
}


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
        let mut installed: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        installed.extend(self.theseus_instances.iter().map(|instance| instance.name.clone()));
        let can_install = !self.busy;
        let mut install: Option<(String, String, Option<String>, String)> = None;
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
                                            f.project_id.clone(),
                                            inst_name.clone(),
                                            f.icon_url.clone(),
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
        if let Some((project_id, name, icon_url, version_id)) = install {
            self.begin_theseus_install(project_id, name, icon_url, version_id);
        }
    }

    pub(super) fn library_tab(&mut self, ui: &mut egui::Ui) {
        let updates = std::mem::take(&mut self.updates);
        let mut reload = false;
        let mut open_browse = false;
        let mut open_featured = false;
        page_header(ui, "Modpacks", "Manage your installed modpacks and instances", |ui| {
            if ui.button("Featured").clicked() { open_featured = true; }
            if ui.button("Browse").clicked() { open_browse = true; }
            if ui.add_enabled(!self.busy, egui::Button::new("Reload")).clicked() {
                reload = true;
            }
            if self.checking { ui.add(egui::Spinner::new()); }
        });
        if open_featured { self.tab = Tab::Featured; return; }
        if open_browse { self.tab = Tab::Browse; return; }
        if reload {
            self.refresh();
            self.check_updates();
        }

        let all_instances = std::mem::take(&mut self.instances);
        let theseus_instances = self.theseus_instances.clone();
        // The Library is intentionally a modpack collection, not a list of arbitrary
        // vanilla/custom Minecraft profiles. Keep those profiles in app state so
        // other launcher workflows are unaffected.
        let instances: Vec<Instance> = all_instances.iter()
            .filter(|instance| instance.pack_name.trim() != "Custom instance"
                && !instance.pack_name.trim().is_empty())
            .cloned()
            .collect();

        // Core owns the game selector. Until other modules implement the shared
        // modpack inventory contract, only Minecraft has a live provider here.
        let game_filter_id = egui::Id::new("ferrum-modpacks-game-filter");
        let mut game_filter = ui.ctx().data(|data| data.get_temp::<String>(game_filter_id))
            .unwrap_or_else(|| "All games".to_string());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Game").strong());
            egui::ComboBox::from_id_salt(game_filter_id)
                .selected_text(&game_filter)
                .show_ui(ui, |ui| {
                    for option in ["All games", "Minecraft", "Mass Effect"] {
                        ui.selectable_value(&mut game_filter, option.to_string(), option);
                    }
                });
            ui.label(dim("Other game providers are not connected yet."));
        });
        ui.ctx().data_mut(|data| data.insert_temp(game_filter_id, game_filter.clone()));

        if game_filter != "All games" && game_filter != "Minecraft" {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0);
                    ui.label(RichText::new(format!("{game_filter} modpacks")).size(19.0).strong());
                    match game_filter.as_str() {
                        "Mass Effect" => {
                            ui.label(dim("The Mass Effect module does not currently expose a modpack or instance inventory."));
                            ui.label(dim("Its LMP installation and update workflows remain available from the game page."));
                        }
                        _ => {}
                    }
                    ui.add_space(12.0);
                });
            });
            self.instances = all_instances;
            self.updates = updates;
            return;
        }

        if instances.is_empty() && theseus_instances.is_empty() && !self.theseus_loading {
            let mut browse = false;
            let mut pick_empty = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No installed modpacks").size(20.0).strong());
                    ui.label(dim("Install a modpack from Featured or Browse, or import a .mrpack file."));
                    ui.add_space(8.0);
                    if ui.add(primary("Browse modpacks")).clicked() {
                        browse = true;
                    }
                    if ui.add_enabled(!self.picking, egui::Button::new("Import .mrpack")).clicked() {
                        pick_empty = true;
                    }
                });
                ui.add_space(14.0);
            });
            if browse {
                self.tab = Tab::Browse;
            }
            if pick_empty {
                self.pick_file();
            }
            self.instances = all_instances;
            self.updates = updates;
            return;
        }

        let can_play = !self.busy && !self.playing;
        let default_gb = self.settings.memory_gb;
        let mut update_preview: Option<UpdateInfo> = None;
        let mut play = None;
        let mut play_theseus: Option<crate::module_system::minecraft_client::TheseusModpackInstance> = None;
        let mut manage_theseus: Option<crate::module_system::minecraft_client::TheseusModpackInstance> = None;
        let mut configure_theseus: Option<crate::module_system::minecraft_client::TheseusModpackInstance> = None;
        let mut open = None;
        let mut ask_delete = None;
        let mut do_delete = None;
        let mut edit = None;
        let mut mods_open = None;
        let mut content_open: Option<(Instance, ContentKind)> = None;
        let mut instance_dialog: Option<(Instance, bool)> = None;

        // Keep the library focused on finding and launching packs. Advanced actions
        // live in each instance's Manage menu rather than competing with Play.
        let search_id = egui::Id::new("library-instance-search");
        let mut search = ui.ctx().data(|data| data.get_temp::<String>(search_id)).unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut search)
                .hint_text("Search your installed modpacks...")
                .desired_width((ui.available_width() - 110.0).max(180.0)));
            ui.label(dim(&format!("{} installed", instances.len() + theseus_instances.len())));
        });
        ui.ctx().data_mut(|data| data.insert_temp(search_id, search.clone()));
        let needle = search.trim().to_lowercase();
        let filtered_theseus: Vec<_> = theseus_instances.iter().filter(|instance| {
            needle.is_empty() || format!("{} {} {} {} {}", instance.name, instance.pack_name,
                instance.pack_version, instance.minecraft_version, pretty_loader(&instance.loader))
                .to_lowercase().contains(&needle)
        }).collect();
        let filtered: Vec<&Instance> = instances.iter().filter(|instance| {
            needle.is_empty() || format!("{} {} {} {} {}",
                instance.name, instance.pack_name, instance.pack_version,
                instance.mc_version, pretty_loader(&instance.loader))
                .to_lowercase().contains(&needle)
        }).collect();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                gutter(ui);
                if filtered.is_empty() && filtered_theseus.is_empty() {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.add_space(16.0);
                            if self.theseus_loading && instances.is_empty() && theseus_instances.is_empty() {
                                ui.add(egui::Spinner::new());
                                ui.label(dim("Loading installed modpacks..."));
                            } else if instances.is_empty() && theseus_instances.is_empty() {
                                ui.label(RichText::new("Your library is empty").size(20.0).strong());
                                ui.label(dim("Install a modpack from Featured or Browse, or import a .mrpack file."));
                            } else {
                                ui.label(RichText::new("No matching modpacks").size(18.0).strong());
                                ui.label(dim("Try another name, Minecraft version or mod loader."));
                            }
                            ui.add_space(16.0);
                        });
                    });
                }
                for instance in &filtered_theseus {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, instance.icon_url.as_deref(), &instance.pack_name, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&instance.name).size(20.0).strong());
                                ui.label(dim(&format!("{} · {}", instance.pack_name, instance.pack_version)));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("Minecraft {}", instance.minecraft_version), BLUE);
                                    let loader = format!("{}{}", pretty_loader(&instance.loader),
                                        instance.loader_version.as_ref().map_or_default(|v| format!(" {v}")));
                                    chip(ui, &loader, accent());
                                    if let Some(version) = &instance.update_version {
                                        chip(ui, &format!("Update available · {version}"), WARN);
                                    }
                                    if instance.update_check_failed {
                                        chip(ui, "Update check failed", WARN);
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui.add_enabled(can_play, primary("Play")).clicked() {
                                        play_theseus = Some((**instance).clone());
                                    }
                                    if ui.button("Manage mods").clicked() {
                                        manage_theseus = Some((**instance).clone());
                                    }
                                    if ui.button("Modpack settings").clicked() {
                                        configure_theseus = Some((**instance).clone());
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
                for i in filtered {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            self.icons.show(ui, i.icon_url.as_deref(), &i.name, 84.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&i.name).size(20.0).strong());
                                ui.label(dim(&format!("{} · {}", i.pack_name, i.pack_version)));
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &format!("Minecraft {}", i.mc_version), BLUE);
                                    let loader = format!("{}{}",
                                        pretty_loader(&i.loader),
                                        i.loader_version.as_ref().map_or_default(|v| format!(" {v}")));
                                    chip(ui, &loader, accent());
                                    if let Some(update) = updates.get(&i.name) {
                                        chip(ui, &format!("Update available · {}", update.version_number), WARN);
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui.add_enabled(can_play, primary("Play")).clicked() {
                                        play = Some(i.clone());
                                    }
                                    if updates.contains_key(&i.name) {
                                        if i.game_directory.as_deref() == Some(".minecraft") {
                                            ui.add_enabled(false, accent_outline("FME update support pending"));
                                        } else if ui.add_enabled(can_play, accent_outline("Update")).clicked() {
                                            update_preview = updates.get(&i.name).cloned();
                                        }
                                    }
                                    let mut action = String::new();
                                    egui::ComboBox::from_id_salt(("library-manage", &i.name))
                                        .selected_text("Manage")
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut action, "mods".to_owned(), "Manage mods");
                                            ui.selectable_value(&mut action, "settings".to_owned(), "Instance settings");
                                            ui.selectable_value(&mut action, "folder".to_owned(), "Open folder");
                                            ui.selectable_value(&mut action, "resources".to_owned(), "Resource packs");
                                            ui.selectable_value(&mut action, "shaders".to_owned(), "Shaders");
                                            ui.separator();
                                            ui.selectable_value(&mut action, "rename".to_owned(), "Rename");
                                            ui.selectable_value(&mut action, "duplicate".to_owned(), "Duplicate");
                                            ui.separator();
                                            ui.selectable_value(&mut action, "delete".to_owned(), "Delete instance");
                                        });
                                    match action.as_str() {
                                        "mods" => mods_open = Some(i.clone()),
                                        "settings" => edit = Some(i.clone()),
                                        "folder" => open = Some(i.game_dir()),
                                        "resources" => content_open = Some((i.clone(), ContentKind::ResourcePacks)),
                                        "shaders" => content_open = Some((i.clone(), ContentKind::ShaderPacks)),
                                        "rename" => instance_dialog = Some((i.clone(), false)),
                                        "duplicate" => instance_dialog = Some((i.clone(), true)),
                                        "delete" => ask_delete = Some(i.name.clone()),
                                        _ => {}
                                    }
                                });
                            });
                        });
                        if self.confirm_delete.as_deref() == Some(i.name.as_str()) {
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(dim("Delete this modpack and its worlds?"));
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = None;
                                }
                                if ui.add(danger("Delete permanently")).clicked() {
                                    do_delete = Some(i.name.clone());
                                }
                            });
                        }
                    });
                    ui.add_space(6.0);
                }
            });
        self.instances = all_instances;
        self.updates = updates;
        if let Some(info) = update_preview {
            self.pending_update = Some(info);
        }
        if let Some(info) = self.pending_update.clone() {
            let mut open_preview = true;
            let mut confirm_update = false;
            let mut cancel_update = false;
            egui::Window::new(format!("Update preview - {}", info.instance))
                .frame(dialog_frame())
                .open(&mut open_preview)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    let min_width = responsive_dialog_min_width(ui.ctx(), 360.0);
                    ui.set_min_width(min_width);
                    section_title(ui, "Pack version change");
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Installed:");
                        ui.label(RichText::new(&info.current).strong());
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Available:");
                        ui.label(RichText::new(&info.version_number).strong().color(accent()));
                    });
                    ui.add_space(6.0);
                    ui.label(dim("The launcher will create a complete restore point before changing this instance."));
                    ui.label(dim("Worlds and player-edited configuration files are preserved by the update process."));
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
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
        if let Some(instance) = play_theseus {
            self.start_theseus_play(instance);
        }
        if let Some(instance) = manage_theseus {
            self.open_theseus_mods(instance);
        }
        if let Some(instance) = configure_theseus {
            self.open_theseus_manage(instance);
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

        let mut install_from_source: Option<(String, Option<String>)> = None;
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
                    install_from_source = Some((self.source.trim().to_owned(), Some(self.name.trim().to_owned())));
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
        if let Some((source, name)) = install_from_source {
            if source.to_ascii_lowercase().ends_with(".mrpack") {
                self.begin_theseus_import(source);
            } else if !source.trim().is_empty() {
                self.begin_theseus_install_from_source(source, name);
            }
        }
        ui.add_space(8.0);

        let mut go = false;
        ui.horizontal_wrapped(|ui| {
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
        let mut install: Option<String> = None;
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
                        ui.horizontal_wrapped(|ui| {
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
            self.begin_theseus_install_from_source(slug, None);
        }
    }

    pub(super) fn account_tab(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Settings",
            "Manage launcher preferences, accounts and module permissions",
            |_| {},
        );

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
 gutter(ui);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Nexus Mods account");
                ui.label(dim("Connect your Nexus Mods account to authorise Ferrum's registered application. Your application-specific API key is stored in the operating-system credential store and is never sent to Ferrum servers."));
                ui.label(dim(&self.nexus_status));
                if self.nexus_connecting {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Waiting for Nexus SSO...");
                    });
                }
                let sso_available = crate::nexus::sso_is_configured();
                if !sso_available {
                    ui.label(dim("Nexus has not issued Ferrum its application SSO slug yet. The connect action will be enabled when registration is complete."));
                }
                let can_connect = sso_available && !self.nexus_connecting;
                let can_disconnect = self.nexus_username.is_some() && !self.nexus_connecting;
                let can_refresh = !self.nexus_connecting;
                let mut connect_clicked = false;
                let mut refresh_clicked = false;
                let mut disconnect_clicked = false;
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(can_connect, primary("Connect Nexus account")).clicked() {
                        connect_clicked = true;
                    }
                    if ui.add_enabled(can_refresh, egui::Button::new("Refresh status")).clicked() {
                        refresh_clicked = true;
                    }
                    if ui.add_enabled(can_disconnect, egui::Button::new("Disconnect")).clicked() {
                        disconnect_clicked = true;
                    }
                });
                if connect_clicked {
                    self.connect_nexus();
                }
                if refresh_clicked {
                    self.check_nexus_status();
                }
                if disconnect_clicked {
                    self.disconnect_nexus();
                }

                ui.separator();
                section_title(ui, "Nexus API test — Mass Effect Legendary Edition");
                ui.label(dim("Fetch the official LMP mod's file metadata using your connected Nexus account. This is a user-triggered read-only request; it does not download or install files."));
                let can_fetch_files = self.nexus_username.is_some() && !self.nexus_files_loading;
                let mut fetch_files_clicked = false;
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(
                        can_fetch_files,
                        egui::Button::new(if self.nexus_files_loading { "Fetching LMP files..." } else { "Fetch LMP file metadata" }),
                    ).clicked() {
                        fetch_files_clicked = true;
                    }
                    if self.nexus_files_loading {
                        ui.spinner();
                    }
                });
                if fetch_files_clicked {
                    self.fetch_nexus_lmp_files();
                }
                if !self.nexus_lmp_files.is_empty() {
                    ui.label(dim(&format!("{} file entries returned by Nexus.", self.nexus_lmp_files.len())));
                    for file in self.nexus_lmp_files.iter().take(12) {
                        let file_id = file.get("file_id").and_then(serde_json::Value::as_u64);
                        let name = file.get("name").and_then(serde_json::Value::as_str).unwrap_or("Unnamed file");
                        let version = file.get("version").and_then(serde_json::Value::as_str).unwrap_or("");
                        let category = file.get("category_name").and_then(serde_json::Value::as_str).unwrap_or("FILE");
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(name).strong());
                            if !version.is_empty() {
                                ui.label(dim(version));
                            }
                            ui.label(dim(category));
                            if let Some(file_id) = file_id {
                                let url = format!("https://www.nexusmods.com/masseffectlegendaryedition/mods/2009?tab=files&file_id={file_id}");
                                ui.hyperlink_to("Open on Nexus", url);
                            }
                        });
                    }
                    if self.nexus_lmp_files.len() > 12 {
                        ui.label(dim("Showing the first 12 entries. Open the mod page on Nexus to browse the full list."));
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Minecraft account");
                ui.label(dim("Microsoft sign-in is managed in the Minecraft module under Account & Skins. That single account is shared with Theseus and is required to launch installed modpacks."));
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
                        ui.horizontal_wrapped(|ui| { ui.spinner(); ui.label("Preparing update..."); });
                    }
                }
            });
            ui.add_space(8.0);

            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Appearance");
                ui.label(dim("Accent colour"));
                ui.horizontal_wrapped(|ui| {
                    for a in Accent::ALL {
                        let [r, g, b] = a.rgb();
                        let selected = self.settings.accent == a;
                        let swatch = egui::Button::new(
                            RichText::new(a.name())
                                .strong()
                                .color(if selected { Color32::WHITE } else { TEXT }),
                        )
                        .fill(Color32::from_rgb(r, g, b))
                        .stroke(Stroke::new(if selected { 2.0 } else { 1.0 },
                            if selected { TEXT } else { STROKE }))
                        .corner_radius(9)
                        .min_size(egui::vec2(76.0, 34.0));
                        if ui.add(swatch)
                            .on_hover_text(format!("Set accent colour to {}", a.name()))
                            .clicked()
                        {
                            self.settings.accent = a;
                            self.settings.save();
                            set_accent(a);
                            apply_theme(ui.ctx());
                        }
                    }
                });
            });
            ui.add_space(8.0);

            // Module permissions are managed centrally by Core. A permission
            // declaration is not an approval; only the exact installed version's
            // persisted grants are shown as enabled.
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section_title(ui, "Module permissions");
                ui.label(dim("Review and revoke permissions granted to installed modules. Changes apply to the selected module version."));
                let installed: Vec<_> = self.module_report.as_ref()
                    .map(|report| report.modules.iter().map(|module| module.manifest.clone()).collect())
                    .unwrap_or_default();
                if installed.is_empty() {
                    ui.label(dim("No installed modules were found. Refresh the module inventory from Modules."));
                } else {
                    for manifest in installed {
                        ui.add_space(5.0);
                        ui.label(RichText::new(format!("{}  ·  v{}", manifest.name, manifest.version)).strong());
                        let store_result = crate::module_system::permissions::PermissionStore::load(&crate::util::root());
                        match store_result {
                            Ok(store) => {
                                let mut selected: std::collections::BTreeSet<_> = store.grants.iter()
                                    .find(|grant| grant.module_id == manifest.id && grant.version == manifest.version)
                                    .map(|grant| grant.permissions.iter().copied().collect())
                                    .unwrap_or_default();
                                let mut changed = false;
                                if manifest.permissions.is_empty() {
                                    ui.label(dim("This module does not request any permissions."));
                                }
                                for declaration in &manifest.permissions {
                                    let granted = selected.contains(&declaration.permission);
                                    let mut enabled = granted;
                                    let label = match declaration.permission {
                                        crate::module_system::manifest::ModulePermission::ReadGameDirectory => "Read game files",
                                        crate::module_system::manifest::ModulePermission::WriteGameDirectory => "Modify game files",
                                        crate::module_system::manifest::ModulePermission::ReadModuleData => "Read module data",
                                        crate::module_system::manifest::ModulePermission::WriteModuleData => "Write module data",
                                        crate::module_system::manifest::ModulePermission::NetworkAccess => "Network access",
                                        crate::module_system::manifest::ModulePermission::UseStoredCredentials => "Use stored credentials",
                                        crate::module_system::manifest::ModulePermission::LaunchGameProcess => "Launch game processes",
                                    };
                                    let mut request_grant = false;
                                    ui.horizontal_wrapped(|ui| {
                                        if ui.checkbox(&mut enabled, label).changed() {
                                            if enabled {
                                                request_grant = true;
                                            } else {
                                                selected.remove(&declaration.permission);
                                                changed = true;
                                            }
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if granted {
                                                chip(ui, "Allowed", SUCCESS);
                                            } else {
                                                chip(ui, "Blocked", WARN);
                                            }
                                        });
                                    });
                                    ui.label(dim(&declaration.reason));
                                    if request_grant {
                                        self.module_permission_confirm = Some((
                                            manifest.id.clone(),
                                            manifest.version.clone(),
                                            declaration.permission,
                                        ));
                                    }
                                    let confirmation_pending = self.module_permission_confirm.as_ref()
                                        .is_some_and(|(id, version, permission)| {
                                            id == &manifest.id
                                                && version == &manifest.version
                                                && *permission == declaration.permission
                                        });
                                    if confirmation_pending {
                                        ui.indent(("permission-grant-confirm", &manifest.id, &manifest.version), |ui| {
                                            ui.label(dim("This grants the permission to this exact module version."));
                                            ui.horizontal_wrapped(|ui| {
                                                if ui.add(primary("Grant permission")).clicked() {
                                                    let result = crate::module_system::permissions::PermissionStore::load(&crate::util::root())
                                                        .and_then(|mut store| {
                                                            let mut permissions: Vec<_> = store.grants.iter()
                                                                .find(|grant| grant.module_id == manifest.id && grant.version == manifest.version)
                                                                .map(|grant| grant.permissions.clone())
                                                                .unwrap_or_default();
                                                            if !permissions.contains(&declaration.permission) {
                                                                permissions.push(declaration.permission);
                                                            }
                                                            store.set_permissions(&manifest, &permissions, &crate::util::root())
                                                        });
                                                    match result {
                                                        Ok(()) => self.module_status = format!("Granted {label} to {} {}.", manifest.id, manifest.version),
                                                        Err(error) => {
                                                            self.module_status = format!("Could not grant permission: {error:#}");
                                                            self.push_log(format!("Module permission grant error: {error:#}"));
                                                        }
                                                    }
                                                    self.module_permission_confirm = None;
                                                }
                                                if ui.add(secondary("Cancel")).clicked() {
                                                    self.module_permission_confirm = None;
                                                }
                                            });
                                        });
                                    }
                                }
                                if changed {
                                    let selected: Vec<_> = selected.into_iter().collect();
                                    match crate::module_system::permissions::PermissionStore::load(&crate::util::root())
                                        .and_then(|mut store| store.set_permissions(&manifest, &selected, &crate::util::root()))
                                    {
                                        Ok(()) => self.module_status = format!("Updated permissions for {} {}.", manifest.id, manifest.version),
                                        Err(error) => {
                                            self.module_status = format!("Could not update permissions: {error:#}");
                                            self.push_log(format!("Module permission update error: {error:#}"));
                                        }
                                    }
                                }
                            }
                            Err(error) => {
                                ui.colored_label(WARN, format!("Could not load permission approvals: {error:#}"));
                            }
                        }
                        ui.separator();
                    }
                }
                if !self.module_status.is_empty() {
                    ui.label(dim(&self.module_status));
                }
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
                    ui.horizontal_wrapped(|ui| {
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
                ui.horizontal_wrapped(|ui| {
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
                manifest.ensure_core_compatible(env!("CARGO_PKG_VERSION")).map_err(anyhow::Error::msg)?;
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
        let module_id = manifest.id.clone();
        std::thread::spawn(move || {
            let result = handle.block_on(async {
                let path = crate::module_system::installer::install_module(&release, &root).await?;
                // A successful installation is enabled immediately. Activation is
                // host-owned state and must be persisted before refreshing module UI.
                crate::module_system::manager::set_module_enabled(&root, &module_id, true)?;
                crate::module_system::manager::set_active_module_version(&root, &module_id, &release.version)?;
                // Keep only the newly installed version. Activation is switched
                // first so the running UI never points at a version being removed.
                crate::module_system::manager::remove_other_module_versions(
                    &root, &module_id, &release.version
                )?;
                Ok::<_, anyhow::Error>(path.display().to_string())
            }).map_err(|error| format!("{error:#}"));
            events::emit(Event::ModuleInstalled(result));
        });
    }

    pub(super) fn modules_tab(&mut self, ui: &mut egui::Ui, show_store: bool) {
        let mut refresh_catalogue = false;
        let mut destination = None;
        let catalogue_filter_id = egui::Id::new("module-catalogue-search");
        let mut catalogue_filter = ui.ctx().data(|data| {
            data.get_temp::<String>(catalogue_filter_id).unwrap_or_default()
        });
        let installed_filter_id = egui::Id::new("installed-module-search");
        let mut installed_filter = ui.ctx().data(|data| {
            data.get_temp::<String>(installed_filter_id).unwrap_or_default()
        });
        let title = if show_store { "Discover modules" } else { "Installed modules" };
        let description = if show_store {
            "Discover, review and install game modules from the official catalogue"
        } else {
            "Manage your installed game integrations and check for updates"
        };
        page_header(ui, title, description, |ui| {
            if show_store {
                ui.add(
                    egui::TextEdit::singleline(&mut catalogue_filter)
                        .hint_text("Search modules…")
                        .desired_width(190.0),
                );
                if !catalogue_filter.is_empty() && ui.small_button("Clear").clicked() {
                    catalogue_filter.clear();
                }
                if ui.add_enabled(!self.module_catalogue_loading, egui::Button::new("Refresh catalogue")).clicked() {
                    refresh_catalogue = true;
                }
                if ui.button("Installed modules").clicked() {
                    destination = Some(Tab::Modules);
                }
            } else {
                ui.add(
                    egui::TextEdit::singleline(&mut installed_filter)
                        .hint_text("Search installed modules…")
                        .desired_width(190.0),
                );
                if !installed_filter.is_empty() && ui.small_button("Clear").clicked() {
                    installed_filter.clear();
                }
                if ui.add_enabled(!self.module_catalogue_loading, egui::Button::new("Check for updates")).clicked() {
                    refresh_catalogue = true;
                }
                if ui.button("Browse modules").clicked() {
                    destination = Some(Tab::ModuleStore);
                }
                if ui.button("Refresh installed").clicked() {
                    self.refresh_module_inventory();
                }
            }
        });
        if show_store {
            ui.ctx().data_mut(|data| data.insert_temp(catalogue_filter_id, catalogue_filter.clone()));
        } else {
            ui.ctx().data_mut(|data| data.insert_temp(installed_filter_id, installed_filter.clone()));
        }
        if let Some(tab) = destination {
            self.tab = tab;
            if tab == Tab::ModuleStore && !self.module_catalogue_loading {
                self.refresh_module_catalogue();
            }
            return;
        }
        if refresh_catalogue {
            self.refresh_module_catalogue();
        }
        if !show_store && self.module_ui_report.is_none() && !self.module_ui_loading {
            self.refresh_module_ui();
        }
        if show_store {
            ui.add_space(10.0);

        if self.module_catalogue_loading {
            busy_indicator(ui, "Fetching the official catalogue…");
        }
        if let Some(catalogue) = self.module_catalogue.as_ref() {
            let catalogue_name = catalogue.name.clone();
            let catalogue_description = catalogue.description.clone();
            if catalogue.modules.is_empty() {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("No modules have been published yet").strong());
                    ui.label(dim("The official repository is connected, but no modules have been registered yet."));
                });
            }
            let mut modules: Vec<_> = catalogue.modules.iter().map(|module| {
                let versions: Vec<(String, String)> = catalogue.available_versions(&module.id)
                    .map(|version| (version.version.clone(), version.release_metadata.clone())).collect();
                (module.id.clone(), module.name.clone(), module.description.clone(),
                 module.homepage.clone(), module.source.clone(), module.build_workflow.clone(),
                 module.release_workflow.clone(), versions)
            }).collect();
            let filter = catalogue_filter.trim().to_lowercase();
            modules.retain(|(id, name, description, ..)| {
                filter.is_empty()
                    || id.to_lowercase().contains(&filter)
                    || name.to_lowercase().contains(&filter)
                    || description.to_lowercase().contains(&filter)
            });
            ui.label(dim(&format!("{} module(s) available{}", modules.len(),
                if filter.is_empty() { String::new() } else { format!(" matching \"{}\"", catalogue_filter.trim()) })));
            if modules.is_empty() && !catalogue.modules.is_empty() {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("No matching modules").strong());
                    ui.label(dim("Try another module name, ID or description."));
                });
            }
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(catalogue_name).strong());
                if !catalogue_description.is_empty() {
                    ui.label(dim(&catalogue_description));
                }
            });
            let mut preview_request: Option<(String, String, String)> = None;
            for (id, name, description, homepage, source, build_workflow, release_workflow, versions) in modules {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&name).size(17.0).strong());
                        if versions.is_empty() {
                            chip(ui, "No published release", WARN);
                        } else {
                            let latest = versions.iter()
                                .max_by(|a, b| compare_module_versions(&a.0, &b.0))
                                .map(|(version, _)| version.as_str())
                                .unwrap_or("Unknown");
                            chip(ui, &format!("Latest {latest}"), accent());
                            chip(ui, &format!("{} release(s)", versions.len()), DIM);
                        }
                    });
                    ui.label(dim(&id));
                    if !description.is_empty() {
                        ui.label(&description);
                    }
                    if versions.is_empty() {
                        ui.label(dim(if build_workflow.is_some() {
                        "Source module detected. Its CI build is available, but no installable release has been published yet."
                    } else {
                        "No currently available versions."
                    }));
                    } else {
                        let latest = versions.iter()
                            .max_by(|a, b| compare_module_versions(&a.0, &b.0))
                            .map(|(version, _)| version.clone())
                            .unwrap_or_default();
                        let selection_id = egui::Id::new(("module-catalogue-version", &id));
                        let mut selected_version = ui.ctx().data(|data| data.get_temp::<String>(selection_id))
                            .filter(|saved| versions.iter().any(|(version, _)| version == saved))
                            .unwrap_or_else(|| latest.clone());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Version").strong());
                            egui::ComboBox::from_id_salt(selection_id)
                                .selected_text(if selected_version == latest {
                                    format!("{selected_version} (Latest)")
                                } else {
                                    selected_version.clone()
                                })
                                .show_ui(ui, |ui| {
                                    for (version, _) in &versions {
                                        ui.selectable_value(&mut selected_version, version.clone(),
                                            if version == &latest { format!("{version} (Latest)") } else { version.clone() });
                                    }
                                });
                            if ui.button("Review selected version").clicked() {
                                if let Some((version, metadata_url)) = versions.iter()
                                    .find(|(version, _)| version == &selected_version)
                                {
                                    preview_request = Some((id.clone(), version.clone(), metadata_url.clone()));
                                }
                            }
                        });
                        ui.ctx().data_mut(|data| data.insert_temp(selection_id, selected_version));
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
                        if let Some(url) = build_workflow.as_deref()
                            && ui.link("CI build").clicked()
                        {
                            open_url(url);
                        }
                        if let Some(url) = release_workflow.as_deref()
                            && ui.link("Publish release").clicked()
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
            busy_indicator(ui, "Validating release metadata and manifest…");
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
                ui.horizontal_wrapped(|ui| {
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
            busy_indicator(ui, "Installing module package…");
        }
        if !self.module_status.is_empty() {
            ui.label(&self.module_status);
        }

        }
        if show_store {
            return;
        }

        if let Some((module_id, version)) = self.module_remove_confirm.clone() {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Remove module version?").strong());
                ui.label(format!("{module_id} · {version}"));
                ui.label(dim("This deletes only the selected installed version. Other versions are kept."));
                ui.horizontal_wrapped(|ui| {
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
        let mut modules: Vec<_> = report.modules.iter().map(|module| {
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
        let filter = installed_filter.trim().to_lowercase();
        modules.retain(|(id, name, _, description, _, _, _)| {
            filter.is_empty()
                || id.to_lowercase().contains(&filter)
                || name.to_lowercase().contains(&filter)
                || description.to_lowercase().contains(&filter)
        });
        ui.label(dim(&format!("{} installed module(s){}", modules.len(),
            if filter.is_empty() { String::new() } else { format!(" matching \"{}\"", installed_filter.trim()) })));
        if modules.is_empty() && !report.modules.is_empty() {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("No matching installed modules").strong());
                ui.label(dim("Try another module name, ID or description."));
            });
        }
        let mut activation_change: Option<(String, bool)> = None;
        let mut update_request: Option<(String, String, String)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            gutter(ui);
            for (id, name, version, description, mut enabled, permissions, update) in modules {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&name).size(17.0).strong());
                            ui.label(dim(&id));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(dim(&format!("v{version}")));
                        });
                    });
                    if !description.is_empty() {
                        ui.label(&description);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if enabled {
                            chip(ui, "Enabled", SUCCESS);
                        } else {
                            chip(ui, "Disabled", WARN);
                        }
                        chip(ui, &format!("{} declared permission(s)", permissions.len()), DIM);
                        if update.is_some() {
                            chip(ui, "Update available", accent());
                        } else {
                            chip(ui, "Installed version", DIM);
                        }
                    });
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
            if self.module_ui_loading {
                busy_indicator(ui, "Checking installed module interfaces…");
            }
            if let Some(ui_report) = self.module_ui_report.as_ref() {
                for issue in &ui_report.issues {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("Module interface loading issue").color(WARN).strong());
                        ui.label(issue.as_str());
                    });
                    ui.add_space(6.0);
                }
                if ui_report.issues.is_empty() && ui_report.disabled > 0 {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(dim(&format!("{} installed module(s) are disabled and will not load an interface.", ui_report.disabled)));
                    });
                }
            }
        });
        if let Some((module_id, version, metadata_url)) = update_request {
            self.tab = Tab::ModuleStore;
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


    }

    /// Global navigation is owned by Core. Game modules appear in Library,
    /// while module installation and configuration remain in their own areas.
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(6.0);
            if let Some(logo) = &self.logo {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(logo))
                        .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("Ferrum").size(17.0).strong());
                ui.label(RichText::new("Launcher").size(13.0).color(DIM));
            });
        });
        ui.add_space(26.0);
        ui.spacing_mut().item_spacing.y = 5.0;

        for (tab, label) in [
            (Tab::Library, "Library"),
            (Tab::Modpacks, "Modpacks"),
            (Tab::Modules, "Modules"),
        ] {
            if nav_item(ui, self.tab == tab || (tab == Tab::Modules && self.tab == Tab::ModuleStore), label, 0).clicked() {
                self.tab = tab;
                if tab == Tab::Modules {
                    if self.module_report.is_none() { self.refresh_module_inventory(); }
                    if !self.module_catalogue_loading { self.refresh_module_catalogue(); }
                }
                if tab == Tab::Modpacks { self.refresh(); }
            }
        }

        ui.add_space(14.0);
        ui.separator();
        ui.add_space(8.0);
        if nav_item(ui, self.tab == Tab::Settings || self.tab == Tab::Account, "Settings", 0).clicked() {
            self.tab = Tab::Settings;
        }

        ui.add_space((ui.available_height() - 62.0).max(8.0));
        egui::Frame::NONE
            .fill(CARD)
            .corner_radius(12)
            .inner_margin(Margin::symmetric(10, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical(|ui| {
                    ui.label(RichText::new("Ferrum Launcher").size(12.0).color(DIM));
                    ui.label(RichText::new("Aurora design").strong());
                });
            });
    }

    /// Artwork-led index of enabled game modules. Core owns the cards and
    /// navigation; each module supplies its game-specific screens.
    pub(super) fn installed_games_tab(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Library", "Your installed games and their Ferrum integrations", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.library_filter)
                    .hint_text("Search games or modules…")
                    .desired_width(210.0),
            );
            if !self.library_filter.is_empty() && ui.small_button("Clear").clicked() {
                self.library_filter.clear();
            }
            if ui.button("Manage modules").clicked() {
                self.tab = Tab::Modules;
                if self.module_report.is_none() { self.refresh_module_inventory(); }
            }
            if ui.button("Refresh").clicked() {
                self.refresh_module_inventory();
            }
        });

        if self.module_report.is_none() {
            self.refresh_module_inventory();
            busy_indicator(ui, "Loading installed game modules…");
            return;
        }

        // Library is based on installed manifests, not only on modules that
        // currently contribute a UI. This keeps installed games visible even
        // when a module's UI contribution is temporarily unavailable.
        let mut games: Vec<(String, String, String, String, usize, bool)> = self.module_report
            .as_ref()
            .into_iter()
            .flat_map(|report| report.modules.iter())
            .filter(|installed| !installed.manifest.game_ids.is_empty())
            .map(|installed| {
                let id = installed.manifest.id.clone();
                let title = installed.manifest.name.clone();
                let version = installed.manifest.version.clone();
                let description = installed.manifest.description.clone();
                let contribution = self.module_ui_registry.get(&id);
                let screen_count = contribution.map_or(0, |value| value.screens.len());
                (id, title, version, description, screen_count, contribution.is_some())
            })
            .collect();

        // Minecraft's launcher integration is still hosted by Core rather than
        // discovered as an external game module. Keep it visible in Library and
        // route it to the existing Modpacks workspace.
        let has_minecraft = games.iter().any(|(id, title, _, _, _, _)| {
            let identity = format!("{id} {title}").to_lowercase();
            identity.contains("minecraft")
        });
        if !has_minecraft {
            games.push((
                "io.github.waddon1.ferrum.minecraft-core".into(),
                "Minecraft".into(),
                "Core".into(),
                "Minecraft modpacks, instances and mod management".into(),
                1,
                true,
            ));
        }

        if games.is_empty() {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.add_space(18.0);
                    ui.label(RichText::new("No game modules are installed").size(19.0).strong());
                    ui.label(dim("Install a game module to add its game to your Library."));
                    ui.add_space(10.0);
                    if ui.add(primary("Browse modules")).clicked() {
                        self.tab = Tab::ModuleStore;
                        if !self.module_catalogue_loading { self.refresh_module_catalogue(); }
                    }
                    ui.add_space(14.0);
                });
            });
        }

        let filter = self.library_filter.trim().to_lowercase();
        let visible_games: Vec<_> = games.iter().filter(|(id, title, _, description, _, _)| {
            filter.is_empty()
                || id.to_lowercase().contains(&filter)
                || title.to_lowercase().contains(&filter)
                || description.to_lowercase().contains(&filter)
        }).collect();

        if !games.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(dim(&format!(
                    "{} game integration(s){}",
                    visible_games.len(),
                    if filter.is_empty() { String::new() } else { format!(" matching \"{}\"", self.library_filter.trim()) }
                )));
            });
        }

        if !games.is_empty() && visible_games.is_empty() {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("No matching games").strong());
                ui.label(dim("Try another game name, module ID or description."));
            });
        }

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            gutter(ui);
            let available_width = ui.available_width().max(1.0);
            // Compact portrait cases create a game-shelf layout rather than
            // stretching a handful of wide cards across the entire page.
            let min_case_width = 176.0;
            let columns = ((available_width + 12.0) / (min_case_width + 12.0))
                .floor()
                .max(1.0) as usize;
            let spacing = 12.0;
            let case_width = ((available_width - spacing * columns.saturating_sub(1) as f32)
                / columns as f32)
                .max(min_case_width.min(available_width));

            egui::Grid::new("library-game-case-shelf")
                .num_columns(columns)
                .spacing(egui::vec2(spacing, 14.0))
                .show(ui, |ui| {
                    for (index, (id, title, version, description, screen_count, has_ui)) in
                        visible_games.iter().enumerate()
                    {
                        card().show(ui, |ui| {
                            ui.set_width(case_width);
                            ui.vertical(|ui| {
                                let artwork_width = (case_width - 20.0).max(1.0);
                                self.icons.show_banner(
                                    ui,
                                    game_artwork_url(id, title),
                                    title,
                                    artwork_width,
                                    190.0,
                                );
                                ui.add_space(7.0);
                                ui.label(RichText::new(title).size(16.0).strong());
                                if !description.is_empty() {
                                    ui.add(
                                        egui::Label::new(dim(description))
                                            .wrap()
                                            .truncate(),
                                    );
                                }
                                let is_core_minecraft =
                                    id == "io.github.waddon1.ferrum.minecraft-core";
                                let version_label = if is_core_minecraft {
                                    "Built-in Ferrum integration".to_owned()
                                } else {
                                    format!("Module v{version}")
                                };
                                ui.label(dim(&version_label));
                                ui.add_space(5.0);
                                ui.horizontal_wrapped(|ui| {
                                    if *has_ui {
                                        chip(ui, "Available", accent());
                                    } else {
                                        chip(ui, "UI unavailable", WARN);
                                    }
                                });
                                if *has_ui {
                                    let label = if is_core_minecraft {
                                        "Open Minecraft"
                                    } else {
                                        "Manage game"
                                    };
                                    if ui.add(primary(label)).clicked() {
                                        if is_core_minecraft {
                                            self.tab = Tab::Modpacks;
                                        } else {
                                            self.active_module = Some(id.clone());
                                            self.active_module_screen = None;
                                            self.tab = Tab::ActiveModule;
                                        }
                                    }
                                    let management_summary = if is_core_minecraft {
                                        "Open your Minecraft modpacks and instances."
                                            .to_owned()
                                    } else {
                                        format!("{screen_count} management page(s) available")
                                    };
                                    ui.label(dim(&management_summary));
                                } else {
                                    ui.add_enabled(
                                        false,
                                        egui::Button::new("Management unavailable"),
                                    );
                                    ui.label(dim(
                                        "The module is installed, but has not provided a usable management interface.",
                                    ));
                                }
                            });
                        });
                        if (index + 1) % columns == 0 {
                            ui.end_row();
                        }
                    }
                });
        });

        // RDR2 remains a minimal Library placeholder until module development begins.
        let rdr2_present = games.iter().any(|(id, title, ..)| {
            let identity = format!("{id} {title}").to_lowercase();
            identity.contains("rdr2") || identity.contains("red dead redemption")
        });
        let show_rdr2 = !rdr2_present
            && (filter.is_empty() || "red dead redemption 2 rdr2".contains(&filter));
        if show_rdr2 {
            ui.add_space(8.0);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let artwork_width = ui.available_width();
                self.icons.show_banner(
                    ui,
                    game_artwork_url("rdr2", "Red Dead Redemption 2"),
                    "Red Dead Redemption 2",
                    artwork_width,
                    150.0,
                );
                ui.add_space(8.0);
                ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Red Dead Redemption 2").size(18.0).strong());
                            chip(ui, "Coming soon", WARN);
                        });
                        ui.label(dim("The RDR2 module has not entered development yet."));
                    });
            });
        }
    }

    pub(super) fn active_module_tab(&mut self, ui: &mut egui::Ui) {
        let Some(module_id) = self.active_module.clone() else {
            let mut back_to_library = false;
            page_header(ui, "No active module", "Install and enable a module from Module Store", |ui| {
                if ui.button("Back to Library").clicked() { back_to_library = true; }
            });
            if back_to_library { self.tab = Tab::Library; return; }
            return;
        };
        let Some(contribution) = self.module_ui_registry.get(&module_id).cloned() else {
            let mut back_to_library = false;
            page_header(ui, "Module unavailable", &module_id, |ui| {
                if ui.button("Back to Library").clicked() { back_to_library = true; }
            });
            if back_to_library { self.tab = Tab::Library; return; }
            ui.label(dim("Refresh the module list or enable an installed module."));
            return;
        };
        if contribution.screens.is_empty() {
            let mut back_to_library = false;
            page_header(ui, &module_id, "This module has not contributed any screens yet", |ui| {
                if ui.button("Back to Library").clicked() { back_to_library = true; }
            });
            if back_to_library { self.tab = Tab::Library; }
            return;
        }
        let module_title = match module_id.as_str() {
            crate::module_system::minecraft_client::MINECRAFT_MODULE_ID => "Minecraft",
            "io.github.waddon1.mass-effect" => "Mass Effect",
            _ => module_id.as_str(),
        };
        let installed_version = self.module_report.as_ref().and_then(|report| {
            report.modules.iter()
                .find(|installed| installed.manifest.id == module_id)
                .map(|installed| installed.manifest.version.clone())
        });
        let mut back_to_library = false;
        page_header(ui, module_title, "Game overview · game-specific management supplied by this module", |ui| {
            if let Some(version) = installed_version.as_deref() {
                chip(ui, &format!("Installed · v{version}"), SUCCESS);
            }
            if ui.button("Back to Library").clicked() {
                back_to_library = true;
            }
        });
        if back_to_library {
            self.tab = Tab::Library;
            return;
        }
        let action_in_progress = super::module_ui::any_action_running(&self.module_ui_status);
        if action_in_progress {
            ui.add_space(8.0);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Spinner::new());
                    ui.strong(format!("{module_title} operation in progress"));
                });
                ui.label(&self.module_status);
                ui.label(dim("Ferrum is working in the background. The action buttons will be re-enabled when it finishes."));
            });
        }
        // The module owns its page list. Keep it in the content area rather than
        // duplicating every page as a nested sidebar entry.
        let mut actions = super::module_ui::render(ui, &contribution, &self.module_ui_status);
        if actions.is_empty() {
            actions.extend(super::module_ui::take_refresh(ui.ctx(), &contribution, &mut self.module_ui_status));
        }
        if let Some((action_id, action)) = actions.into_iter().next() {
            self.module_ui_status.insert(
                format!("{}{action_id}", super::module_ui::ACTION_RUNNING_PREFIX),
                "running".to_owned(),
            );
            self.module_status = if action.method.contains("modpacks.install") {
                "Installing modpack: downloading files and preparing the Minecraft instance…".into()
            } else if action.method.contains("modrinth.search") {
                "Searching Modrinth…".into()
            } else {
                format!("Running module action: {}", action.method)
            };
            ui.ctx().request_repaint();
            let root = crate::util::root();
            let handle = self.handle.clone();
            let selected_contribution = contribution.clone();
            let progress_action_id = action_id.clone();
            std::thread::spawn(move || {
                let mut result = handle.block_on(crate::module_system::module_client::dispatch_ui_action_with_progress(
                    &root, &selected_contribution, &action,
                    |progress| {
                        let stage = progress.get("stage").and_then(serde_json::Value::as_str).unwrap_or("Working");
                        let file = progress.get("current_file").and_then(serde_json::Value::as_str);
                        let completed = progress.get("completed_files").and_then(serde_json::Value::as_u64);
                        let total = progress.get("total_files").and_then(serde_json::Value::as_u64);
                        let received = progress.get("bytes_received").and_then(serde_json::Value::as_u64);
                        let bytes_total = progress.get("bytes_total").and_then(serde_json::Value::as_u64);
                        let mut status = format!("Operation in progress: {stage}");
                        if let (Some(done), Some(all)) = (completed, total) {
                            status.push_str(&format!("\nFiles completed: {done} of {all}"));
                        }
                        if let (Some(done), Some(all)) = (received, bytes_total) {
                            if all > 0 { status.push_str(&format!("\nCurrent file: {:.1}%", done as f64 * 100.0 / all as f64)); }
                        }
                        if let Some(file) = file { status.push_str(&format!("\nFile: {file}")); }
                        events::emit(Event::ModuleUiActionProgress(progress_action_id.clone(), status));
                    }
                )).map_err(|error| format!("{error:#}"));

                // Microsoft device-code login must finish after the user approves
                // the displayed code. Keep this in the worker thread so the GUI
                // remains responsive while the module polls for completion.
                if action.method == "minecraft.account.begin_login" {
                    result = match result {
                        Ok(started) => {
                            let uri = started
                                .get("qr_url")
                                .or_else(|| started.get("verification_uri"))
                                .and_then(serde_json::Value::as_str);
                            let code = started
                                .get("user_code")
                                .and_then(serde_json::Value::as_str);
                            (|| -> Result<serde_json::Value, String> {
                                let uri = uri.ok_or("Minecraft sign-in did not return a Microsoft verification URL.")?;
                                let code = code.ok_or("Minecraft sign-in did not return a Microsoft device code.")?;
                                events::emit(Event::DeviceCode {
                                    uri: uri.to_owned(),
                                    code: code.to_owned(),
                                });
                                events::emit(Event::ModuleUiActionProgress(
                                    progress_action_id.clone(),
                                    "Microsoft sign-in started. Approve the request on your device; Ferrum is waiting for confirmation…".into(),
                                ));
                                if started.get("polling")
                                    .and_then(serde_json::Value::as_bool) == Some(true)
                                {
                                    // Newer modules complete device-code sign-in in a background
                                    // task. Poll account.status rather than calling the removed RPC.
                                    let expires_in = started
                                        .get("expires_in")
                                        .and_then(serde_json::Value::as_u64)
                                        .unwrap_or(900)
                                        .clamp(30, 1800);
                                    let deadline = std::time::Instant::now()
                                        + std::time::Duration::from_secs(expires_in);
                                    loop {
                                        let account_status = handle.block_on(
                                            crate::module_system::module_client::request_value(
                                                &root,
                                                &selected_contribution.module_id,
                                                "minecraft.account.status",
                                                serde_json::json!({}),
                                            )
                                        ).map_err(|error| format!("{error:#}"))?;

                                        match account_status.get("login_state")
                                            .and_then(serde_json::Value::as_str)
                                        {
                                            Some("complete") => {
                                                return Ok(serde_json::json!({
                                                    "signed_in": true,
                                                    "account_status": account_status
                                                }));
                                            }
                                            Some("failed") => {
                                                let message = account_status.get("message")
                                                    .and_then(serde_json::Value::as_str)
                                                    .unwrap_or("Microsoft sign-in failed.");
                                                return Err(message.to_owned());
                                            }
                                            _ if account_status.get("signed_in")
                                                .and_then(serde_json::Value::as_bool) == Some(true) =>
                                            {
                                                return Ok(serde_json::json!({
                                                    "signed_in": true,
                                                    "account_status": account_status
                                                }));
                                            }
                                            _ => {}
                                        }

                                        if std::time::Instant::now() >= deadline {
                                            return Err("Microsoft sign-in timed out. Start sign-in again.".into());
                                        }
                                        std::thread::sleep(std::time::Duration::from_secs(1));
                                    }
                                } else {
                                    // Older modules expose a one-shot completion RPC. Poll it
                                    // at Microsoft's requested interval instead of checking only
                                    // once before the user has had time to approve the request.
                                    let expires_in = started
                                        .get("expires_in")
                                        .and_then(serde_json::Value::as_u64)
                                        .unwrap_or(900)
                                        .clamp(30, 1800);
                                    let deadline = std::time::Instant::now()
                                        + std::time::Duration::from_secs(expires_in);
                                    let mut interval = started
                                        .get("interval")
                                        .and_then(serde_json::Value::as_u64)
                                        .unwrap_or(5)
                                        .clamp(5, 300);
                                    loop {
                                        if std::time::Instant::now() >= deadline {
                                            return Err("Microsoft sign-in timed out. Start sign-in again.".into());
                                        }
                                        std::thread::sleep(std::time::Duration::from_secs(interval));
                                        let mut completed = handle.block_on(
                                            crate::module_system::module_client::request_value(
                                                &root,
                                                &selected_contribution.module_id,
                                                "minecraft.account.complete_login",
                                                serde_json::json!({}),
                                            )
                                        ).map_err(|error| format!("{error:#}"))?;

                                        if completed.get("pending")
                                            .and_then(serde_json::Value::as_bool) == Some(true)
                                        {
                                            if completed.get("message")
                                                .and_then(serde_json::Value::as_str)
                                                .is_some_and(|message| message.contains("slower polling"))
                                            {
                                                interval = interval.saturating_add(5).min(300);
                                            }
                                            continue;
                                        }
                                        if completed.get("signed_in")
                                            .and_then(serde_json::Value::as_bool) != Some(true)
                                        {
                                            let message = completed.get("message")
                                                .and_then(serde_json::Value::as_str)
                                                .unwrap_or("Microsoft sign-in did not complete.");
                                            return Err(message.to_owned());
                                        }

                                        let account_status = handle.block_on(
                                            crate::module_system::module_client::request_value(
                                                &root,
                                                &selected_contribution.module_id,
                                                "minecraft.account.status",
                                                serde_json::json!({}),
                                            )
                                        ).map_err(|error| format!("{error:#}"))?;
                                        if let Some(object) = completed.as_object_mut() {
                                            object.insert("account_status".into(), account_status);
                                        }
                                        return Ok(completed);
                                    }
                                }
                            })()
                        }
                        Err(error) => Err(error),
                    };
                }

                let result = match result {
                    Ok(value) => Ok((action_id.clone(), value)),
                    Err(error) => Err((action_id, error)),
                };
                events::emit(Event::ModuleUiAction(result));
            });
        }
        if self.module_status.starts_with("Installing modpack:") {
            egui::Window::new("Installing Modpack")
                .frame(dialog_frame())
                .id(egui::Id::new("ferrum-modpack-install-progress"))
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    let min_width = responsive_dialog_min_width(ui.ctx(), 360.0);
                    ui.set_min_width(min_width);
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.strong("Installing modpack");
                    });
                    let details = self.module_status.strip_prefix("Installing modpack:").unwrap_or(&self.module_status).trim();
                    ui.label("Preparing the instance, downloading files, and installing the required Minecraft mod loader.");
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(details).monospace());
                    if let Some(line) = details.lines().find(|line| line.starts_with("Current file:")) {
                        if let Some(value) = line.split_whitespace().last().and_then(|v| v.trim_end_matches('%').parse::<f32>().ok()) {
                            let width = ui.available_width();
                            progress_bar(ui, value / 100.0, format!("{value:.1}% of current file"), width);
                        }
                    }
                    ui.add_space(4.0);
                    ui.label(dim("Installation continues in the background. This window updates as each stage progresses."));
                });
        }
        if !self.module_status.is_empty() && !super::module_ui::any_action_running(&self.module_ui_status) {
            ui.add_space(10.0);
            card().show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if super::module_ui::any_action_running(&self.module_ui_status)
                        || self.module_status.starts_with("Searching Modrinth…")
                        || self.module_status.starts_with("Running module action:")
                        || self.module_status.starts_with("Operation in progress:") {
                        ui.add(egui::Spinner::new());
                    }
                    ui.label(&self.module_status);
                });
            });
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
        card().show(ui, |ui| {
            ui.heading("Discover mods through the Minecraft module");
            ui.label(dim("Searches are filtered against this project's Minecraft version and loader. Adding a mod resolves required dependencies in the module."));
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut studio.source, "Modrinth".to_owned(), "Modrinth");
                ui.selectable_value(&mut studio.source, "CurseForge".to_owned(), "CurseForge");
            });
            let mut do_search = false;
            if studio.source == "Modrinth" {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Search");
                    ui.text_edit_singleline(&mut studio.query);
                    if ui.add_enabled(!studio.module_searching && !studio.module_adding, egui::Button::new("Search Modrinth")).clicked() { do_search = true; }
                });
            } else {
                ui.horizontal_wrapped(|ui| {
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
            if studio.module_checking_updates { ui.horizontal_wrapped(|ui| { ui.spinner(); ui.label("Checking for compatible updates…"); }); }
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
                ui.horizontal_wrapped(|ui| { ui.spinner(); ui.label(if studio.module_adding { "Adding mod and resolving dependencies…" } else if studio.module_loading_versions { "Loading compatible versions…" } else { "Searching…" }); });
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
                        ui.horizontal_wrapped(|ui| {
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
                        ui.horizontal_wrapped(|ui| {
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
            card().show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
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
                            ).await;
                            let result = match result {
                                Ok(value) => Ok((action_id.clone(), value)),
                                Err(error) => Err((action_id, format!("{error:#}"))),
                            };
                            events::emit(Event::ModuleUiAction(result));
                        });
                    }
                    if !self.module_status.is_empty() {
                        ui.label(dim(&self.module_status));
                    }
                    ui.separator();
                    ui.strong("Project workspace");
                    ui.horizontal_wrapped(|ui| {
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
                            ui.horizontal_wrapped(|ui| {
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
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Project name");
                                ui.text_edit_singleline(&mut self.packwiz_studio.name);
                            });
                            ui.horizontal_wrapped(|ui| {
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
                            ui.horizontal_wrapped(|ui| {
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
                        card().show(ui, |ui| {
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
                    ui.horizontal_wrapped(|ui| {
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
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Pack name");
                        ui.text_edit_singleline(&mut studio.name);
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Minecraft");
                        ui.text_edit_singleline(&mut studio.minecraft);
                        ui.label("Author");
                        ui.text_edit_singleline(&mut studio.author);
                    });
                    ui.horizontal_wrapped(|ui| {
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
                        ui.horizontal_wrapped(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut studio.curseforge_query)
                                .hint_text("CurseForge project/file URL, slug or ID"));
                            if ui.add_enabled(!is_busy && !studio.curseforge_query.trim().is_empty(), primary("Add mod")).clicked() {
                                action = Some((6, None));
                            }
                        });
                        ui.separator();
                        ui.label(dim("CurseForge credentials are configured in Minecraft → Minecraft Settings. This project workspace no longer stores or edits API keys."));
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
                    ui.horizontal_wrapped(|ui| {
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
                            ui.horizontal_wrapped(|ui| {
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
pub(super) fn compare_module_versions(left: &str, right: &str) -> std::cmp::Ordering {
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

pub(super) fn module_version_is_newer(candidate: &str, installed: &str) -> bool {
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

/// Shared sidebar navigation control. Uses a real egui button so it remains
/// keyboard- and controller-accessible while keeping the Aurora selection state.
fn nav_item(ui: &mut egui::Ui, selected: bool, label: &str, _icon: u8) -> egui::Response {
    let (fill, stroke, text) = if selected {
        (HOVER, Stroke::new(1.0, accent_dark()), TEXT)
    } else {
        (Color32::TRANSPARENT, Stroke::new(1.0, Color32::TRANSPARENT), DIM)
    };
    let button = egui::Button::new(RichText::new(label).strong().color(text))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(10)
        .min_size(egui::vec2(ui.available_width(), 38.0));
    ui.add_sized([ui.available_width(), 38.0], button)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
