//! Graphical front end (egui). Long jobs run on background threads and report through `events`.

use crate::events::{self, Event};
use crate::instance::{Instance, LaunchSettings};
use crate::launch;
use crate::modrinth::{self, Featured, Hit, PackVersion, UpdateInfo};
use crate::mods::{self, ModEntry, ModHit};
use crate::settings::{Accent, Settings};
use crate::updater::{self, ReleaseInfo};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Margin, RichText, Stroke, TextStyle,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use tokio::runtime::{Handle, Runtime};

const TITLE: &str = "Ferrum Launcher";
const LOGO_PNG: &[u8] = include_bytes!("../../packaging/icon.png");

mod browser;
mod module_ui;
mod theseus_manage;
mod icons;
mod pages;
mod theme;
mod windows;

use browser::open_url;
use icons::IconCache;
use theme::*;
use windows::{ContentKind, ContentState, EditState, InstanceDialog, ModsState, ModsTab, PackwizStudioState, TheseusModsState};

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Library,
    Modpacks,
    Modules,
    Settings,
    Featured,
    Browse,
    Studio,
    Account,
    InstalledModules,
    ModuleStore,
    ActiveModule,
}

pub struct App {
    _rt: Runtime,
    handle: Handle,
    rx: Receiver<Event>,
    logo: Option<egui::TextureHandle>,
    tab: Tab,
    library_filter: String,
    active_module: Option<String>,
    active_module_screen: Option<String>,
    featured: Vec<Featured>,
    featured_loading: bool,
    featured_sel: HashMap<String, usize>,
    icons: IconCache,
    updates: HashMap<String, UpdateInfo>,
    pending_update: Option<UpdateInfo>,
    checking: bool,
    check_failed: usize,
    instances: Vec<Instance>,
    theseus_instances: Vec<crate::module_system::minecraft_client::TheseusModpackInstance>,
    theseus_loading: bool,
    theseus_refresh_pending: bool,
    last_theseus_refresh: Instant,
    theseus_login_flow: Option<serde_json::Value>,
    theseus_login_code: String,
    theseus_account: Option<(String, String)>,
    theseus_login_loading: bool,
    theseus_mods: Option<TheseusModsState>,
    theseus_manage: Option<theseus_manage::ManageState>,
    confirm_delete: Option<String>,
    editing: Option<EditState>,
    mods: Option<ModsState>,
    content: Option<ContentState>,
    instance_dialog: Option<InstanceDialog>,
    java_test: Option<String>,
    settings: Settings,
    nexus_username: Option<String>,
    nexus_status: String,
    nexus_connecting: bool,
    nexus_files_loading: bool,
    nexus_lmp_files: Vec<serde_json::Value>,
    query: String,
    hits: Vec<Hit>,
    searched: bool,
    source: String,
    name: String,
    busy: bool,
    picking: bool,
    playing: bool,
    progress: Option<(String, usize, usize)>,
    log: Vec<String>,
    show_log: bool,
    drop_layer: egui::Id,
    device: Option<(String, String)>,
    device_qr: Option<egui::TextureHandle>,
    status: String,
    launcher_update: Option<ReleaseInfo>,
    launcher_update_checking: bool,
    launcher_update_installing: bool,
    launcher_update_message: String,
    launcher_update_popup: bool,
    create_instance_open: bool,
    create_instance_name: String,
    create_instance_mc: String,
    create_instance_loader: String,
    create_instance_loader_version: String,
    create_instance_versions: Vec<crate::mojang::VersionChoice>,
    create_instance_loader_versions: Vec<String>,
    create_instance_choices_loading: bool,
    create_instance_choices_loaded: bool,
    create_instance_choices_mc: String,
    create_instance_choices_loader: String,
    packwiz_studio: PackwizStudioState,
    module_report: Option<crate::module_system::registry::DiscoveryReport>,
    module_remove_confirm: Option<(String, String)>,
    module_status: String,
    module_catalogue: Option<crate::module_system::catalogue::RepositoryCatalogue>,
    module_catalogue_loading: bool,
    module_updates: Vec<(String, String, String, String, String)>,
    module_update_popup: bool,
    module_preview: Option<(crate::module_system::release::ModuleRelease, crate::module_system::manifest::ModuleManifest)>,
    module_preview_loading: bool,
    module_install_loading: bool,
    module_permission_selection: HashSet<crate::module_system::manifest::ModulePermission>,
    module_permission_confirm: Option<(String, String, crate::module_system::manifest::ModulePermission)>,
    module_ui_registry: crate::module_system::ui_registry::UiContributionRegistry,
    module_ui_status: HashMap<String, String>,
    module_ui_report: Option<crate::module_system::module_client::UiDiscoveryReport>,
    module_ui_loading: bool,
    minecraft_studio_ui: Option<crate::module_system::protocol::UiContribution>,
    minecraft_studio_ui_loading: bool,
    minecraft_studio_ui_error: Option<String>,
    minecraft_studio_project: Option<(crate::module_system::minecraft::StudioProjectOpenResponse, crate::module_system::minecraft::StudioProjectValidation, crate::module_system::minecraft::StudioModsListResponse)>,
    minecraft_studio_project_path: Option<String>,
    minecraft_studio_project_loading: bool,
}

pub fn run(rt: Runtime) -> eframe::Result<()> {
    set_accent(Settings::load().accent);
    let (tx, rx) = mpsc::channel();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_app_id("io.github.waddon1.FerrumLauncher")
        .with_inner_size([900.0, 600.0])
        .with_min_inner_size([560.0, 360.0]);
    if let Ok(img) = image::load_from_memory(LOGO_PNG) {
        let img = img.to_rgba8();
        viewport = viewport.with_icon(egui::IconData {
            width: img.width(),
            height: img.height(),
            rgba: img.into_raw(),
        });
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            apply_theme(&ctx);
            let repaint = ctx.clone();
            events::install(tx, move || repaint.request_repaint());
            Ok(Box::new(App::new(rt, rx, &ctx)))
        }),
    )
}

// ---- helpers ---------------------------------------------------------------------------------

fn pretty_loader(l: &str) -> &str {
    match l {
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        o => o,
    }
}

fn version_label(v: &PackVersion) -> String {
    let loaders: Vec<&str> = v.loaders.iter().map(|l| pretty_loader(l)).collect();
    format!(
        "{}  -  Minecraft {}  -  {}",
        v.number,
        v.mc.join(", "),
        loaders.join("/")
    )
}

fn instance_name(title: &str, v: &PackVersion) -> String {
    format!("{} {}", title, v.mc.first().cloned().unwrap_or_default())
}

/// A short message for the UI; the full technical error goes to the log.
fn friendly(detail: &str) -> String {
    events::say(format!("ERROR: {detail}"));
    if detail.contains("error sending request") || detail.contains("dns error") {
        "Couldn't reach Modrinth. Check your connection and try again.".to_string()
    } else {
        detail.to_string()
    }
}

fn is_microsoft_url(url: &str) -> bool {
    reqwest::Url::parse(url)
        .ok()
        .filter(|u| u.scheme() == "https")
        .and_then(|u| u.host_str().map(str::to_owned))
        .is_some_and(|h| {
            ["microsoft.com", "microsoftonline.com", "live.com"]
                .iter()
                .any(|d| h == *d || h.ends_with(&format!(".{d}")))
        })
}

impl App {
    fn new(rt: Runtime, rx: Receiver<Event>, ctx: &egui::Context) -> Self {
        let settings = Settings::load();
        let logo = image::load_from_memory(LOGO_PNG).ok().map(|img| {
            let img = img.thumbnail(96, 96).to_rgba8();
            let ci = egui::ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            );
            ctx.load_texture("app-logo", ci, egui::TextureOptions::LINEAR)
        });
        let handle = rt.handle().clone();
        let mut app = Self {
            handle: handle.clone(),
            _rt: rt,
            rx,
            logo,
            tab: Tab::Library,
            library_filter: String::new(),
            active_module: None,
            active_module_screen: None,
            featured: vec![],
            featured_loading: false,
            featured_sel: HashMap::new(),
            icons: IconCache::new(handle),
            updates: HashMap::new(),
            pending_update: None,
            checking: false,
            check_failed: 0,
            instances: vec![],
            theseus_instances: vec![],
            theseus_loading: false,
            theseus_refresh_pending: false,
            last_theseus_refresh: Instant::now(),
            theseus_login_flow: None,
            theseus_login_code: String::new(),
            theseus_account: None,
            theseus_login_loading: false,
            theseus_mods: None,
            theseus_manage: None,
            confirm_delete: None,
            editing: None,
            mods: None,
            content: None,
            instance_dialog: None,
            java_test: None,
            settings,
            nexus_username: None,
            nexus_status: "Checking Nexus account status...".into(),
            nexus_connecting: false,
            nexus_files_loading: false,
            nexus_lmp_files: Vec::new(),
            query: String::new(),
            hits: vec![],
            searched: false,
            source: String::new(),
            name: String::new(),
            busy: false,
            picking: false,
            playing: false,
            progress: None,
            log: vec![],
            show_log: false,
            drop_layer: egui::Id::unique("waddon1-drop-overlay"),
            device: None,
            device_qr: None,
            status: "Ready.".into(),
            launcher_update: None,
            launcher_update_checking: false,
            launcher_update_installing: false,
            launcher_update_message: "Check GitHub for the latest launcher release.".into(),
            launcher_update_popup: false,
            create_instance_open: false,
            create_instance_name: String::new(),
            create_instance_mc: String::new(),
            create_instance_loader: "fabric".into(),
            create_instance_loader_version: String::new(),
            create_instance_versions: Vec::new(),
            create_instance_loader_versions: Vec::new(),
            create_instance_choices_loading: false,
            create_instance_choices_loaded: false,
            create_instance_choices_mc: String::new(),
            create_instance_choices_loader: String::new(),
            packwiz_studio: PackwizStudioState::default(),
            module_report: None,
            module_remove_confirm: None,
            module_status: String::new(),
            module_catalogue: None,
            module_catalogue_loading: false,
            module_updates: Vec::new(),
            module_update_popup: false,
            module_preview: None,
            module_preview_loading: false,
            module_install_loading: false,
            module_permission_selection: HashSet::new(),
            module_permission_confirm: None,
            module_ui_registry: crate::module_system::ui_registry::UiContributionRegistry::default(),
            module_ui_status: HashMap::new(),
            module_ui_report: None,
            module_ui_loading: false,
            minecraft_studio_ui: None,
            minecraft_studio_ui_loading: false,
            minecraft_studio_ui_error: None,
            minecraft_studio_project: None,
            minecraft_studio_project_path: None,
            minecraft_studio_project_loading: false,
        };
        app.check_nexus_status();
        app.refresh();
        app.refresh_module_inventory(); // discover enabled module navigation at startup
        app.refresh_module_catalogue(); // check installed modules for updates on every start
        app.check_updates(); // look for modpack updates on every start
        if updater::is_flatpak_install() {
            // Flatpak's system updater owns launcher updates; never show an
            // AppImage/GitHub self-update promotion inside the Flatpak build.
            app.launcher_update = None;
            app.launcher_update_popup = false;
            app.launcher_update_message =
                "Launcher updates are managed by Flatpak.".into();
        } else {
            app.check_launcher_update(); // notify when a launcher update is available
        }
        app
    }

    fn refresh(&mut self) {
        self.instances = Instance::list().unwrap_or_default();
        self.refresh_theseus_instances();
    }

    fn refresh_theseus_instances(&mut self) {
        if self.theseus_loading {
            // Do not lose refresh requests made after an install/import finishes.
            // The active query may have started before the new instance existed.
            self.theseus_refresh_pending = true;
            return;
        }
        self.theseus_refresh_pending = false;
        self.theseus_loading = true;
        self.last_theseus_refresh = Instant::now();
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let root = crate::util::root();
            let result = h.block_on(
                crate::module_system::minecraft_client::list_theseus_modpacks(&root)
            )
            .map(|instances| instances.unwrap_or_default())
            .map_err(|error| format!("{error:#}"));
            events::emit(Event::TheseusInstances(result));
            let accounts = h.block_on(
                crate::module_system::minecraft_client::list_theseus_accounts(&root)
            )
            .map(|accounts| accounts.unwrap_or(serde_json::Value::Null))
            .map_err(|error| format!("{error:#}"));
            events::emit(Event::TheseusAccounts(accounts));
        });
    }

    fn push_log(&mut self, line: String) {
        self.log.push(line);
        if self.log.len() > 800 {
            self.log.drain(..200);
        }
    }

    fn fail(&mut self, e: &str) {
        self.status = format!("Error: {e}");
        self.push_log(format!("ERROR: {e}"));
        self.show_log = true;
    }

    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Event::Log(l) => self.push_log(l),
                Event::Progress { label, done, total } => {
                    self.progress = Some((label, done, total));
                }
                Event::DeviceCode { uri, code } => {
                    if is_microsoft_url(&uri) {
                        open_url(&uri);
                    }
                    let qr_texture = qrcode::QrCode::new(uri.as_bytes()).ok().map(|qr| {
                        let modules = qr.width();
                        let quiet_zone = 4usize;
                        let scale = 5usize;
                        let dimension = (modules + quiet_zone * 2) * scale;
                        let mut pixels = vec![Color32::WHITE; dimension * dimension];
                        for y in 0..modules {
                            for x in 0..modules {
                                if qr[(x, y)] == qrcode::Color::Dark {
                                    let left = (x + quiet_zone) * scale;
                                    let top = (y + quiet_zone) * scale;
                                    for dy in 0..scale {
                                        for dx in 0..scale {
                                            pixels[(top + dy) * dimension + left + dx] = Color32::BLACK;
                                        }
                                    }
                                }
                            }
                        }
                        let image = egui::ColorImage::new([dimension, dimension], pixels);
                        ctx.load_texture("microsoft-device-code-qr", image, egui::TextureOptions::NEAREST)
                    });
                    self.device_qr = qr_texture;
                    self.device = Some((uri, code));
                }
                Event::TheseusModsLoaded { instance_id, result } => {
                    if let Some(state) = self.theseus_mods.as_mut()
                        && state.instance.id == instance_id
                    {
                        state.loading = false;
                        match result {
                            Ok(entries) => {
                                state.entries = entries;
                                state.message = None;
                            }
                            Err(error) => state.message = Some((false, error)),
                        }
                    }
                }
                Event::TheseusModSearch { instance_id, result } => {
                    if let Some(state) = self.theseus_mods.as_mut()
                        && state.instance.id == instance_id
                    {
                        state.searching = false;
                        match result {
                            Ok(results) => {
                                state.add_results = results;
                                state.message = Some((true, format!("Found {} compatible mod(s).", state.add_results.len())));
                            }
                            Err(error) => state.message = Some((false, format!("Mod search failed: {error}"))),
                        }
                    }
                }
                Event::TheseusModVersions { instance_id, project_id, result } => {
                    if let Some(state) = self.theseus_mods.as_mut()
                        && state.instance.id == instance_id
                    {
                        state.loading_versions.remove(&project_id);
                        match result {
                            Ok(versions) if !versions.is_empty() => {
                                state.selected_versions.insert(project_id.clone(), versions[0].0.clone());
                                state.versions.insert(project_id, versions);
                            }
                            Ok(_) => state.message = Some((false, "No compatible versions were found for this Minecraft version and loader.".into())),
                            Err(error) => state.message = Some((false, format!("Could not load compatible versions: {error}"))),
                        }
                    }
                }
                Event::TheseusModPreview { instance_id, result } => {
                    if let Some(state) = self.theseus_mods.as_mut()
                        && state.instance.id == instance_id
                    {
                        state.previewing = false;
                        match result {
                            Ok(preview) => {
                                state.preview = Some(preview);
                                state.message = Some((true, "Dependency plan ready. Review it before installing.".into()));
                            }
                            Err(error) => state.message = Some((false, format!("Dependency preview failed: {error}"))),
                        }
                    }
                }
                Event::TheseusModAction { instance_id, result } => {
                    let mut reload = false;
                    if let Some(state) = self.theseus_mods.as_mut()
                        && state.instance.id == instance_id
                    {
                        state.working = false;
                        state.installing = false;
                        match result {
                            Ok(message) => {
                                state.message = Some((true, message));
                                state.confirm_remove = None;
                                reload = true;
                            }
                            Err(error) => state.message = Some((false, error)),
                        }
                    }
                    if reload { self.reload_theseus_mods(); }
                }
                Event::TheseusAccounts(result) => {
                    if let Ok(snapshot) = result {
                        let active = snapshot.get("users").and_then(serde_json::Value::as_array)
                            .and_then(|users| users.iter().find(|user| user.get("active").and_then(serde_json::Value::as_bool).unwrap_or(false)));
                        self.theseus_account = active.and_then(|user| Some((
                            user.get("name")?.as_str()?.to_owned(),
                            user.get("uuid")?.as_str()?.to_owned(),
                        )));
                    }
                }
                Event::TheseusLoginStarted(result) => {
                    self.theseus_login_loading = false;
                    match result {
                        Ok(flow) => {
                            if let Some(uri) = flow.get("auth_request_uri").and_then(serde_json::Value::as_str) {
                                open_url(uri);
                            }
                            self.theseus_login_flow = Some(flow);
                            self.status = "Complete Microsoft sign-in in your browser, then paste the returned code.".into();
                        }
                        Err(error) => self.fail(&format!("Could not start Microsoft sign-in: {error}")),
                    }
                }
                Event::TheseusLoginFinished(result) => {
                    self.theseus_login_loading = false;
                    match result {
                        Ok(account) => {
                            let name = account.get("name").and_then(serde_json::Value::as_str).unwrap_or("Microsoft account").to_owned();
                            let uuid = account.get("uuid").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
                            self.theseus_account = Some((name.clone(), uuid));
                            self.theseus_login_flow = None;
                            self.theseus_login_code.clear();
                            self.status = format!("Signed in to Minecraft as {name}.");
                            self.refresh();
                        }
                        Err(error) => self.fail(&format!("Microsoft sign-in failed: {error}")),
                    }
                }
                Event::TheseusInstances(result) => {
                    self.theseus_loading = false;
                    match result {
                        Ok(instances) => {
                            let previous = std::mem::take(&mut self.theseus_instances);
                            self.theseus_instances = instances.into_iter().map(|mut current| {
                                if current.update_check_failed {
                                    if let Some(last_good) = previous.iter().find(|old| old.id == current.id) {
                                        current.pack_name.clone_from(&last_good.pack_name);
                                        current.pack_version.clone_from(&last_good.pack_version);
                                        current.icon_url.clone_from(&last_good.icon_url);
                                        current.update_version.clone_from(&last_good.update_version);
                                    }
                                }
                                current
                            }).collect();
                        },
                        Err(error) => self.push_log(format!("Theseus Library refresh failed: {error}")),
                    }
                    if self.theseus_refresh_pending {
                        self.refresh_theseus_instances();
                    }
                }
                Event::Featured(list) => {
                    self.featured_loading = false;
                    self.featured = list;
                    if self.featured.is_empty() {
                        self.status = "Couldn't load the featured modpacks.".into();
                    }
                }
                Event::Icon { url, image } => self.icons.finish(ctx, url, image),
                Event::Updates(list, failed) => {
                    self.checking = false;
                    self.check_failed = failed;
                    self.refresh();
                    self.updates = list.into_iter().map(|u| (u.instance.clone(), u)).collect();
                    let n = self.updates.len();
                    if n > 0 {
                        self.status = format!(
                            "{n} modpack update{} available (Library tab).",
                            if n == 1 { "" } else { "s" }
                        );
                    }
                }
                Event::Hits(h) => {
                    self.hits = h;
                    self.searched = true;
                }
                Event::JavaTest(msg) => self.java_test = Some(msg),
                Event::NexusStatus(result) => {
                    match result {
                        Ok(Some(username)) => {
                            self.nexus_status = format!("Connected as {username}");
                            self.nexus_username = Some(username);
                        }
                        Ok(None) => {
                            self.nexus_status = "Not connected to Nexus Mods.".into();
                            self.nexus_username = None;
                        }
                        Err(error) => {
                            self.nexus_status = format!("Could not check Nexus account: {error}");
                            self.push_log(format!("Nexus account check failed: {error}"));
                        }
                    }
                }
                Event::NexusSsoFinished(result) => {
                    self.nexus_connecting = false;
                    match result {
                        Ok(username) => {
                            self.nexus_status = format!("Connected as {username}");
                            self.nexus_username = Some(username.clone());
                            self.status = format!("Connected to Nexus Mods as {username}.");
                            self.push_log(format!("Nexus SSO completed for {username}."));
                        }
                        Err(error) => {
                            self.nexus_status = format!("Connection failed: {error}");
                            self.fail(&format!("Nexus SSO failed: {error}"));
                        }
                    }
                }
                Event::NexusLogoutFinished(result) => {
                    self.nexus_connecting = false;
                    match result {
                        Ok(()) => {
                            self.nexus_username = None;
                            self.nexus_lmp_files.clear();
                            self.nexus_files_loading = false;
                            self.nexus_status = "Disconnected from Nexus Mods.".into();
                            self.status = "Nexus Mods account disconnected.".into();
                        }
                        Err(error) => {
                            self.nexus_status = format!("Could not disconnect: {error}");
                            self.fail(&format!("Could not disconnect Nexus Mods: {error}"));
                        }
                    }
                }
                Event::NexusModFiles(result) => {
                    self.nexus_files_loading = false;
                    match result {
                        Ok(files) => {
                            let count = files.len();
                            self.nexus_lmp_files = files;
                            self.status = format!("Loaded {count} LMP files from Nexus Mods.");
                        }
                        Err(error) => {
                            self.fail(&format!("Could not retrieve LMP files from Nexus Mods: {error}"));
                        }
                    }
                }
                Event::InstanceChoices { versions, loader_versions, mc, loader, error } => {
                    if self.create_instance_choices_mc == mc && self.create_instance_choices_loader == loader {
                        self.create_instance_versions = versions;
                        self.create_instance_loader_versions = loader_versions;
                        self.create_instance_choices_loading = false;
                        self.create_instance_choices_loaded = true;
                        if !self.create_instance_loader_versions.is_empty()
                            && !self.create_instance_loader_versions.contains(&self.create_instance_loader_version)
                        {
                            self.create_instance_loader_version = self.create_instance_loader_versions[0].clone();
                        }
                        if let Some(e) = error {
                            self.push_log(format!("Version lookup: {e}"));
                        }
                    }
                },
                Event::ModsListed { instance, mods } => {
                    if let Some(m) = self.mods.as_mut()
                        && m.inst.name == instance
                    {
                        m.entries = mods;
                        m.loading = false;
                    }
                }
                Event::ModsEnriched { instance, projects } => {
                    if let Some(m) = self.mods.as_mut()
                        && m.inst.name == instance
                    {
                        for e in &mut m.entries {
                            if let Some(p) = projects.get(&e.sha1) {
                                e.project = Some(p.clone());
                            }
                        }
                        m.entries.sort_by_key(|e| e.display_name().to_lowercase());
                    }
                }
                Event::ContentHits(h) => {
                    if let Some(c) = self.content.as_mut() {
                        c.results = h;
                        c.searching = false;
                    }
                }
                Event::ContentDone(r) => {
                    if let Some(c) = self.content.as_mut() {
                        c.working = false;
                        c.searching = false;
                        match &r {
                            Ok(msg) => {
                                c.message = Some((true, msg.clone()));
                                c.entries = windows::content_entries_for_ui(&c.inst, c.kind);
                            }
                            Err(e) => c.message = Some((false, e.clone())),
                        }
                    }
                    match r {
                        Ok(msg) => { self.status.clone_from(&msg); self.push_log(msg); }
                        Err(e) => self.push_log(format!("ERROR: {e}")),
                    }
                }
                Event::ModHits(h) => {
                    if let Some(m) = self.mods.as_mut() {
                        m.results = h;
                        m.searching = false;
                        m.searched = true;
                    }
                }
                Event::PackwizInventory(items) => {
                    self.busy = false;
                    self.packwiz_studio.inventory = items;
                    self.packwiz_studio.message = Some((true, "Loaded Packwiz mod inventory.".into()));
                }
                Event::PackwizUpdates { updates, errors } => {
                    self.busy = false;
                    self.packwiz_studio.update_checking = false;
                    let count = updates.len();
                    self.packwiz_studio.updates = updates;
                    self.packwiz_studio.update_errors = errors;
                    let failed = self.packwiz_studio.update_errors.len();
                    self.packwiz_studio.message = Some((failed == 0, format!(
                        "Update check complete: {count} update(s) available; {failed} check(s) failed. Review each mod before applying."
                    )));
                }
                Event::PackwizModUpdate { file, result } => {
                    self.busy = false;
                    match result {
                        Ok(message) => {
                            self.packwiz_studio.updates.retain(|update| update.file != file);
                            self.packwiz_studio.message = Some((true, message.clone()));
                            self.status = message.clone();
                            self.push_log(message);
                            let project_dir = std::path::PathBuf::from(self.packwiz_studio.directory.trim());
                            let handle = self.handle.clone();
                            handle.spawn(async move {
                                if let Ok(items) = crate::packwiz::refresh_inventory(&project_dir).await {
                                    events::emit(Event::PackwizInventory(items));
                                }
                            });
                        }
                        Err(error) => {
                            self.packwiz_studio.message = Some((false, error.clone()));
                            self.push_log(format!("ERROR: {error}"));
                        }
                    }
                }
                Event::PackwizVersions { file, page, versions, has_more, error } => {
                    self.busy = false;
                    if let Some(error) = error {
                        self.packwiz_studio.message = Some((false, error));
                    } else {
                        if let Some(item) = self.packwiz_studio.inventory.iter_mut().find(|item| item.file == file) {
                            if page == 0 {
                                item.available_versions = versions;
                            } else {
                                for version in versions {
                                    if !item.available_versions.iter().any(|existing| existing.id == version.id) {
                                        item.available_versions.push(version);
                                    }
                                }
                            }
                            item.versions_page = page;
                            item.versions_has_more = has_more;
                        }
                        self.packwiz_studio.message = Some((true, "Loaded compatible CurseForge releases.".into()));
                    }
                }
                Event::PackwizHits(h) => {
                    self.packwiz_studio.results = h;
                    self.packwiz_studio.searching = false;
                    self.packwiz_studio.message = None;
                }
                Event::PackwizLoaderVersions { mc, loader, versions, error } => {
                    let studio = &mut self.packwiz_studio;
                    studio.loader_versions_loading = false;
                    if studio.minecraft == mc && studio.loader == loader {
                        studio.loader_versions = versions;
                        if let Some(error) = error { studio.message = Some((false, error)); }
                        else if studio.loader_versions.is_empty() { studio.message = Some((false, "No compatible loader versions were found.".into())); }
                        else if !studio.loader_versions.contains(&studio.loader_version) { studio.loader_version = studio.loader_versions[0].clone(); }
                    }
                }
                Event::PackwizProgress(message) => {
                    self.packwiz_studio.message = Some((true, message));
                }
                Event::PackwizDone(result) => {
                    self.busy = false;
                    self.packwiz_studio.searching = false;
                    match result {
                        Ok(message) => {
                            let project_dir = std::path::PathBuf::from(self.packwiz_studio.directory.trim());
                            let handle = self.handle.clone();
                            handle.spawn(async move {
                                if let Ok(items) = crate::packwiz::refresh_inventory(&project_dir).await {
                                    events::emit(Event::PackwizInventory(items));
                                }
                            });
                            self.packwiz_studio.message = Some((true, message.clone()));
                            self.status = message.clone();
                            self.push_log(message);
                        }
                        Err(error) => {
                            self.packwiz_studio.message = Some((false, error.clone()));
                            self.push_log(format!("ERROR: {error}"));
                        }
                    }
                }
                Event::ModsDone(r) => {
                    let mut reload = false;
                    if let Some(m) = self.mods.as_mut() {
                        m.working = false;
                        m.searching = false;
                        match &r {
                            Ok(msg) => {
                                m.message = Some((true, msg.clone()));
                                reload = true;
                            }
                            Err(e) => m.message = Some((false, e.clone())),
                        }
                    }
                    match r {
                        Ok(msg) => {
                            self.status.clone_from(&msg);
                            self.push_log(msg);
                        }
                        Err(e) => self.push_log(format!("ERROR: {e}")),
                    }
                    if reload {
                        self.reload_mods();
                    }
                }
                Event::FilePicked(r) => {
                    self.picking = false;
                    match r {
                        Ok(Some(path)) => {
                            self.source = path.clone();
                            self.begin_theseus_import(path);
                        }
                        Ok(None) => {}
                        Err(e) => self.status = format!("Couldn't open a file picker: {e}"),
                    }
                }
                Event::TaskDone(r) => {
                    self.busy = false;
                    self.progress = None;
                    self.device = None;
                    match r {
                        Ok(m) => {
                            let updated = m.starts_with("Updated");
                            let instance_changed = m.starts_with("Renamed instance") || m.starts_with("Duplicated ");
                            if instance_changed {
                                self.refresh();
                                self.updates.clear();
                                self.check_updates();
                            }
                            self.status.clone_from(&m);
                            self.push_log(m);
                            if updated {
                                self.check_updates();
                            }
                        }
                        Err(e) => self.fail(&e),
                    }
                    self.refresh();
                }
                Event::LauncherUpdateCheck(result) => {
                    self.launcher_update_checking = false;
                    match result {
                        Ok(Some(info)) => {
                            self.launcher_update_message = format!("Version {} is available.", info.version);
                            self.launcher_update = Some(info);
                            self.launcher_update_popup = true;
                        }
                        Ok(None) => {
                            self.launcher_update = None;
                            self.launcher_update_message = format!("You're running the latest version ({}).", env!("CARGO_PKG_VERSION"));
                        }
                        Err(e) => self.launcher_update_message = format!("Update check failed: {e}"),
                    }
                }
                Event::ModuleReleasePreview(result) => {
                    self.module_preview_loading = false;
                    match result {
                        Ok((release, manifest)) => {
                            self.module_permission_selection.clear();
                            let mut permission_warning = None;
                            match crate::module_system::permissions::PermissionStore::load(&crate::util::root()) {
                                Ok(store) => match store.missing_permissions(&manifest) {
                                    Ok(missing) => {
                                        for declaration in &manifest.permissions {
                                            if !missing.contains(&declaration.permission) {
                                                self.module_permission_selection.insert(declaration.permission);
                                            }
                                        }
                                    }
                                    Err(error) => permission_warning = Some(format!("{error:#}")),
                                },
                                Err(error) => permission_warning = Some(format!("{error:#}")),
                            }
                            self.module_status = if let Some(error) = permission_warning {
                                format!("Release {} is ready for review, but saved approvals could not be loaded; none are assumed: {error}", release.version)
                            } else {
                                format!("Release {} is ready for permission review. No files have been installed.", release.version)
                            };
                            self.module_preview = Some((release, manifest));
                        }
                        Err(error) => {
                            self.module_status = format!("Release preview failed: {error}");
                            self.push_log(format!("Module release preview error: {error}"));
                        }
                    }
                }
                Event::MinecraftStudioProject(result) => {
                    self.minecraft_studio_project_loading = false;
                    match result {
                        Ok(project) => {
                            self.minecraft_studio_project = Some(project);
                            self.status = "Packwiz project opened through the Minecraft module.".into();
                        }
                        Err(error) => {
                            self.minecraft_studio_project = None;
                            self.fail(&format!("Minecraft module could not open the project: {error}"));
                        }
                    }
                }
                Event::MinecraftStudioModrinthSearch(result) => {
                    self.packwiz_studio.module_searching = false;
                    match result {
                        Ok(response) => {
                            self.packwiz_studio.module_modrinth_results = response.results;
                            self.packwiz_studio.message = Some((true, format!("Found {} compatible Modrinth project(s).", self.packwiz_studio.module_modrinth_results.len())));
                        }
                        Err(error) => self.packwiz_studio.message = Some((false, format!("Modrinth search failed: {error}"))),
                    }
                }
                Event::MinecraftStudioCurseForgeSearch(result) => {
                    self.packwiz_studio.module_searching = false;
                    match result {
                        Ok(response) => {
                            self.packwiz_studio.module_curseforge_results = response.projects;
                            self.packwiz_studio.message = Some((true, format!("Found {} compatible CurseForge project(s).", self.packwiz_studio.module_curseforge_results.len())));
                        }
                        Err(error) => self.packwiz_studio.message = Some((false, format!("CurseForge search failed: {error}"))),
                    }
                }
                Event::MinecraftStudioModrinthVersions(result) => {
                    self.packwiz_studio.module_loading_versions = false;
                    match result {
                        Ok(response) => self.packwiz_studio.module_modrinth_versions = response.versions,
                        Err(error) => self.packwiz_studio.message = Some((false, format!("Could not load Modrinth versions: {error}"))),
                    }
                }
                Event::MinecraftStudioCurseForgeVersions(result) => {
                    self.packwiz_studio.module_loading_versions = false;
                    match result {
                        Ok(response) => self.packwiz_studio.module_curseforge_versions = response.versions,
                        Err(error) => self.packwiz_studio.message = Some((false, format!("Could not load CurseForge versions: {error}"))),
                    }
                }
                Event::MinecraftStudioModrinthUpdates(result) => {
                    self.packwiz_studio.module_checking_updates = false;
                    match result {
                        Ok(response) => {
                            self.packwiz_studio.module_modrinth_updates = response.updates;
                            self.packwiz_studio.message = Some((true, format!("{} Modrinth update(s) available.", self.packwiz_studio.module_modrinth_updates.len())));
                        }
                        Err(error) => self.packwiz_studio.message = Some((false, format!("Modrinth update check failed: {error}"))),
                    }
                }
                Event::MinecraftStudioCurseForgeUpdates(result) => {
                    self.packwiz_studio.module_checking_updates = false;
                    match result {
                        Ok(response) => {
                            self.packwiz_studio.module_curseforge_updates = response.updates;
                            self.packwiz_studio.message = Some((true, format!("{} CurseForge update(s) available.", self.packwiz_studio.module_curseforge_updates.len())));
                        }
                        Err(error) => self.packwiz_studio.message = Some((false, format!("CurseForge update check failed: {error}"))),
                    }
                }
                Event::MinecraftStudioModAdded(result) => {
                    self.packwiz_studio.module_adding = false;
                    match result {
                        Ok(message) => {
                            self.packwiz_studio.message = Some((true, message));
                            self.reload_minecraft_studio_project();
                        },
                        Err(error) => self.packwiz_studio.message = Some((false, format!("Could not add mod: {error}"))),
                    }
                }
                Event::MinecraftStudioUi(result) => {
                    self.minecraft_studio_ui_loading = false;
                    match result {
                        Ok(contribution) => {
                            if let Err(error) = contribution.validate(crate::module_system::minecraft_client::MINECRAFT_MODULE_ID) {
                                self.minecraft_studio_ui_error = Some(format!("Module UI rejected: {error}"));
                                self.minecraft_studio_ui = None;
                            } else {
                                self.minecraft_studio_ui_error = None;
                                self.minecraft_studio_ui = Some(contribution);
                            }
                        }
                        Err(error) => {
                            self.minecraft_studio_ui_error = Some(error);
                            self.minecraft_studio_ui = None;
                        }
                    }
                }
                Event::ModuleInstalled(result) => {
                    self.module_install_loading = false;
                    match result {
                        Ok(path) => {
                            self.module_status = format!("Installed module package at {path}.");
                            self.module_preview = None;
                            self.module_permission_selection.clear();
                            self.refresh_module_inventory();
                        }
                        Err(error) => {
                            self.module_status = format!("Module installation failed: {error}");
                            self.push_log(format!("Module installation error: {error}"));
                        }
                    }
                }
                Event::ModuleUiActionProgress(action_id, status) => {
                    self.module_ui_status.insert(
                        format!("{}{action_id}", module_ui::ACTION_PROGRESS_PREFIX),
                        status.clone(),
                    );
                    self.module_status = status;
                }
                Event::ModuleUiAction(result) => {
                    match result {
                        Ok((action_id, value)) => {
                            self.module_ui_status.remove(&format!("{}{action_id}", module_ui::ACTION_RUNNING_PREFIX));
                            self.module_ui_status.remove(&format!("{}{action_id}", module_ui::ACTION_PROGRESS_PREFIX));
                            if value.get("signed_in").and_then(serde_json::Value::as_bool) == Some(true) {
                                self.device = None;
                                self.device_qr = None;
                            }
                            if let Some(account_status) = value.get("account_status") {
                                let display = serde_json::to_string(account_status)
                                    .unwrap_or_else(|_| account_status.to_string());
                                self.module_ui_status.insert("account-status".into(), display);
                            }
                            let display = serde_json::to_string(&value).unwrap_or_else(|_| value.to_string());
                            self.module_ui_status.insert(action_id.clone(), display);
                            for key in module_ui::requested_refreshes(&value) {
                                self.module_ui_status.insert(format!("{}{key}", module_ui::REFRESH_PREFIX), String::new());
                            }
                            self.module_status = "Operation completed successfully.".into();
                        }
                        Err((action_id, error)) => {
                            self.module_ui_status.remove(&format!("{}{action_id}", module_ui::ACTION_RUNNING_PREFIX));
                            self.module_ui_status.remove(&format!("{}{action_id}", module_ui::ACTION_PROGRESS_PREFIX));
                            self.module_ui_status.insert(action_id, format!("Operation failed: {error}"));
                            self.module_status = if error.to_ascii_lowercase().contains("permission")
                                && error.to_ascii_lowercase().contains("not been approved") {
                                "Permission approval required: open Modules, review the module's permissions, approve the requested access, then retry.".into()
                            } else {
                                format!("Operation failed: {error}")
                            };
                            self.push_log(format!("Module UI action error: {error}"));
                        }
                    }
                }
                Event::ModuleUiDiscovered(result) => {
                    self.module_ui_loading = false;
                    match result {
                        Ok((registry, report)) => {
                            self.module_ui_registry = registry;
                            self.module_ui_report = Some(report);
                        }
                        Err(error) => {
                            self.module_ui_registry = crate::module_system::ui_registry::UiContributionRegistry::default();
                            self.module_ui_report = None;
                            self.push_log(format!("Module UI discovery failed: {error}"));
                        }
                    }
                }
                Event::ModuleCatalogue(result) => {
                    self.module_catalogue_loading = false;
                    match result {
                        Ok(catalogue) => {
                            self.module_status = format!("Loaded {} module(s) from {}.", catalogue.modules.len(), catalogue.name);
                            self.module_catalogue = Some(catalogue);
                            self.module_updates = self.module_report.as_ref().into_iter()
                                .flat_map(|report| report.modules.iter())
                                .filter_map(|installed| {
                                    self.module_catalogue.as_ref()?.available_versions(&installed.manifest.id)
                                        .filter(|candidate| pages::module_version_is_newer(
                                            &candidate.version, &installed.manifest.version
                                        ))
                                        .max_by(|left, right| pages::compare_module_versions(
                                            &left.version, &right.version
                                        ))
                                        .map(|candidate| (
                                            installed.manifest.id.clone(),
                                            installed.manifest.name.clone(),
                                            installed.manifest.version.clone(),
                                            candidate.version.clone(),
                                            candidate.release_metadata.clone(),
                                        ))
                                }).collect();
                            self.module_update_popup = !self.module_updates.is_empty();
                        }
                        Err(error) => {
                            self.module_status = format!("Catalogue refresh failed: {error}");
                            self.push_log(format!("Module catalogue error: {error}"));
                        }
                    }
                }
                Event::LauncherUpdateReady(result) => {
                    self.launcher_update_installing = false;
                    match result {
                        Ok(message) => {
                            self.launcher_update_message = message;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Err(e) => {
                            self.launcher_update_message = format!("Update failed: {e}");
                            self.launcher_update_popup = true;
                        }
                    }
                }
                Event::GameExited(r) => {
                    self.playing = false;
                    self.progress = None;
                    match r {
                        Ok(()) => self.status = "Game closed.".into(),
                        Err(e) => self.fail(&e),
                    }
                    self.refresh();
                }
            }
        }
    }

    // ---- background actions ---------------------------------------------------------------



    pub(super) fn check_nexus_status(&mut self) {
        let handle = self.handle.clone();
        handle.spawn(async move {
            let result = crate::nexus::whoami().await.map_err(|error| format!("{error:#}"));
            events::emit(Event::NexusStatus(result));
        });
    }

    pub(super) fn connect_nexus(&mut self) {
        if self.nexus_connecting {
            return;
        }
        if !crate::nexus::sso_is_configured() {
            self.nexus_status = "Nexus has not issued Ferrum its registered SSO application slug yet.".into();
            return;
        }
        self.nexus_connecting = true;
        self.nexus_status = "Waiting for Nexus browser authorisation...".into();
        let handle = self.handle.clone();
        handle.spawn(async move {
            let result = crate::nexus::login_sso()
                .await
                .map(|identity| identity.username)
                .map_err(|error| format!("{error:#}"));
            events::emit(Event::NexusSsoFinished(result));
        });
    }

    pub(super) fn fetch_nexus_lmp_files(&mut self) {
        if self.nexus_files_loading {
            return;
        }
        if self.nexus_username.is_none() {
            self.nexus_status = "Connect a Nexus Mods account before requesting mod metadata.".into();
            return;
        }
        self.nexus_files_loading = true;
        self.status = "Requesting LMP file metadata from Nexus Mods...".into();
        let handle = self.handle.clone();
        handle.spawn(async move {
            let result = crate::nexus::mod_files("masseffectlegendaryedition", 2009)
                .await
                .map_err(|error| format!("{error:#}"))
                .and_then(|value| {
                    value.get("files")
                        .and_then(serde_json::Value::as_array)
                        .cloned()
                        .ok_or_else(|| "Nexus returned an unexpected LMP file-list response.".to_string())
                });
            events::emit(Event::NexusModFiles(result));
        });
    }

    pub(super) fn disconnect_nexus(&mut self) {
        if self.nexus_connecting {
            return;
        }
        self.nexus_connecting = true;
        self.nexus_status = "Removing saved Nexus credentials...".into();
        let handle = self.handle.clone();
        handle.spawn(async move {
            let result = tokio::task::spawn_blocking(crate::nexus::logout)
                .await
                .map_err(|error| format!("Nexus logout task failed: {error}"))
                .and_then(|result| result.map_err(|error| format!("{error:#}")));
            events::emit(Event::NexusLogoutFinished(result));
        });
    }

    fn check_launcher_update(&mut self) {
        if updater::is_flatpak_install() { return; }
        if self.launcher_update_checking || self.launcher_update_installing || self.playing || self.busy { return; }
        self.launcher_update_checking = true;
        self.launcher_update_message = "Checking GitHub Releases...".into();
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let result = h.block_on(updater::check()).map_err(|e| format!("{e:#}"));
            events::emit(Event::LauncherUpdateCheck(result));
        });
    }

    fn install_launcher_update(&mut self) {
        if updater::is_flatpak_install() { return; }
        let Some(info) = self.launcher_update.clone() else { return; };
        if self.launcher_update_installing || self.playing || self.busy { return; }
        self.launcher_update_installing = true;
        self.launcher_update_message = format!("Downloading and verifying {}...", info.version);
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let result = h.block_on(updater::stage_and_launch(info)).map_err(|e| format!("{e:#}"));
            events::emit(Event::LauncherUpdateReady(result));
        });
    }

    fn check_updates(&mut self) {
        if self.checking {
            return;
        }
        self.checking = true;
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let (list, failed) = h.block_on(modrinth::check_all());
            events::emit(Event::Updates(list, failed));
        });
    }

    fn start_update(&mut self, name: String) {
        if self.busy || self.playing {
            return;
        }
        self.busy = true;
        self.status = format!("Updating {name}...");
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let r = h
                .block_on(modrinth::update(&name))
                .map_err(|e| format!("{e:#}"));
            events::emit(Event::TaskDone(r));
        });
    }

    fn load_featured(&mut self, force_refresh: bool) {
        if self.featured_loading {
            return;
        }
        self.featured_loading = true;
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let list = h.block_on(modrinth::load_featured(force_refresh));
            events::emit(Event::Featured(list));
        });
    }



    fn begin_theseus_install(
        &mut self,
        project_id: String,
        name: String,
        icon_url: Option<String>,
        version_id: String,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = format!("Installing {name}...");
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let result = h.block_on(async {
                let location = serde_json::json!({
                    "type": "fromVersionId",
                    "project_id": project_id,
                    "version_id": version_id,
                    "title": name,
                    "icon_url": icon_url,
                });
                match crate::module_system::minecraft_client::install_theseus_modrinth(
                    &crate::util::root(),
                    location,
                ).await? {
                    Some(_) => Ok(format!("Installed '{name}' through Theseus. Press Play in the Library tab.")),
                    None => anyhow::bail!("The Minecraft module is unavailable or its required permissions have not been approved. Install/update the module and approve the requested permissions."),
                }
            }).map_err(|e| format!("{e:#}"));
            events::emit(Event::TaskDone(result));
        });
    }

    fn begin_theseus_install_from_source(&mut self, source: String, custom_name: Option<String>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = format!("Resolving modpack '{source}'...");
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let result = handle.block_on(async {
                let (project_id, title, icon_url, version_id) =
                    crate::modrinth::latest_modpack_install_target(&source).await?;
                let title = custom_name.filter(|name| !name.trim().is_empty())
                    .unwrap_or(title);
                let location = serde_json::json!({
                    "type": "fromVersionId",
                    "project_id": project_id,
                    "version_id": version_id,
                    "title": title,
                    "icon_url": icon_url,
                });
                crate::module_system::minecraft_client::install_theseus_modrinth(
                    &crate::util::root(), location
                ).await?.ok_or_else(|| anyhow::anyhow!(
                    "The Minecraft module is unavailable or its required permissions have not been approved."
                ))?;
                Ok::<String, anyhow::Error>(format!("Installed '{title}' through Theseus."))
            }).map_err(|error| format!("{error:#}"));
            events::emit(Event::TaskDone(result));
        });
    }

    fn begin_theseus_import(&mut self, path: String) {
        if self.busy {
            return;
        }
        if !path.to_ascii_lowercase().ends_with(".mrpack") {
            self.fail("Only .mrpack modpack archives can be imported here.");
            return;
        }
        self.busy = true;
        self.status = format!("Importing {} through Theseus...", std::path::Path::new(&path)
            .file_name().and_then(|name| name.to_str()).unwrap_or("modpack"));
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let result = handle.block_on(async {
                let location = serde_json::json!({
                    "type": "fromFile",
                    "path": path,
                });
                crate::module_system::minecraft_client::install_theseus_modrinth(
                    &crate::util::root(), location
                ).await?.ok_or_else(|| anyhow::anyhow!(
                    "The Minecraft module is unavailable or its required permissions have not been approved."
                ))?;
                Ok::<String, anyhow::Error>("Modpack imported through Theseus.".into())
            }).map_err(|error| format!("{error:#}"));
            events::emit(Event::TaskDone(result));
        });
    }

    fn start_search(&mut self) {
        let q = self.query.trim().to_string();
        if self.busy || q.is_empty() {
            return;
        }
        self.busy = true;
        self.status = "Searching...".into();
        let h = self.handle.clone();
        std::thread::spawn(move || match h.block_on(modrinth::search_hits(&q, 20)) {
            Ok(hits) => {
                let n = hits.len();
                events::emit(Event::Hits(hits));
                events::emit(Event::TaskDone(Ok(format!("{n} modpacks found"))));
            }
            Err(e) => events::emit(Event::TaskDone(Err(format!("{e:#}")))),
        });
    }

    fn load_instance_choices(&mut self) {
        if self.create_instance_choices_loading { return; }
        let mc = self.create_instance_mc.clone();
        let loader = self.create_instance_loader.clone();
        self.create_instance_choices_mc = mc.clone();
        self.create_instance_choices_loader = loader.clone();
        self.create_instance_choices_loading = true;
        self.create_instance_choices_loaded = false;
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let result = h.block_on(async {
                let versions = crate::mojang::available_versions().await?;
                let loader_versions = if loader == "vanilla" {
                    Vec::new()
                } else {
                    crate::loaders::available_versions(&loader, &mc).await.unwrap_or_default()
                };
                Ok::<_, anyhow::Error>((versions, loader_versions))
            });
            match result {
                Ok((versions, loader_versions)) => events::emit(Event::InstanceChoices {
                    versions, loader_versions, mc, loader, error: None,
                }),
                Err(e) => events::emit(Event::InstanceChoices {
                    versions: Vec::new(), loader_versions: Vec::new(), mc, loader,
                    error: Some(format!("{e:#}")),
                }),
            }
        });
    }

    fn start_custom_instance(&mut self) {
        if self.busy || self.playing { return; }
        let name = self.create_instance_name.trim().to_string();
        let mc = self.create_instance_mc.trim().to_string();
        let loader = self.create_instance_loader.clone();
        let loader_version = self.create_instance_loader_version.trim().to_string();
        if name.is_empty() || mc.is_empty() {
            self.status = "Enter an instance name and Minecraft version.".into();
            return;
        }
        if loader != "vanilla" && loader_version.is_empty() {
            self.status = "Enter a loader version, or choose Vanilla.".into();
            return;
        }
        if let Err(e) = Instance::dir_for(&name) {
            self.fail(&format!("{e:#}"));
            return;
        }
        if Instance::dir_for(&name).is_ok_and(|p| p.exists()) {
            self.status = format!("An instance named '{name}' already exists.");
            return;
        }
        self.busy = true;
        self.status = format!("Creating {name}...");
        self.create_instance_open = false;
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let result = h.block_on(async {
                crate::mojang::load_merged(&mc).await?;
                let version_id = if loader == "vanilla" { mc.clone() } else {
                    crate::loaders::install(&loader, &loader_version, &mc).await?
                };
                let inst = Instance {
                    name: name.clone(), pack_name: "Custom instance".into(), pack_version: "1.0".into(),
                    mc_version: mc, loader: loader.clone(),
                    loader_version: (loader != "vanilla").then_some(loader_version),
                    version_id, source_provider: None, project: None, source_version: None, icon_url: None,
                    launch: Default::default(), pack_files: vec![], game_directory: None,
                };
                let game = inst.game_dir();
                for dir in ["mods", "resourcepacks", "shaderpacks", "config", "saves"] {
                    std::fs::create_dir_all(game.join(dir))?;
                }
                inst.save()?;
                Ok::<String, anyhow::Error>(format!("Created '{}'.", inst.name))
            }).map_err(|e| format!("{e:#}"));
            events::emit(Event::TaskDone(result));
        });
    }

    fn start_play(&mut self, inst: Instance) {
        if self.busy || self.playing {
            return;
        }
        let opts = launch::Opts {
            offline: self.settings.offline,
            username: self.settings.offline_name.trim().to_string(),
            memory: None, // the pack's own setting, else the global default below
            default_memory: format!("{}G", self.settings.memory_gb),
            java: None,
            dry_run: false,
            sandbox: self.settings.sandbox,
        };
        self.playing = true;
        self.status = format!("Starting {}...", inst.name);
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let r = h
                .block_on(launch::run(&inst, opts))
                .map_err(|e| format!("{e:#}"));
            events::emit(Event::GameExited(r));
        });
    }

    fn start_theseus_login(&mut self) {
        if self.theseus_login_loading {
            return;
        }
        self.theseus_login_loading = true;
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let result = handle.block_on(
                crate::module_system::minecraft_client::begin_theseus_login(&crate::util::root())
            ).map_err(|error| format!("{error:#}"))
             .and_then(|flow| flow.ok_or_else(|| "Minecraft module is not installed or the required permissions are not approved.".into()));
            events::emit(Event::TheseusLoginStarted(result));
        });
    }

    fn finish_theseus_login(&mut self) {
        if self.theseus_login_loading {
            return;
        }
        let Some(flow) = self.theseus_login_flow.clone() else {
            return;
        };
        let code = authorization_code(&self.theseus_login_code);
        if code.is_empty() {
            self.fail("Paste the authorization code returned by Microsoft.");
            return;
        }
        self.theseus_login_loading = true;
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let result = handle.block_on(
                crate::module_system::minecraft_client::finish_theseus_login(
                    &crate::util::root(), &code, flow
                )
            ).map_err(|error| format!("{error:#}"))
             .and_then(|account| account.ok_or_else(|| "Minecraft module is not installed or the required permissions are not approved.".into()));
            events::emit(Event::TheseusLoginFinished(result));
        });
    }

    fn start_theseus_play(
        &mut self,
        instance: crate::module_system::minecraft_client::TheseusModpackInstance,
    ) {
        if self.busy || self.playing {
            return;
        }
        if self.settings.offline {
            self.fail("Offline mode is not supported for Theseus-managed modpacks yet.");
            return;
        }
        self.playing = true;
        self.status = format!("Starting {}...", instance.name);
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let result = handle.block_on(async {
                use anyhow::{Context, bail};
                let root = crate::util::root();
                let launched = crate::module_system::minecraft_client::launch_theseus_instance(
                    &root, &instance.id
                ).await?.context("Theseus launch operation is unavailable; install/update the Minecraft module and approve its permissions")?;
                let process_id = launched.get("uuid").and_then(serde_json::Value::as_str)
                    .context("Theseus did not return a process UUID")?.to_owned();

                loop {
                    let snapshot = crate::module_system::minecraft_client::list_theseus_processes(&root)
                        .await?.context("Theseus process monitoring is unavailable")?;
                    // Theseus process::get_all() serializes directly to an array.
                    let active = snapshot.as_array()
                        .is_some_and(|processes| processes.iter().any(|process| {
                            process.get("uuid").and_then(serde_json::Value::as_str) == Some(process_id.as_str())
                        }));
                    if !active {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
                Ok::<(), anyhow::Error>(())
            }).map_err(|error| format!("{error:#}"));
            events::emit(Event::GameExited(result));
        });
    }

    fn open_mods(&mut self, inst: &Instance) {
        self.mods = Some(ModsState {
            inst: inst.clone(),
            tab: ModsTab::Installed,
            entries: vec![],
            loading: true,
            filter: String::new(),
            query: String::new(),
            results: vec![],
            searched: false,
            searching: false,
            working: false,
            message: None,
            confirm_remove: None,
        });
        self.reload_mods();
    }

    /// Re-read the mods folder (and look the files up on Modrinth) without blocking the UI.
    fn reload_mods(&mut self) {
        let Some(m) = self.mods.as_mut() else { return };
        m.loading = true;
        let name = m.inst.name.clone();
        let game_dir = m.inst.game_dir();
        let pack_files = m.inst.pack_files.clone();
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let entries = mods::list_local(&game_dir, &pack_files);
            let hashes: Vec<String> = entries
                .iter()
                .map(|e| e.sha1.clone())
                .filter(|s| !s.is_empty())
                .collect();
            events::emit(Event::ModsListed {
                instance: name.clone(),
                mods: entries,
            });
            let projects = h.block_on(mods::enrich(&hashes));
            events::emit(Event::ModsEnriched {
                instance: name,
                projects,
            });
        });
    }

    /// Open the desktop's file chooser (via the XDG portal) and install the chosen .mrpack.
    fn pick_file(&mut self) {
        if self.busy || self.picking {
            return;
        }
        self.picking = true;
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let picked = h.block_on(async {
                rfd::AsyncFileDialog::new()
                    .set_title("Choose a Modrinth modpack")
                    .add_filter("Modrinth modpack (.mrpack)", &["mrpack"])
                    .pick_file()
                    .await
                    .map(|f| f.path().display().to_string())
            });
            let result = match picked {
                Some(p) => Ok(Some(p)),
                // Closing the dialog takes a moment; failing instantly means no file-chooser portal.
                None if started.elapsed() < std::time::Duration::from_millis(400) => Err(
                    "no desktop file chooser was found. Paste the file's path or drag it onto the window instead."
                        .to_string(),
                ),
                None => Ok(None),
            };
            events::emit(Event::FilePicked(result));
        });
    }

    fn test_java(&mut self, path: String) {
        self.java_test = Some("Testing...".into());
        std::thread::spawn(move || {
            let msg = match std::process::Command::new(&path).arg("-version").output() {
                Ok(o) => {
                    let text = String::from_utf8_lossy(if o.stderr.is_empty() {
                        &o.stdout
                    } else {
                        &o.stderr
                    });
                    let first = text.lines().next().unwrap_or("").trim().to_string();
                    if o.status.success() && !first.is_empty() {
                        format!("OK: {first}")
                    } else {
                        format!("That didn't look like a working Java: {first}")
                    }
                }
                Err(e) => format!("Couldn't run it: {e}"),
            };
            events::emit(Event::JavaTest(msg));
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        let screen = ui.max_rect();
        self.pump(ctx);

        // Refresh pack-level Modrinth links periodically while the Library is in use.
        // This does not query individual mod updates; those remain user-initiated.
        if self.tab == Tab::Modpacks
            && !self.theseus_loading
            && self.last_theseus_refresh.elapsed() >= Duration::from_secs(30 * 60)
        {
            self.refresh_theseus_instances();
        }

        // Drag & drop a .mrpack to install it.
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            let p = f.path();
            if p.extension().is_some_and(|e| e == "mrpack") {
                self.source = p.display().to_string();
                self.begin_theseus_import(p.display().to_string());
            } else {
                self.status = "That isn't a .mrpack file.".into();
            }
        }

        // Keep the navigation rail and page content within the available Gamescope
        // logical resolution. SteamOS scaling can make a 1280x800 display report a
        // much smaller egui viewport, so use a genuinely compact rail below 900 pt.
        let available_width = ui.available_width();
        let compact_layout = available_width < 900.0;
        // The Steam Deck's scaled logical viewport needs a wider navigation rail:
        // "Account & Settings" and the account card must remain readable without
        // shrinking the page content or clipping the navigation labels.
        let nav_width = if compact_layout {
            (available_width * 0.28).clamp(184.0, 210.0)
        } else {
            (available_width * 0.22).clamp(196.0, 236.0)
        };
        egui::Panel::left("nav")
            .exact_size(nav_width)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(SIDEBAR)
                    .inner_margin(Margin::symmetric(12, 0)),
            )
            .show(ui, |ui| self.sidebar(ui));

        // Status bar (always visible) with a toggle for the log above it.
        egui::Panel::bottom("status")
            .exact_size(38.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(SIDEBAR)
                    .inner_margin(Margin::symmetric(16, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if self.show_log {
                            "Hide log"
                        } else {
                            "Show log"
                        };
                        if ui.small_button(label).clicked() {
                            self.show_log = !self.show_log;
                        }
                        if let Some((label, done, total)) = &self.progress {
                            let paused = crate::util::download_is_paused();
                            if ui.small_button(if paused { "Resume" } else { "Pause" }).clicked() {
                                crate::util::set_download_paused(!paused);
                            }
                            if ui.small_button("Cancel").clicked() {
                                crate::util::cancel_downloads();
                            }
                            let frac = if *total == 0 {
                                0.0
                            } else {
                                *done as f32 / *total as f32
                            };
                            let progress_width = (ui.available_width() * 0.42).clamp(96.0, 260.0);
                            progress_bar(ui, frac, format!("{label}  {done}/{total}"), progress_width);
                        }
                        // The status text gets whatever space is left and is cut off rather than
                        // running underneath the controls.
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            if self.busy || self.playing {
                                ui.add(egui::Spinner::new().size(16.0));
                            }
                            let is_err = self.status.starts_with("Error")
                                || self.status.starts_with("Couldn't");
                            let status = RichText::new(&self.status).color(if is_err {
                                DANGER
                            } else {
                                DIM
                            });
                            ui.add(egui::Label::new(status).truncate());
                        });
                    });
                });
            });

        if self.show_log {
            egui::Panel::bottom("log")
                .resizable(true)
                .min_size(80.0)
                .default_size(170.0)
                .frame(
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0x0f, 0x11, 0x13))
                        .inner_margin(Margin::same(10)),
                )
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            gutter(ui);
                            for l in &self.log {
                                ui.label(RichText::new(l).monospace().small().color(DIM));
                            }
                        });
                });
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(BG)
                    .inner_margin(if compact_layout {
                        Margin::symmetric(12, 12)
                    } else {
                        Margin::symmetric(28, 22)
                    }),
            )
            .show(ui, |ui| match self.tab {
                Tab::Library => self.installed_games_tab(ui),
                Tab::Modpacks => self.library_tab(ui),
                Tab::Modules | Tab::InstalledModules => {
                    egui::ScrollArea::vertical()
                        .id_salt("installed-modules-page-scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.modules_tab(ui, false));
                },
                Tab::ModuleStore => {
                    egui::ScrollArea::vertical()
                        .id_salt("module-store-page-scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.modules_tab(ui, true));
                },
                Tab::Settings | Tab::Account => self.account_tab(ui),
                Tab::Featured => self.featured_tab(ui),
                Tab::Browse => self.browse_tab(ui),
                Tab::Studio => self.packwiz_tab(ui),
                Tab::ActiveModule => {
                    egui::ScrollArea::vertical()
                        .id_salt("active-module-page-scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.active_module_tab(ui));
                },
            });

        self.edit_window(ctx);
        self.mods_window(ctx);
        self.theseus_mods_window(ctx);
        self.theseus_manage_window(ctx);
        self.content_window(ctx);
        self.instance_dialog_window(ctx);

        if let Some((uri, code)) = self.device.clone() {
            let mut open = true;
            let mut reopen = false;
            egui::Window::new("Microsoft sign-in")
                .frame(dialog_frame())
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.set_min_width(300.0);
                    ui.label("Scan this QR code with your phone, or open the sign-in page.");
                    if let Some(qr) = &self.device_qr {
                        ui.vertical_centered(|ui| {
                            ui.image((qr.id(), qr.size_vec2()));
                        });
                    }
                    ui.add_space(6.0);
                    ui.label("Microsoft device code");
                    ui.heading(RichText::new(&code).monospace().strong());
                    if ui.button("Open Microsoft sign-in page").clicked() {
                        reopen = true;
                    }
                    ui.label(dim("Leave Ferrum open. Sign-in will complete automatically after approval."));
                });
            if reopen { open_url(&uri); }
            if !open {
                self.device = None;
                self.device_qr = None;
            }
        }

        // Prompt for module updates after the startup catalogue check completes.
        if self.module_update_popup {
            let mut open = true;
            let mut later = false;
            let mut review: Option<(String, String, String)> = None;
            egui::Window::new("Module updates available")
            .frame(dialog_frame())
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    let min_width = responsive_dialog_min_width(ui.ctx(), 360.0);
                    ui.set_min_width(min_width);
                    ui.label("Newer versions of installed modules are available.");
                    for (id, name, installed, available, metadata_url) in &self.module_updates {
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(name).strong());
                                ui.label(dim(&format!("{id} · {installed} → {available}")));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Review update").clicked() {
                                    review = Some((id.clone(), available.clone(), metadata_url.clone()));
                                }
                            });
                        });
                    }
                    ui.separator();
                    if ui.button("Later").clicked() { later = true; }
                });
            if let Some((id, version, metadata_url)) = review {
                self.module_update_popup = false;
                self.tab = Tab::ModuleStore;
                self.preview_module_release(id, version, metadata_url);
            } else if later || !open {
                self.module_update_popup = false;
            }
        }

        // A release notification is shown automatically after the startup check completes.
        if self.launcher_update_popup {
            if let Some(info) = self.launcher_update.clone() {
                let mut open = true;
                let mut install = false;
                let mut dismiss = false;
                egui::Window::new("Launcher update available")
            .frame(dialog_frame())
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .open(&mut open)
                    .show(ctx, |ui| {
                        let min_width = responsive_dialog_min_width(ui.ctx(), 320.0);
                        ui.set_min_width(min_width);
                        ui.heading(format!("Version {} is available", info.version));
                        ui.label(format!("You're running version {}.", env!("CARGO_PKG_VERSION")));
                        ui.label("A newer launcher build is ready to install.");
                        if !info.notes.trim().is_empty() {
                            ui.collapsing("Release notes", |ui| { ui.label(&info.notes); });
                        }
                        if self.launcher_update_installing {
                            ui.add(egui::Spinner::new());
                            ui.label("Downloading and verifying update...");
                        }
                        ui.horizontal_wrapped(|ui| {
                            let can_install = !self.launcher_update_installing && !self.busy && !self.playing;
                            if ui.add_enabled(can_install, primary("Install update")).clicked() {
                                install = true;
                            }
                            if ui.button("Later").clicked() { dismiss = true; }
                        });
                    });
                if install { self.install_launcher_update(); }
                if dismiss || !open { self.launcher_update_popup = false; }
            } else {
                self.launcher_update_popup = false;
            }
        }

        // Feedback while a file is dragged over the window.
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, self.drop_layer));
            p.rect_filled(screen, 0.0, Color32::from_black_alpha(200));
            p.text(
                screen.center(),
                Align2::CENTER_CENTER,
                "Drop a .mrpack file to install it",
                FontId::proportional(28.0),
                TEXT,
            );
        }
    }
}

/// Accept either the bare Microsoft code or the whole redirect address.
fn authorization_code(input: &str) -> String {
    let input = input.trim();
    reqwest::Url::parse(input).ok()
        .and_then(|url| url.query_pairs().find(|(key, _)| key == "code").map(|(_, value)| value.into_owned()))
        .unwrap_or_else(|| input.to_owned())
}

#[cfg(test)]
mod login_tests {
    #[test]
    fn takes_the_code_from_a_pasted_address() {
        assert_eq!(super::authorization_code(" https://login.live.com/oauth20_desktop.srf?code=abc.1&lc=1033 "), "abc.1");
        assert_eq!(super::authorization_code("abc.1"), "abc.1");
    }
}
