use std::collections::HashMap;

use gpui::{
    div, prelude::*, px, rgb, rgba, App, AnimationExt as _, ClipboardItem, Context, IntoElement, Render,
    FocusHandle, KeyDownEvent, SpringAnimation, SpringConfig, Window, WindowOptions, img,
};

// Aurora 2.0 palette: keep visual tokens centralized for consistent iteration.
const COLOR_CANVAS: u32 = 0x0d1117;
const COLOR_SIDEBAR: u32 = 0x11151b;
const COLOR_SURFACE: u32 = 0x1a2029;
const COLOR_SURFACE_HERO: u32 = 0x1b2029;
const COLOR_SURFACE_SELECTED: u32 = 0x20232d;
const COLOR_NAV_IDLE: u32 = 0x15191f;
const COLOR_SURFACE_SUBTLE: u32 = 0x151b22;
const COLOR_BORDER: u32 = 0x303946;
const COLOR_BORDER_SUBTLE: u32 = 0x29313b;
const COLOR_TEXT_PRIMARY: u32 = 0xf2f4f7;
const COLOR_TEXT_BRIGHT: u32 = 0xf5f6f8;
const COLOR_TEXT_DEFAULT: u32 = 0xe9edf2;
const COLOR_TEXT_SECONDARY: u32 = 0xa2acb8;
const COLOR_TEXT_NAV: u32 = 0xa4abb6;
const COLOR_TEXT_MUTED: u32 = 0x929daa;
const COLOR_TEXT_LABEL: u32 = 0x77818e;
const COLOR_TEXT_LABEL_DIM: u32 = 0x697482;
const COLOR_TEXT_QUIET: u32 = 0x65707d;
const COLOR_ACCENT_PRIMARY: u32 = 0xc83f4c;
const COLOR_ACCENT_BORDER: u32 = 0xc94c59;
const COLOR_ACCENT: u32 = 0xd94350;
const COLOR_ACCENT_HOVER: u32 = 0xe45b67;
const COLOR_ACCENT_TEXT: u32 = 0xff858c;
const COLOR_ACCENT_SELECTED: u32 = 0xff777f;
const COLOR_ACCENT_LABEL: u32 = 0xe16a73;
const COLOR_SUCCESS: u32 = 0x66bd8a;
const COLOR_SIDEBAR_BORDER: u32 = 0x272e38;
const COLOR_AVATAR: u32 = 0x343b47;
const COLOR_BUTTON_SECONDARY: u32 = 0x252c36;
const COLOR_BUTTON_BORDER: u32 = 0x3a4552;

/// Official game artwork used by Aurora's Library and Module Store cards.
/// GPUI's native image loader handles HTTP(S), decoding, loading and failure fallback.
fn module_artwork_url(module_id: &str) -> Option<&'static str> {
    match module_id {
        "io.github.waddon1.minecraft" => Some(
            "https://www.minecraft.net/content/dam/minecraftnet/games/minecraft/key-art/PDP-Box-Art_Vanilla_Standard_1920x1080.jpg",
        ),
        "io.github.waddon1.mass-effect" => Some(
            "https://cdn.akamai.steamstatic.com/steam/apps/1328670/header.jpg",
        ),
        _ => None,
    }
}

fn module_artwork_element(module_id: &str, height: f32) -> impl IntoElement {
    let artwork = module_artwork_url(module_id).map(str::to_owned);
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .w_full()
                .h(px(height))
                .rounded_md()
                .overflow_hidden()
                .bg(rgb(COLOR_SURFACE_SUBTLE))
                .when_some(artwork, |container, url| {
                    container.child(
                        img(url)
                            .w_full()
                            .h_full()
                            .with_loading(|| {
                                div().size_full().bg(rgb(COLOR_SURFACE_SUBTLE)).into_any_element()
                            })
                            .with_fallback(|| {
                                div()
                                    .size_full()
                                    .bg(rgb(COLOR_SURFACE_SUBTLE))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(rgb(COLOR_TEXT_MUTED))
                                    .child("Artwork unavailable")
                                    .into_any_element()
                            }),
                    )
                }),
        )
        .child(
            div()
                .w_full()
                .text_xs()
                .text_color(rgb(COLOR_TEXT_QUIET))
                .child(match module_id {
                    "io.github.waddon1.minecraft" => "Artwork © Mojang Studios / Microsoft",
                    "io.github.waddon1.mass-effect" => "Artwork © Electronic Arts / BioWare",
                    _ => "Official game artwork",
                }),
        )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Destination {
    Library,
    Discover,
    ModuleManagement,
    Downloads,
    Minecraft,
    MassEffect,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LibraryFilter {
    All,
    Minecraft,
    MassEffect,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct InputSelection {
    anchor: usize,
    cursor: usize,
}

impl InputSelection {
    fn collapsed(offset: usize) -> Self {
        Self { anchor: offset, cursor: offset }
    }

    fn range(self) -> std::ops::Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    fn is_empty(self) -> bool {
        self.anchor == self.cursor
    }
}

fn previous_char_boundary(value: &str, offset: usize) -> usize {
    value.get(..offset)
        .and_then(|prefix| prefix.char_indices().next_back())
        .map(|(index, _)| index)
        .unwrap_or(0)
}

fn next_char_boundary(value: &str, offset: usize) -> usize {
    value.get(offset..)
        .and_then(|suffix| suffix.char_indices().nth(1))
        .map(|(index, _)| offset + index)
        .unwrap_or(value.len())
}

fn replace_input_range(
    value: &str,
    range: std::ops::Range<usize>,
    replacement: &str,
) -> (String, InputSelection) {
    let mut updated = String::with_capacity(
        value.len().saturating_sub(range.end - range.start) + replacement.len(),
    );
    updated.push_str(&value[..range.start]);
    updated.push_str(replacement);
    updated.push_str(&value[range.end..]);
    let cursor = range.start + replacement.len();
    (updated, InputSelection::collapsed(cursor))
}

impl LibraryFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All games",
            Self::Minecraft => "Minecraft",
            Self::MassEffect => "Mass Effect",
            Self::Other => "Other modules",
        }
    }

    fn matches(self, module_id: &str) -> bool {
        let id = module_id.to_ascii_lowercase();
        match self {
            Self::All => true,
            Self::Minecraft => id.contains("minecraft"),
            Self::MassEffect => id.contains("mass-effect") || id.contains("masseffect"),
            Self::Other => !id.contains("minecraft")
                && !id.contains("mass-effect")
                && !id.contains("masseffect"),
        }
    }
}

impl Destination {
    fn title(self) -> &'static str {
        match self {
            Self::Library => "Your games",
            Self::Discover => "Module Store",
            Self::ModuleManagement => "Manage modules",
            Self::Downloads => "Downloads",
            Self::Minecraft => "Minecraft",
            Self::MassEffect => "Mass Effect",
            Self::Settings => "Settings",
        }
    }

    fn eyebrow(self) -> &'static str {
        match self {
            Self::Library => "LIBRARY",
            Self::Discover => "MODULE STORE",
            Self::ModuleManagement => "INSTALLED MODULES",
            Self::Downloads => "ACTIVITY",
            Self::Minecraft => "GAME MODULE",
            Self::MassEffect => "GAME MODULE",
            Self::Settings => "PREFERENCES",
        }
    }
}

struct AuroraShell {
    active: Destination,
    notice: &'static str,
    sidebar_collapsed: bool,
    focused_nav: usize,
    library_filter: LibraryFilter,
    library_filter_open: bool,
    pending_module_removal: Option<(String, String, String)>,
    module_management_notice: Option<String>,
    show_permission_review: bool,
    permission_review_is_update: bool,
    dialog_focus: FocusHandle,
    decline_focus: FocusHandle,
    accept_focus: FocusHandle,
    dialog_focus_on_accept: bool,
    install_trigger_focus: FocusHandle,
    update_trigger_focus: FocusHandle,
    dialog_return_focus: Option<FocusHandle>,
    installed_modules: Vec<ferrum_launcher::InstalledModuleSummary>,
    module_count_label: String,
    module_inventory_error: Option<String>,
    catalogue_modules: Vec<ferrum_launcher::module_system::catalogue::CatalogueModule>,
    catalogue_loading: bool,
    catalogue_error: Option<String>,
    pending_install_review: Option<ferrum_launcher::ModuleInstallReview>,
    review_loading: bool,
    install_running: bool,
    active_task: Option<String>,
    active_task_phase: Option<String>,
    active_task_progress_is_bytes: bool,
    install_progress_done: u64,
    install_progress_total: u64,
    install_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    download_history: Vec<ferrum_launcher::DownloadTaskRecord>,
    download_history_error: Option<String>,
    settings: ferrum_launcher::settings::Settings,
    settings_notice: Option<String>,
    microsoft_account: Option<ferrum_launcher::MicrosoftAccountStatus>,
    account_loading: bool,
    account_signing_in: bool,
    account_device_code: Option<(String, String)>,
    account_notice: Option<String>,
    confirm_account_sign_out: bool,
    minecraft_contribution: Option<ferrum_launcher::module_system::protocol::UiContribution>,
    minecraft_ui_loading: bool,
    minecraft_ui_error: Option<String>,
    minecraft_screen: String,
    module_results: HashMap<String, serde_json::Value>,
    module_inputs: HashMap<String, String>,
    module_input_selection: HashMap<String, InputSelection>,
    module_selected_versions: HashMap<String, String>,
    module_action_running: Option<String>,
    module_input_focus: FocusHandle,
    module_focused_input: Option<String>,
    module_status: Option<String>,
    mass_effect_screens: Vec<String>,
    mass_effect_contribution: Option<ferrum_launcher::module_system::protocol::UiContribution>,
    mass_effect_screen: String,
    mass_effect_loading: bool,
    mass_effect_status: Option<String>,
}

impl AuroraShell {
    fn new(cx: &mut Context<Self>) -> Self {
        let (installed_modules, module_count_label, module_inventory_error) = match ferrum_launcher::installed_modules() {
            Ok(modules) => (modules, String::new(), None),
            Err(error) => (Vec::new(), "Module inventory unavailable".to_owned(), Some(format!("{error:#}"))),
        };
        let module_count_label = if module_inventory_error.is_none() {
            format!("{} modules installed", installed_modules.iter().filter(|module| module.active).count())
        } else {
            module_count_label
        };
        let (download_history, download_history_error) = match ferrum_launcher::download_task_history() {
            Ok(records) => (records, None),
            Err(error) => (Vec::new(), Some(format!("{error:#}"))),
        };
        let (microsoft_account, account_notice) = match ferrum_launcher::microsoft_account_status() {
            Ok(account) => (account, None),
            Err(error) => (None, Some(format!("Could not read the saved Microsoft account: {error:#}"))),
        };
        Self {
            active: Destination::Library,
            notice: "Your installed game modules are ready.",
            sidebar_collapsed: false,
            focused_nav: 0,
            library_filter: LibraryFilter::All,
            library_filter_open: false,
            pending_module_removal: None,
            module_management_notice: None,
            show_permission_review: false,
            permission_review_is_update: false,
            dialog_focus: cx.focus_handle(),
            decline_focus: cx.focus_handle(),
            accept_focus: cx.focus_handle(),
            dialog_focus_on_accept: false,
            install_trigger_focus: cx.focus_handle(),
            update_trigger_focus: cx.focus_handle(),
            dialog_return_focus: None,
            installed_modules,
            module_count_label,
            module_inventory_error,
            catalogue_modules: Vec::new(),
            catalogue_loading: false,
            catalogue_error: None,
            pending_install_review: None,
            review_loading: false,
            install_running: false,
            active_task: None,
            active_task_phase: None,
            active_task_progress_is_bytes: true,
            install_progress_done: 0,
            install_progress_total: 0,
            install_cancel: None,
            download_history,
            download_history_error,
            settings: ferrum_launcher::load_settings(),
            settings_notice: None,
            microsoft_account,
            account_loading: false,
            account_signing_in: false,
            account_device_code: None,
            account_notice,
            confirm_account_sign_out: false,
            minecraft_contribution: None,
            minecraft_ui_loading: false,
            minecraft_ui_error: None,
            minecraft_screen: "featured".to_owned(),
            module_results: HashMap::new(),
            module_inputs: HashMap::new(),
            module_input_selection: HashMap::new(),
            module_selected_versions: HashMap::new(),
            module_action_running: None,
            module_input_focus: cx.focus_handle(),
            module_focused_input: None,
            module_status: None,
            mass_effect_screens: Vec::new(),
            mass_effect_contribution: None,
            mass_effect_screen: "installations".to_owned(),
            mass_effect_loading: false,
            mass_effect_status: None,
        }
    }
}

impl AuroraShell {
    fn refresh_microsoft_account(&mut self, cx: &mut Context<Self>) {
        if self.account_loading { return; }
        self.account_loading = true;
        self.account_notice = Some("Checking the saved Microsoft account and refreshing its Minecraft session…".to_owned());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = ferrum_launcher::microsoft_refresh_session().await;
            let _ = this.update(cx, |this, cx| {
                this.account_loading = false;
                match result {
                    Ok(account) => {
                        this.microsoft_account = Some(account);
                        this.account_notice = Some("Microsoft account session is valid and refreshed.".to_owned());
                    }
                    Err(error) => {
                        this.microsoft_account = ferrum_launcher::microsoft_account_status().ok().flatten();
                        this.account_notice = Some(format!("Could not refresh the Microsoft session: {error:#}"));
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn start_microsoft_sign_in(&mut self, cx: &mut Context<Self>) {
        if self.account_signing_in { return; }
        self.account_signing_in = true;
        self.account_device_code = None;
        self.account_notice = Some("Contacting Microsoft to start secure device sign-in…".to_owned());
        cx.notify();
        cx.spawn(async move |this, cx| {
            // The authentication callback must be Send, while GPUI's AsyncApp is
            // deliberately !Send. Bridge the device code back to this GPUI task
            // through a Tokio channel instead of capturing the UI context.
            let (code_tx, mut code_rx) = tokio::sync::mpsc::unbounded_channel::<(String, String)>();
            let sign_in = ferrum_launcher::microsoft_sign_in_with_device_code(move |uri, code| {
                let _ = code_tx.send((uri, code));
            });
            tokio::pin!(sign_in);

            let result = loop {
                tokio::select! {
                    result = &mut sign_in => break result,
                    code = code_rx.recv() => {
                        if let Some((uri, code)) = code {
                            let _ = this.update(cx, |this, cx| {
                                this.account_device_code = Some((uri, code));
                                this.account_notice = Some("Enter the code on Microsoft's device sign-in page. Keep Ferrum open while sign-in completes.".to_owned());
                                cx.notify();
                            });
                        }
                    }
                }
            };

            let _ = this.update(cx, |this, cx| {
                this.account_signing_in = false;
                match result {
                    Ok(account) => {
                        this.microsoft_account = Some(account.clone());
                        this.account_device_code = None;
                        this.account_notice = Some(format!("Signed in successfully as {}.", account.username));
                    }
                    Err(error) => {
                        this.account_notice = Some(format!("Microsoft sign-in failed: {error:#}"));
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn sign_out_microsoft_account(&mut self, cx: &mut Context<Self>) {
        match ferrum_launcher::microsoft_sign_out() {
            Ok(_) => {
                self.microsoft_account = None;
                self.account_device_code = None;
                self.confirm_account_sign_out = false;
                self.account_notice = Some("Microsoft account signed out. Its locally stored Minecraft tokens were removed.".to_owned());
            }
            Err(error) => {
                self.account_notice = Some(format!("Could not sign out: {error:#}"));
            }
        }
        cx.notify();
    }

    fn refresh_mass_effect_module(&mut self, cx: &mut Context<Self>) {
        if self.mass_effect_loading {
            return;
        }
        self.mass_effect_loading = true;
        self.mass_effect_status = Some("Connecting to the installed Mass Effect module…".to_owned());
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = ferrum_launcher::module_ui_contribution("io.github.waddon1.mass-effect").await;
            let _ = this.update(cx, |this, cx| {
                this.mass_effect_loading = false;
                match result {
                    Ok(Some(contribution)) => {
                        this.mass_effect_screens = contribution.screens.iter()
                            .map(|screen| screen.title.clone()).collect();
                        if !contribution.screens.iter().any(|screen| screen.id == this.mass_effect_screen) {
                            this.mass_effect_screen = contribution.screens.first()
                                .map(|screen| screen.id.clone())
                                .unwrap_or_else(|| "installations".to_owned());
                        }
                        this.mass_effect_contribution = Some(contribution);
                        this.mass_effect_status = Some("Mass Effect module UI connected. Workflows are loaded from the module.".to_owned());
                    }
                    Ok(None) => {
                        this.mass_effect_contribution = None;
                        this.mass_effect_screens.clear();
                        this.mass_effect_status = Some("Enable the installed Mass Effect module and approve its declared UI permissions.".to_owned());
                    }
                    Err(error) => {
                        this.mass_effect_contribution = None;
                        this.mass_effect_screens.clear();
                        this.mass_effect_status = Some(format!("Mass Effect module unavailable: {error:#}"));
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn refresh_minecraft_module_ui(&mut self, cx: &mut Context<Self>) {
        if self.minecraft_ui_loading { return; }
        self.minecraft_ui_loading = true;
        self.minecraft_ui_error = None;
        self.module_status = Some("Loading native Minecraft workflows…".to_owned());
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = ferrum_launcher::minecraft_ui_contribution().await;
            let _ = this.update(cx, |this, cx| {
                this.minecraft_ui_loading = false;
                match result {
                    Ok(Some(contribution)) => {
                        if !contribution.screens.iter().any(|screen| screen.id == this.minecraft_screen) {
                            this.minecraft_screen = contribution.screens.first()
                                .map(|screen| screen.id.clone())
                                .unwrap_or_else(|| "featured".to_owned());
                        }
                        this.minecraft_contribution = Some(contribution);
                        this.module_results.clear();
                        this.module_status = None;
                    }
                    Ok(None) => {
                        this.minecraft_contribution = None;
                        this.minecraft_ui_error = Some("Install and enable the native Minecraft module, then approve its declared permissions.".to_owned());
                    }
                    Err(error) => {
                        this.minecraft_contribution = None;
                        this.minecraft_ui_error = Some(format!("Could not load native Minecraft workflows: {error:#}"));
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn invoke_module_action(
        &mut self,
        action_id: String,
        mut action: ferrum_launcher::module_system::protocol::UiAction,
        item: Option<serde_json::Value>,
        selected_version: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.module_action_running.is_some() { return; }
        let contribution = if self.active == Destination::MassEffect {
            self.mass_effect_contribution.clone()
        } else {
            self.minecraft_contribution.clone()
        };
        let Some(contribution) = contribution else {
            self.module_status = Some(if self.active == Destination::MassEffect {
                "The Mass Effect module interface is unavailable.".to_owned()
            } else {
                "The native Minecraft module interface is unavailable.".to_owned()
            });
            cx.notify();
            return;
        };
        let selected_version = selected_version.filter(|version| !version.trim().is_empty());
        substitute_module_action_tokens(
            &mut action.params,
            &self.module_inputs,
            item.as_ref(),
            selected_version.as_deref(),
        );
        let task_outcome = module_task_outcome(&action.method).map(str::to_owned);
        let task_record = task_outcome.map(|outcome| {
            let default_target = if self.active == Destination::MassEffect {
                "Mass Effect component"
            } else {
                "Minecraft content"
            };
            let target = item.as_ref()
                .and_then(|value| ["title", "name", "slug", "display_name"].iter()
                    .find_map(|field| value.get(*field).and_then(serde_json::Value::as_str)))
                .or_else(|| ["project_slug", "project_id", "instance_name", "component_id"].iter()
                    .find_map(|field| action.params.get(*field).and_then(serde_json::Value::as_str)))
                .unwrap_or(default_target);
            let verb = if outcome == "updated" { "Update" } else { "Install" };
            (format!("{verb} {target}"), outcome)
        });
        self.module_action_running = Some(action_id.clone());
        self.module_status = Some(task_record.as_ref()
            .map(|(title, _)| format!("{title}…"))
            .unwrap_or_else(|| format!("Running {}…", action.method)));
        if let Some((title, outcome)) = &task_record {
            self.active_task = Some(title.clone());
            self.active_task_phase = Some(if outcome == "updated" {
                "Applying user-approved update…".to_owned()
            } else {
                "Preparing native installation…".to_owned()
            });
            self.active_task_progress_is_bytes = outcome != "updated";
            self.install_progress_done = 0;
            self.install_progress_total = 0;
        }
        let inputs = self.module_inputs.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let (progress_tx, mut progress_rx) = tokio::sync::watch::channel(serde_json::Value::Null);
            let dispatch_contribution = contribution.clone();
            let dispatch_action = action.clone();
            let dispatch = async move {
                let on_progress = move |progress| {
                    progress_tx.send_replace(progress);
                };
                ferrum_launcher::dispatch_module_ui_action_with_progress(
                    &dispatch_contribution,
                    &dispatch_action,
                    on_progress,
                ).await
            };
            tokio::pin!(dispatch);
            let result = loop {
                tokio::select! {
                    result = &mut dispatch => break result,
                    changed = progress_rx.changed() => {
                        if changed.is_ok() {
                            let progress = progress_rx.borrow_and_update().clone();
                            let _ = this.update(cx, |this, cx| {
                                this.module_status = Some(summarize_minecraft_progress(&progress));
                                if task_record.is_some() {
                                    this.active_task_phase = progress.get("stage")
                                        .and_then(serde_json::Value::as_str)
                                        .map(str::to_owned);
                                    if let (Some(done), Some(total)) = (
                                        progress.get("bytes_received").and_then(serde_json::Value::as_u64),
                                        progress.get("bytes_total").and_then(serde_json::Value::as_u64),
                                    ) {
                                        this.active_task_progress_is_bytes = true;
                                        this.install_progress_done = done;
                                        this.install_progress_total = total;
                                    } else {
                                        this.active_task_progress_is_bytes = false;
                                        this.install_progress_done = progress.get("completed_files")
                                            .and_then(serde_json::Value::as_u64).unwrap_or(0);
                                        this.install_progress_total = progress.get("total_files")
                                            .and_then(serde_json::Value::as_u64).unwrap_or(0);
                                    }
                                }
                                cx.notify();
                            });
                        }
                    }
                }
            };
            let mut refreshed_values = Vec::new();
            if let Ok(value) = &result {
                if let Some(refreshes) = value.get("ui_refresh").and_then(serde_json::Value::as_array) {
                    for key in refreshes.iter().filter_map(serde_json::Value::as_str) {
                        if let Some(mut refresh_action) = find_module_refresh_action(&contribution.screens, key) {
                            substitute_module_action_tokens(&mut refresh_action.params, &inputs, None, None);
                            if let Ok(refreshed) = ferrum_launcher::dispatch_module_ui_action(&contribution, &refresh_action).await {
                                refreshed_values.push((key.to_owned(), refreshed));
                            }
                        }
                    }
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.module_action_running = None;
                match result {
                    Ok(value) => {
                        this.module_results.insert(action_id.clone(), value.clone());
                        for (key, value) in refreshed_values {
                            this.module_results.insert(key, value);
                        }
                        let detail = summarize_minecraft_result(&value);
                        if let Some((title, outcome)) = task_record.as_ref() {
                            this.record_task_result(title, outcome, &detail);
                            this.active_task = None;
                            this.active_task_phase = None;
                            this.install_progress_done = 0;
                            this.install_progress_total = 0;
                        }
                        this.module_status = Some(detail);
                    }
                    Err(error) => {
                        let detail = format!("{error:#}");
                        if let Some((title, _)) = task_record.as_ref() {
                            this.record_task_result(title, "failed", &detail);
                            this.active_task = None;
                            this.active_task_phase = None;
                            this.install_progress_done = 0;
                            this.install_progress_total = 0;
                        }
                        this.module_status = Some(format!("Minecraft operation failed: {detail}"));
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn choose_minecraft_archive(&mut self, input_id: String, cx: &mut Context<Self>) {
        if self.module_action_running.is_some() { return; }
        self.module_status = Some("Opening the archive chooser…".to_owned());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = ferrum_launcher::pick_minecraft_archive().await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Some(path)) => {
                        this.module_inputs.insert(input_id.clone(), path);
                        this.module_status = None;
                    }
                    Ok(None) => this.module_status = Some("Archive selection cancelled.".to_owned()),
                    Err(error) => this.module_status = Some(format!("Could not open archive chooser: {error:#}")),
                }
                cx.notify();
            });
        }).detach();
    }

    fn choose_minecraft_path(&mut self, input_id: String, choose_folder: bool, cx: &mut Context<Self>) {
        if self.module_action_running.is_some() { return; }
        self.module_status = Some(if choose_folder {
            "Opening the folder chooser…".to_owned()
        } else {
            "Opening the file chooser…".to_owned()
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = if choose_folder {
                ferrum_launcher::pick_minecraft_folder().await
            } else {
                ferrum_launcher::pick_minecraft_file().await
            };
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Some(path)) => {
                        this.module_inputs.insert(input_id.clone(), path);
                        this.module_status = None;
                    }
                    Ok(None) => this.module_status = Some("Selection cancelled.".to_owned()),
                    Err(error) => this.module_status = Some(format!("Could not open chooser: {error:#}")),
                }
                cx.notify();
            });
        }).detach();
    }

    fn refresh_catalogue(&mut self, cx: &mut Context<Self>) {
        if self.catalogue_loading {
            return;
        }
        self.catalogue_loading = true;
        self.catalogue_error = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = ferrum_launcher::official_module_catalogue().await;
            let _ = this.update(cx, |this, cx| {
                this.catalogue_loading = false;
                match result {
                    Ok(catalogue) => {
                        this.catalogue_modules = catalogue.modules;
                        this.catalogue_error = None;
                    }
                    Err(error) => {
                        this.catalogue_modules.clear();
                        this.catalogue_error = Some(format!("{error:#}"));
                    }
                }
                cx.notify();
            });
        }).detach();
    }


    fn begin_module_install(&mut self, release_metadata_url: String, cx: &mut Context<Self>) {
        if self.review_loading || self.install_running {
            return;
        }
        self.review_loading = true;
        self.catalogue_error = None;
        self.notice = "Preparing the release and its permission review.";
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = ferrum_launcher::prepare_module_install_review(&release_metadata_url).await;
            let _ = this.update(cx, |this, cx| {
                this.review_loading = false;
                match result {
                    Ok(review) => {
                        this.permission_review_is_update = review.previous_version.is_some();
                        this.pending_install_review = Some(review);
                        // Preserve the exact Discover control that opened this review.
                        this.dialog_focus_on_accept = false;
                        this.show_permission_review = true;
                        this.notice = "Review the module's requested permissions before continuing.";
                    }
                    Err(error) => {
                        this.catalogue_error = Some(format!("Could not prepare installation review: {error:#}"));
                        this.notice = "Module installation review failed.";
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn record_task_result(&mut self, title: &str, outcome: &str, detail: &str) {
        match ferrum_launcher::record_download_task(title, outcome, detail) {
            Ok(records) => {
                self.download_history = records;
                self.download_history_error = None;
            }
            Err(error) => {
                self.download_history_error = Some(format!("{error:#}"));
            }
        }
    }

    fn cancel_module_install(&mut self, cx: &mut Context<Self>) {
        if let Some(cancelled) = &self.install_cancel {
            cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
            self.notice = "Cancelling the module download…";
            cx.notify();
        }
    }

    fn accept_module_install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = self.pending_install_review.clone() else {
            return;
        };
        if self.install_running {
            return;
        }
        self.install_running = true;
        self.active_task = Some(format!("{} · v{}", review.manifest.name, review.manifest.version));
        self.active_task_phase = None;
        self.active_task_progress_is_bytes = true;
        self.install_progress_done = 0;
        self.install_progress_total = 0;
        let cancel_token = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.install_cancel = Some(cancel_token.clone());
        self.show_permission_review = false;
        self.notice = "Installing the reviewed module release.";
        if let Some(return_focus) = self.dialog_return_focus.take() {
            window.focus(&return_focus, cx);
        }
        cx.notify();

        let (progress_tx, mut progress_rx) = tokio::sync::watch::channel((0_u64, 0_u64));
        cx.spawn(async move |this, cx| {
            let install = async move {
                let report_progress = move |done, total| {
                    progress_tx.send_replace((done, total));
                };
                ferrum_launcher::install_reviewed_module_with_progress_and_cancel(
                    &review,
                    true,
                    &report_progress,
                    &cancel_token,
                ).await
            };
            tokio::pin!(install);
            loop {
                tokio::select! {
                    result = &mut install => {
                        let _ = this.update(cx, |this, cx| {
                            this.install_running = false;
                            this.install_cancel = None;
                            let task_title = this.active_task.take().unwrap_or_else(|| "Module installation".to_owned());
                            match result {
                                Ok(_) => {
                                    this.install_progress_done = this.install_progress_total;
                                    this.record_task_result(&task_title, "installed", "Installed successfully");
                                    this.pending_install_review = None;
                                    this.refresh_module_inventory();
                                    this.notice = "Module installed and its reviewed permissions were saved.";
                                }
                                Err(error) => {
                                    let message = format!("{error:#}");
                                    this.pending_install_review = None;
                                    if message.to_ascii_lowercase().contains("cancelled") {
                                        this.record_task_result(&task_title, "cancelled", "Cancelled by user");
                                        this.notice = "Module download cancelled. No new module version was installed.";
                                    } else {
                                        this.record_task_result(&task_title, "failed", &message);
                                        this.catalogue_error = Some(format!("Installation failed: {message}"));
                                        this.notice = "Module installation failed.";
                                    }
                                }
                            }
                            cx.notify();
                        });
                        break;
                    }
                    changed = progress_rx.changed() => {
                        if changed.is_ok() {
                            let (done, total) = *progress_rx.borrow_and_update();
                            let _ = this.update(cx, |this, cx| {
                                this.install_progress_done = done;
                                this.install_progress_total = total;
                                cx.notify();
                            });
                        }
                    }
                }
            }
        }).detach();
    }

    fn decline_module_install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_permission_review = false;
        self.pending_install_review = None;
        self.notice = "Installation declined. No module was installed and no permissions were granted.";
        if let Some(return_focus) = self.dialog_return_focus.take() {
            window.focus(&return_focus, cx);
        }
        cx.notify();
    }

    fn refresh_module_inventory(&mut self) {
        match ferrum_launcher::installed_modules() {
            Ok(modules) => {
                self.module_count_label = format!("{} modules installed", modules.iter().filter(|module| module.active).count());
                self.installed_modules = modules;
                self.module_inventory_error = None;
            }
            Err(error) => {
                self.module_count_label = "Module inventory unavailable".to_owned();
                self.installed_modules.clear();
                self.module_inventory_error = Some(format!("{error:#}"));
            }
        }
    }

    fn set_module_enabled(&mut self, module_id: String, enabled: bool, cx: &mut Context<Self>) {
        match ferrum_launcher::set_installed_module_enabled(&module_id, enabled) {
            Ok(()) => {
                self.module_management_notice = Some(format!(
                    "{} has been {}.",
                    module_id,
                    if enabled { "enabled" } else { "disabled" },
                ));
                self.refresh_module_inventory();
            }
            Err(error) => {
                self.module_management_notice = Some(format!(
                    "Could not {} {module_id}: {error:#}",
                    if enabled { "enable" } else { "disable" },
                ));
            }
        }
        cx.notify();
    }

    fn set_module_active_version(&mut self, module_id: String, version: String, cx: &mut Context<Self>) {
        match ferrum_launcher::set_installed_module_active_version(&module_id, &version) {
            Ok(()) => {
                self.module_management_notice = Some(format!(
                    "{module_id} {version} is now the active module version."
                ));
                self.refresh_module_inventory();
            }
            Err(error) => {
                self.module_management_notice = Some(format!(
                    "Could not select {module_id} {version}: {error:#}"
                ));
            }
        }
        cx.notify();
    }

    fn request_module_removal(
        &mut self,
        module_id: String,
        module_name: String,
        version: String,
        cx: &mut Context<Self>,
    ) {
        self.pending_module_removal = Some((module_id, module_name, version));
        cx.notify();
    }

    fn cancel_module_removal(&mut self, cx: &mut Context<Self>) {
        self.pending_module_removal = None;
        cx.notify();
    }

    fn confirm_module_removal(&mut self, cx: &mut Context<Self>) {
        let Some((module_id, module_name, version)) = self.pending_module_removal.take() else {
            return;
        };
        match ferrum_launcher::remove_installed_module_version(&module_id, &version) {
            Ok(()) => {
                self.module_management_notice = Some(format!(
                    "Removed {module_name} {version}. User data outside the module version directory was left untouched."
                ));
                self.refresh_module_inventory();
            }
            Err(error) => {
                self.module_management_notice = Some(format!(
                    "Could not remove {module_name} {version}: {error:#}"
                ));
            }
        }
        cx.notify();
    }

    fn navigate_to(&mut self, destination: Destination) {
        self.active = destination;
        self.notice = match destination {
            Destination::Library => "Showing your installed game modules.",
            Destination::Discover => "Browse official Ferrum modules and releases.",
            Destination::ModuleManagement => "Manage installed module versions and activation.",
            Destination::Downloads => "Your installation and update activity.",
            Destination::Minecraft => "Minecraft module selected.",
            Destination::MassEffect => "Mass Effect module selected.",
            Destination::Settings => "Ferrum preferences.",
        };
    }

    fn visible_destinations(&self) -> Vec<Destination> {
        let mut destinations = vec![
            Destination::Library,
            Destination::Discover,
            Destination::ModuleManagement,
            Destination::Downloads,
        ];
        if self.installed_modules.iter().any(|module| module.active && module.enabled
            && module.id == "io.github.waddon1.minecraft")
        {
            destinations.push(Destination::Minecraft);
        }
        if self.installed_modules.iter().any(|module| module.active && module.enabled
            && module.id == "io.github.waddon1.mass-effect")
        {
            destinations.push(Destination::MassEffect);
        }
        destinations.push(Destination::Settings);
        destinations
    }

    fn nav_item(
        &self,
        label: &'static str,
        icon: &'static str,
        destination: Destination,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.active == destination;
        let destinations = self.visible_destinations();
        let destination_index = destinations.iter().position(|item| *item == destination).unwrap_or(0);
        let destination_count = destinations.len();
        let key_destinations = destinations.clone();

        div()
            .id(label)
            .track_focus(&cx.focus_handle())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.focused_nav = destination_index;
                this.navigate_to(destination);
                match destination {
                    Destination::Discover => this.refresh_catalogue(cx),
                    Destination::ModuleManagement => this.refresh_module_inventory(),
                    Destination::Minecraft => this.refresh_minecraft_module_ui(cx),
                    Destination::MassEffect => this.refresh_mass_effect_module(cx),
                    Destination::Settings => this.refresh_microsoft_account(cx),
                    _ => cx.notify(),
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let next = match event.keystroke.key.as_str() {
                    "up" => Some((destination_index + destination_count - 1) % destination_count),
                    "down" => Some((destination_index + 1) % destination_count),
                    "home" => Some(0),
                    "end" => Some(destination_count - 1),
                    "enter" | "space" => Some(destination_index),
                    _ => None,
                };
                if let Some(index) = next {
                    let Some(target) = key_destinations.get(index).copied() else {
                        return;
                    };
                    this.focused_nav = index;
                    this.navigate_to(target);
                    match target {
                        Destination::Discover => this.refresh_catalogue(cx),
                        Destination::ModuleManagement => this.refresh_module_inventory(),
                        Destination::Minecraft => this.refresh_minecraft_module_ui(cx),
                        Destination::MassEffect => this.refresh_mass_effect_module(cx),
                        Destination::Settings => this.refresh_microsoft_account(cx),
                        _ => cx.notify(),
                    }
                }
            }))
            .child(
                div()
                    .w(if self.sidebar_collapsed { px(42.) } else { px(202.) })
                    .flex()
                    .items_center()
                    .gap_3()
                    .px(if self.sidebar_collapsed { px(2.) } else { px(12.) })
                    .py_2()
                    .rounded_md()
                    .bg(if selected { rgb(0x29212a) } else { rgb(COLOR_NAV_IDLE) })
                    .hover(|style| style.bg(rgb(0x252b35)))
                    .text_color(if selected { rgb(COLOR_ACCENT_SELECTED) } else { rgb(COLOR_TEXT_NAV) })
                    .child(
                        div()
                            .w(px(24.))
                            .flex()
                            .justify_center()
                            .text_color(if selected { rgb(COLOR_ACCENT_SELECTED) } else { rgb(COLOR_TEXT_MUTED) })
                            .text_lg()
                            .child(icon),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .w(px(if self.sidebar_collapsed { 0.0 } else { 112.0 }))
                                    .opacity(if self.sidebar_collapsed { 0.0 } else { 1.0 })
                                    .overflow_hidden()
                                    .with_spring(
                                        format!("nav-label-width-{label}"),
                                        SpringAnimation::new(SpringConfig::new(300.0, 34.0, 1.0))
                                            .to(px(if self.sidebar_collapsed { 0.0 } else { 112.0 }))
                                            .with_epsilon(0.25),
                                        |element, width| element.w(width),
                                    )
                                    .child(label),
                            )
                            .child(
                                div()
                                    .w(px(0.0))
                                    .opacity(if self.sidebar_collapsed { 1.0 } else { 0.0 })
                                    .child(icon),
                            ),
                    ),
            )
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(if self.sidebar_collapsed { px(76.) } else { px(238.) })
            .h_full()
            .flex()
            .flex_col()
            .gap_6()
            .p_4()
            .bg(rgb(COLOR_SIDEBAR))
            .border_r_1()
            .border_color(rgb(COLOR_SIDEBAR_BORDER))
            .with_spring(
                "aurora-sidebar-width",
                SpringAnimation::new(SpringConfig::new(260.0, 30.0, 1.0))
                    .to(px(if self.sidebar_collapsed { 76.0 } else { 238.0 }))
                    .with_epsilon(0.25),
                |sidebar, width| sidebar.w(width),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_2()
                    .py_3()
                    .child(
                        div()
                            .w(px(34.))
                            .h(px(34.))
                            .rounded_lg()
                            .bg(rgb(COLOR_ACCENT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(0xffffff))
                            .child("F"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0()
                            .child(
                                div()
                                    .w(px(if self.sidebar_collapsed { 0.0 } else { 92.0 }))
                                    .opacity(if self.sidebar_collapsed { 0.0 } else { 1.0 })
                                    .overflow_hidden()
                                    .with_spring(
                                        "aurora-wordmark-width",
                                        SpringAnimation::new(SpringConfig::new(300.0, 34.0, 1.0))
                                            .to(px(if self.sidebar_collapsed { 0.0 } else { 92.0 }))
                                            .with_epsilon(0.25),
                                        |element, width| element.w(width),
                                    )
                                    .child(div().text_color(rgb(0xf2f3f5)).text_lg().child("FERRUM")),
                            )
                            .child(
                                div()
                                    .w(px(if self.sidebar_collapsed { 0.0 } else { 92.0 }))
                                    .opacity(if self.sidebar_collapsed { 0.0 } else { 1.0 })
                                    .overflow_hidden()
                                    .with_spring(
                                        "aurora-tagline-width",
                                        SpringAnimation::new(SpringConfig::new(300.0, 34.0, 1.0))
                                            .to(px(if self.sidebar_collapsed { 0.0 } else { 92.0 }))
                                            .with_epsilon(0.25),
                                        |element, width| element.w(width),
                                    )
                                    .child(
                                        div()
                                            .text_color(rgb(COLOR_TEXT_LABEL))
                                            .text_xs()
                                            .child("GAME PLATFORM"),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(self.nav_item("Library", "▦", Destination::Library, cx))
                    .child(self.nav_item("Module Store", "⌕", Destination::Discover, cx))
                    .child(self.nav_item("Manage Modules", "☷", Destination::ModuleManagement, cx))
                    .child(self.nav_item("Downloads", "↓", Destination::Downloads, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .when(
                        self.installed_modules.iter().any(|module| module.active && module.enabled
                            && (module.id == "io.github.waddon1.minecraft"
                                || module.id == "io.github.waddon1.mass-effect")),
                        |group| group.child(
                            div()
                                .px_3()
                                .text_xs()
                                .text_color(rgb(COLOR_TEXT_LABEL_DIM))
                                .child(if self.sidebar_collapsed { "" } else { "YOUR MODULES" }),
                        ),
                    )
                    .when(
                        self.installed_modules.iter().any(|module| module.active && module.enabled && module.id == "io.github.waddon1.minecraft"),
                        |group| group.child(self.nav_item("Minecraft", "◇", Destination::Minecraft, cx)),
                    )
                    .when(
                        self.installed_modules.iter().any(|module| module.active && module.enabled && module.id == "io.github.waddon1.mass-effect"),
                        |group| group.child(self.nav_item("Mass Effect", "✦", Destination::MassEffect, cx)),
                    ),
            )
            .child(div().flex_1())
            .child(self.nav_item("Settings", "⚙", Destination::Settings, cx))
            .child(
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(rgb(COLOR_TEXT_QUIET))
                    .child(if self.sidebar_collapsed { "AURORA 2.0" } else { "AURORA 2.0" }),
            )
    }

    fn hero_action(
        &self,
        label: &'static str,
        destination: Destination,
        primary: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active = destination;
                this.notice = match destination {
                    Destination::Library => "Showing your installed game modules.",
                    Destination::Discover => "Browse official Ferrum modules and releases.",
                    Destination::ModuleManagement => "Manage installed module versions and activation.",
                    Destination::Downloads => "Your installation and update activity.",
                    Destination::Minecraft => "Minecraft module selected.",
                    Destination::MassEffect => "Mass Effect module selected.",
                    Destination::Settings => "Ferrum preferences.",
                };
                cx.notify();
            }))
            .px_4()
            .py_2()
            .rounded_md()
            .bg(if primary { rgb(COLOR_ACCENT_PRIMARY) } else { rgb(COLOR_BUTTON_SECONDARY) })
            .border_1()
            .border_color(if primary { rgb(COLOR_ACCENT_HOVER) } else { rgb(COLOR_BUTTON_BORDER) })
            .hover(|style| style.bg(rgb(if primary { 0xe45b67 } else { 0x343d49 })))
            .text_color(rgb(COLOR_TEXT_BRIGHT))
            .text_sm()
            .child(label)
    }

    // Shared modal shell: all Aurora dialogs use the same backdrop, focus
    // tracking, Escape handling and close-state behavior. Dialog-specific
    // content stays in its own builder.
    fn dialog_overlay(
        &self,
        dialog_id: &'static str,
        content: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(dialog_id)
            .track_focus(&self.dialog_focus)
            .absolute()
            .inset_0()
            .bg(rgba(0x05080dc8))
            .p_4()
            .flex()
            .items_center()
            .justify_center()
            // Consume backdrop clicks so they cannot activate controls behind the modal.
            .on_click(cx.listener(|_, _, _, _| {}))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => this.close_dialog(window, cx),
                    "tab" => {
                        this.dialog_focus_on_accept = !this.dialog_focus_on_accept;
                        if this.dialog_focus_on_accept {
                            window.focus(&this.accept_focus, cx);
                        } else {
                            window.focus(&this.decline_focus, cx);
                        }
                    }
                    _ => {}
                }
            }))
            .child(content)
    }

    fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.show_permission_review {
            return;
        }
        self.show_permission_review = false;
        self.notice = if self.permission_review_is_update {
            "Update review closed. No changes were made."
        } else {
            "Permission review closed. No permissions were granted."
        };
        if let Some(return_focus) = self.dialog_return_focus.take() {
            window.focus(&return_focus, cx);
        }
        cx.notify();
    }

    fn permission_review(&self, cx: &mut Context<Self>) -> impl IntoElement + 'static {
        let module_name = self.pending_install_review.as_ref()
            .map(|review| review.manifest.name.clone())
            .unwrap_or_else(|| "Module".to_owned());
        let module_version = self.pending_install_review.as_ref()
            .map(|review| review.manifest.version.clone())
            .unwrap_or_default();
        let previous_version = self.pending_install_review.as_ref()
            .and_then(|review| review.previous_version.clone());
        let permissions = self.pending_install_review.as_ref()
            .map(|review| review.permissions.clone())
            .unwrap_or_default();
        let no_permissions = permissions.is_empty();

        div()
            .w_full()
            .max_w(px(680.))
            .rounded_lg()
            .bg(rgb(0x191f28))
            .shadow_lg()
            .border_1()
            .border_color(rgb(COLOR_ACCENT_BORDER))
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_xs().text_color(rgb(COLOR_ACCENT_TEXT)).child("PERMISSION REVIEW"))
                            .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_xl().child(format!("{module_name} · {module_version}")))
                            .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_sm().child(
                                previous_version.map(|version| format!("Updating from version {version}. Review every capability requested by the new release."))
                                    .unwrap_or_else(|| "New installation. Review every capability requested by this release.".to_owned())
                            )),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(0x30252c))
                            .text_color(rgb(COLOR_ACCENT_TEXT))
                            .text_xs()
                            .child(if self.permission_review_is_update { "UPDATE" } else { "INSTALL" }),
                    ),
            )
            .child(
                div()
                    .id("permission-review-list")
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .when(no_permissions, |list| {
                        list.child(div().rounded_md().bg(rgb(COLOR_SURFACE)).p_4()
                            .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                            .child("This release does not request any host permissions."))
                    })
                    .children(permissions.into_iter().map(|item| {
                        let (icon, title) = match item.permission {
                            ferrum_launcher::module_system::manifest::ModulePermission::ReadGameDirectory => ("⌕", "Read game directory"),
                            ferrum_launcher::module_system::manifest::ModulePermission::WriteGameDirectory => ("▣", "Write game directory"),
                            ferrum_launcher::module_system::manifest::ModulePermission::ReadModuleData => ("◉", "Read module data"),
                            ferrum_launcher::module_system::manifest::ModulePermission::WriteModuleData => ("▤", "Write module data"),
                            ferrum_launcher::module_system::manifest::ModulePermission::NetworkAccess => ("⌁", "Network access"),
                            ferrum_launcher::module_system::manifest::ModulePermission::UseStoredCredentials => ("▣", "Use stored credentials"),
                            ferrum_launcher::module_system::manifest::ModulePermission::LaunchGameProcess => ("▶", "Launch game process"),
                        };
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .p_3()
                            .rounded_md()
                            .bg(rgb(COLOR_SURFACE))
                            .border_1()
                            .border_color(if item.newly_requested { rgb(COLOR_ACCENT_BORDER) } else { rgb(COLOR_BORDER_SUBTLE) })
                            .child(div().w(px(34.)).h(px(34.)).rounded_md().bg(rgb(0x29232b)).flex().items_center().justify_center().text_color(rgb(COLOR_ACCENT_TEXT)).text_lg().child(icon))
                            .child(div().flex_1().flex().flex_col().gap_1()
                                .child(div().text_color(rgb(COLOR_TEXT_DEFAULT)).text_sm().child(title))
                                .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_xs().child(item.reason)))
                            .child(div().px_2().py_1().rounded_sm()
                                .bg(rgb(if item.newly_requested { 0x3b252c } else { 0x202832 }))
                                .text_color(rgb(if item.newly_requested { COLOR_ACCENT_TEXT } else { COLOR_TEXT_LABEL }))
                                .text_xs()
                                .child(if item.newly_requested { "NEW" } else { "DECLARED" }))
                    })),
            )
            .child(
                div().flex().items_center().justify_between().gap_3()
                    .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child("Declining cancels installation. No package is installed and no permissions are granted."))
                    .child(div().flex().gap_2()
                        .child(
                            div().id("decline-module-permissions").track_focus(&self.decline_focus)
                                .on_click(cx.listener(|this, _, window, cx| this.decline_module_install(window, cx)))
                                .px_3().py_2().rounded_md()
                                .bg(rgb(COLOR_BUTTON_SECONDARY)).border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                .hover(|style| style.bg(rgb(0x343d49)))
                                .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Decline"),
                        )
                        .child(
                            div().id("accept-module-permissions").track_focus(&self.accept_focus)
                                .on_click(cx.listener(|this, _, window, cx| this.accept_module_install(window, cx)))
                                .px_3().py_2().rounded_md()
                                .bg(rgb(COLOR_ACCENT_PRIMARY)).border_1().border_color(rgb(COLOR_ACCENT_HOVER))
                                .hover(|style| style.bg(rgb(COLOR_ACCENT_HOVER)))
                                .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                                .child(if self.install_running { "Installing…" } else if self.permission_review_is_update { "Accept and update" } else { "Accept and install" }),
                        ),
                    ),
            )
    }

    fn permission_row(
        &self,
        icon: &'static str,
        title: &'static str,
        description: &'static str,
        scope: &'static str,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_3()
            .p_3()
            .rounded_md()
            .bg(rgb(COLOR_SURFACE))
            .border_1()
            .border_color(rgb(COLOR_BORDER_SUBTLE))
            .child(
                div()
                    .w(px(34.))
                    .h(px(34.))
                    .rounded_md()
                    .bg(rgb(0x29232b))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(COLOR_ACCENT_TEXT))
                    .text_lg()
                    .child(icon),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_color(rgb(COLOR_TEXT_DEFAULT)).text_sm().child(title))
                    .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_xs().child(description)),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(rgb(0x202832))
                    .text_color(rgb(COLOR_TEXT_LABEL))
                    .text_xs()
                    .child(scope),
            )
    }

    fn module_management_page(&self, cx: &mut Context<Self>) -> gpui::Div {
        let removal = self.pending_module_removal.clone();
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .rounded_lg()
                    .bg(rgb(COLOR_SURFACE_HERO))
                    .border_1()
                    .border_color(rgb(COLOR_BORDER))
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_xs().text_color(rgb(COLOR_ACCENT_TEXT)).child("MODULE MANAGEMENT"))
                    .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_2xl().child("Manage installed modules"))
                    .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Enable, disable, update or remove installed module versions. This is separate from browsing the Module Store."))
                    .child(div().flex().gap_2()
                        .child(
                            div().id("refresh-managed-module-inventory")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_module_inventory();
                                    this.module_management_notice = Some("Installed module inventory refreshed.".to_owned());
                                    cx.notify();
                                }))
                                .px_3().py_2().rounded_md()
                                .bg(rgb(COLOR_BUTTON_SECONDARY)).border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                .hover(|style| style.bg(rgb(0x343d49)))
                                .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                                .child("Refresh inventory")
                        )
                        .child(
                            div().id("open-module-store-from-management")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.navigate_to(Destination::Discover);
                                    this.refresh_catalogue(cx);
                                }))
                                .px_3().py_2().rounded_md()
                                .bg(rgb(COLOR_ACCENT_PRIMARY)).border_1().border_color(rgb(COLOR_ACCENT_HOVER))
                                .hover(|style| style.bg(rgb(COLOR_ACCENT_HOVER)))
                                .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                                .child("Open Module Store")
                        )
                    )
            )
            .when(self.module_management_notice.is_some(), |content| {
                content.child(
                    div().rounded_md().bg(rgb(COLOR_SURFACE_SUBTLE)).border_1()
                        .border_color(rgb(COLOR_BORDER_SUBTLE)).p_3()
                        .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                        .child(self.module_management_notice.clone().unwrap_or_default())
                )
            })
            .when(removal.is_some(), |content| {
                let (module_id, module_name, version) = removal.clone().unwrap();
                content.child(
                    div().rounded_lg().bg(rgb(0x30252c)).border_1()
                        .border_color(rgb(0x8a4652)).p_4().flex().flex_col().gap_2()
                        .child(div().text_color(rgb(0xffb1b7)).text_lg().child("Remove this module version?"))
                        .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                            .child(format!("{module_name} · {version} ({module_id})")))
                        .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                            .child("The selected module executable version and its version-scoped permissions will be removed. User data outside that version directory is not deleted. The module may stop working if no usable version remains."))
                        .child(div().flex().gap_2()
                            .child(
                                div().id("cancel-module-removal")
                                    .on_click(cx.listener(|this, _, _, cx| this.cancel_module_removal(cx)))
                                    .px_3().py_2().rounded_md()
                                    .bg(rgb(COLOR_BUTTON_SECONDARY)).border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                    .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                                    .child("Keep module")
                            )
                            .child(
                                div().id("confirm-module-removal")
                                    .on_click(cx.listener(|this, _, _, cx| this.confirm_module_removal(cx)))
                                    .px_3().py_2().rounded_md()
                                    .bg(rgb(0x7a303c)).border_1().border_color(rgb(0xa34d5a))
                                    .hover(|style| style.bg(rgb(0x8f3946)))
                                    .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                                    .child("Remove version")
                            )
                        )
                )
            })
            .when(self.installed_modules.is_empty() && self.module_inventory_error.is_none(), |content| {
                content.child(
                    div().rounded_lg().bg(rgb(COLOR_SURFACE_SUBTLE))
                        .border_1().border_color(rgb(COLOR_BORDER_SUBTLE)).p_6()
                        .flex().flex_col().gap_2()
                        .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child("No modules installed"))
                        .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                            .child("Install a game module from the Module Store to manage it here."))
                )
            })
            .when(self.module_inventory_error.is_some(), |content| {
                content.child(
                    div().rounded_md().bg(rgb(0x30252c)).border_1()
                        .border_color(rgb(0x70414a)).p_3()
                        .text_color(rgb(0xffa0a6)).text_sm()
                        .child(self.module_inventory_error.clone().unwrap_or_default())
                )
            })
            .children(self.installed_modules.iter().map(|module| {
                let module_id = module.id.clone();
                let module_name = module.name.clone();
                let version = module.version.clone();
                let remove_module_id = module.id.clone();
                let remove_module_name = module.name.clone();
                let remove_version = module.version.clone();
                let enabled = module.enabled;
                let active = module.active;
                let active_module_id = module.id.clone();
                let active_version = module.version.clone();
                let workspace = match module_id.as_str() {
                    "io.github.waddon1.minecraft" => Some(Destination::Minecraft),
                    "io.github.waddon1.mass-effect" => Some(Destination::MassEffect),
                    _ => None,
                };
                div()
                    .rounded_lg()
                    .bg(rgb(COLOR_SURFACE))
                    .border_1().border_color(rgb(COLOR_BORDER))
                    .p_4().flex().gap_4()
                    .child(module_artwork_element(&module.id, 108.))
                    .child(
                        div().flex_1().flex().flex_col().gap_2()
                            .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child(module_name.clone()))
                            .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_sm().child(module.description.clone()))
                            .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child(format!("{} · v{}", module.id, version)))
                            .child(div().flex().items_center().gap_2()
                                .child(div().px_2().py_1().rounded_sm()
                                    .bg(rgb(if enabled { 0x1d342c } else { 0x34272a }))
                                    .text_color(rgb(if enabled { 0x81cda3 } else { 0xe5a0a5 }))
                                    .text_xs().child(if enabled { "ENABLED" } else { "DISABLED" }))
                                .child(div().px_2().py_1().rounded_sm()
                                    .bg(rgb(if active { COLOR_SURFACE_SELECTED } else { COLOR_SURFACE_SUBTLE }))
                                    .text_color(rgb(if active { COLOR_ACCENT_TEXT } else { COLOR_TEXT_QUIET }))
                                    .text_xs().child(if active { "ACTIVE" } else { "INACTIVE" }))
                                .child(
                                    div().id(format!("toggle-module-{}-{}", module.id, module.version))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_module_enabled(module_id.clone(), !enabled, cx);
                                        }))
                                        .px_3().py_2().rounded_md()
                                        .bg(rgb(COLOR_BUTTON_SECONDARY)).border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                        .hover(|style| style.bg(rgb(0x343d49)))
                                        .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                                        .child(if enabled { "Disable" } else { "Enable" })
                                )
                                .when(!active, |row| {
                                    row.child(
                                        div().id(format!("activate-module-{}-{}", module.id, module.version))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.set_module_active_version(
                                                    active_module_id.clone(),
                                                    active_version.clone(),
                                                    cx,
                                                );
                                            }))
                                            .px_3().py_2().rounded_md()
                                            .bg(rgb(COLOR_ACCENT_PRIMARY)).border_1().border_color(rgb(COLOR_ACCENT_HOVER))
                                            .hover(|style| style.bg(rgb(COLOR_ACCENT_HOVER)))
                                            .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                                            .child("Use this version")
                                    )
                                })
                                .when_some(workspace, |row, destination| {
                                    row.child(
                                        div().id(format!("open-workspace-{}", module.id))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.navigate_to(destination);
                                                match destination {
                                                    Destination::Minecraft => this.refresh_minecraft_module_ui(cx),
                                                    Destination::MassEffect => this.refresh_mass_effect_module(cx),
                                                    _ => cx.notify(),
                                                }
                                            }))
                                            .px_3().py_2().rounded_md()
                                            .bg(rgb(COLOR_ACCENT_PRIMARY)).border_1().border_color(rgb(COLOR_ACCENT_HOVER))
                                            .hover(|style| style.bg(rgb(COLOR_ACCENT_HOVER)))
                                            .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                                            .child("Open workspace")
                                    )
                                })
                                .child(
                                    div().id(format!("remove-module-{}-{}", module.id, module.version))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.request_module_removal(
                                                remove_module_id.clone(),
                                                remove_module_name.clone(),
                                                remove_version.clone(),
                                                cx,
                                            );
                                        }))
                                        .px_3().py_2().rounded_md()
                                        .bg(rgb(0x34272a)).border_1().border_color(rgb(0x70414a))
                                        .hover(|style| style.bg(rgb(0x422c31)))
                                        .text_color(rgb(0xffa0a6)).text_sm()
                                        .child("Remove version")
                                )
                            )
                    )
            }))
    }

    fn page_content(&self, cx: &mut Context<Self>) -> impl IntoElement {
        match self.active {
            Destination::Library => div()
                .flex()
                .flex_col()
                .gap_6()
                .child(
                    div()
                        .w_full()
                        .rounded_lg()
                        .bg(rgb(COLOR_SURFACE_HERO))
                        .border_1()
                        .border_color(rgb(0x34303a))
                        .p_6()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_3()
                                .child(div().text_xs().text_color(rgb(COLOR_ACCENT_TEXT)).child("YOUR LIBRARY"))
                                .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_2xl().child("Your games. Your mods. Your control."))
                                .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Manage your installed game modules from one place."))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(self.hero_action("Explore modules", Destination::Discover, true, cx))
                                        .child(self.hero_action("Manage modules", Destination::ModuleManagement, false, cx))
                                        .child(self.hero_action("View activity", Destination::Downloads, false, cx)),
                                ),
                        )
                        .child(
                            div()
                                .w(px(132.))
                                .h(px(112.))
                                .rounded_lg()
                                .bg(rgb(0x29232b))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(div().text_color(rgb(0xf06a74)).text_2xl().child("FERRUM")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(div().text_color(rgb(0xf0f2f5)).text_xl().child("Installed games"))
                                .child(div().text_color(rgb(0x8792a0)).text_sm()
                                    .child("Your installed game integrations and tools.")),
                        )
                        .child(
                            div().flex().flex_col().items_end().gap_1()
                                .child(
                                    div().id("library-filter-toggle")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.library_filter_open = !this.library_filter_open;
                                            cx.notify();
                                        }))
                                        .px_3().py_2().rounded_md()
                                        .bg(rgb(COLOR_BUTTON_SECONDARY))
                                        .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                        .hover(|style| style.bg(rgb(0x343d49)))
                                        .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                                        .child(format!("Filter · {}  ▾", self.library_filter.label()))
                                )
                                .when(self.library_filter_open, |menu| {
                                    menu.child(
                                        div().min_w(px(176.)).rounded_md()
                                            .bg(rgb(COLOR_SURFACE)).border_1()
                                            .border_color(rgb(COLOR_BORDER))
                                            .p_1().flex().flex_col().gap_1()
                                            .child(
                                                div().id("library-filter-all")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.library_filter = LibraryFilter::All;
                                                        this.library_filter_open = false;
                                                        cx.notify();
                                                    }))
                                                    .px_3().py_2().rounded_sm()
                                                    .bg(rgb(if self.library_filter == LibraryFilter::All { COLOR_SURFACE_SELECTED } else { COLOR_SURFACE }))
                                                    .text_color(rgb(COLOR_TEXT_DEFAULT)).text_sm().child("All games")
                                            )
                                            .child(
                                                div().id("library-filter-minecraft")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.library_filter = LibraryFilter::Minecraft;
                                                        this.library_filter_open = false;
                                                        cx.notify();
                                                    }))
                                                    .px_3().py_2().rounded_sm()
                                                    .bg(rgb(if self.library_filter == LibraryFilter::Minecraft { COLOR_SURFACE_SELECTED } else { COLOR_SURFACE }))
                                                    .text_color(rgb(COLOR_TEXT_DEFAULT)).text_sm().child("Minecraft")
                                            )
                                            .child(
                                                div().id("library-filter-mass-effect")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.library_filter = LibraryFilter::MassEffect;
                                                        this.library_filter_open = false;
                                                        cx.notify();
                                                    }))
                                                    .px_3().py_2().rounded_sm()
                                                    .bg(rgb(if self.library_filter == LibraryFilter::MassEffect { COLOR_SURFACE_SELECTED } else { COLOR_SURFACE }))
                                                    .text_color(rgb(COLOR_TEXT_DEFAULT)).text_sm().child("Mass Effect")
                                            )
                                            .child(
                                                div().id("library-filter-other")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.library_filter = LibraryFilter::Other;
                                                        this.library_filter_open = false;
                                                        cx.notify();
                                                    }))
                                                    .px_3().py_2().rounded_sm()
                                                    .bg(rgb(if self.library_filter == LibraryFilter::Other { COLOR_SURFACE_SELECTED } else { COLOR_SURFACE }))
                                                    .text_color(rgb(COLOR_TEXT_DEFAULT)).text_sm().child("Other modules")
                                            )
                                    )
                                })
                        )
                )
                .when(self.module_inventory_error.is_some(), |content| {
                    content.child(
                        div()
                            .rounded_md()
                            .bg(rgb(0x30252c))
                            .border_1()
                            .border_color(rgb(0x70414a))
                            .p_3()
                            .text_color(rgb(0xffa0a6))
                            .text_sm()
                            .child(self.module_inventory_error.clone().unwrap_or_default()),
                    )
                })
                .when(self.installed_modules.is_empty() && self.module_inventory_error.is_none(), |content| {
                    content.child(
                        div()
                            .rounded_lg()
                            .bg(rgb(COLOR_SURFACE_SUBTLE))
                            .border_1()
                            .border_color(rgb(COLOR_BORDER_SUBTLE))
                            .p_6()
                            .text_color(rgb(COLOR_TEXT_SECONDARY))
                            .text_sm()
                            .child("No installed modules were found. Discover a module to get started."),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .children(self.installed_modules.iter().filter(|module| module.active && self.library_filter.matches(&module.id)).map(|module| {
                            let destination = match module.id.as_str() {
                                "io.github.waddon1.minecraft" => Some(Destination::Minecraft),
                                "io.github.waddon1.mass-effect" => Some(Destination::MassEffect),
                                _ => None,
                            };
                            let mut card = div()
                                .id(format!("installed-module-card-{}", module.id))
                                .w(px(320.))
                                .rounded_lg()
                                .bg(rgb(COLOR_SURFACE))
                                .border_1()
                                .border_color(rgb(COLOR_BORDER))
                                .p_4()
                                .flex()
                                .flex_col()
                                .gap_3()
                                .child(module_artwork_element(&module.id, 156.))
                                .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child(module.name.clone()))
                                .child(div().flex().items_center().gap_2()
                                    .child(div().px_2().py_1().rounded_sm()
                                        .bg(rgb(if module.enabled { 0x1d342c } else { 0x34272a }))
                                        .text_color(rgb(if module.enabled { 0x81cda3 } else { 0xe5a0a5 }))
                                        .text_xs().child(if module.enabled { "ENABLED" } else { "DISABLED" }))
                                    .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs()
                                        .child(format!("v{}", module.version))))
                                .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_sm().child(module.description.clone()))
                                .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child(module.id.clone()));
                            if let Some(destination) = destination {
                                card = card
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.navigate_to(destination);
                                        match destination {
                                            Destination::Minecraft => this.refresh_minecraft_module_ui(cx),
                                            Destination::MassEffect => this.refresh_mass_effect_module(cx),
                                            _ => cx.notify(),
                                        }
                                    }))
                                    .hover(|style| style.bg(rgb(0x222a35)));
                            }
                            card
                        })),
                )
                .when(
                    !self.installed_modules.is_empty()
                        && !self.installed_modules.iter().any(|module| module.active && self.library_filter.matches(&module.id)),
                    |content| {
                        content.child(
                            div().rounded_lg().bg(rgb(COLOR_SURFACE_SUBTLE))
                                .border_1().border_color(rgb(COLOR_BORDER_SUBTLE))
                                .p_5().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                                .child(format!("No installed modules match the {} filter.", self.library_filter.label()))
                        )
                    }
                ),
            Destination::ModuleManagement => self.module_management_page(cx),
            Destination::Discover => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(
                    div()
                        .rounded_lg()
                        .bg(rgb(COLOR_SURFACE_HERO))
                        .border_1()
                        .border_color(rgb(0x34303a))
                        .p_6()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_xs().text_color(rgb(COLOR_ACCENT_TEXT)).child("MODULE CATALOGUE"))
                        .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_2xl().child("Discover games and tools"))
                        .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Browse the official Ferrum game modules and inspect their published versions."))
                        .child(
                            div()
                                .id("refresh-official-catalogue")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_catalogue(cx);
                                }))
                                .px_4()
                                .py_2()
                                .rounded_md()
                                .bg(rgb(COLOR_ACCENT_PRIMARY))
                                .border_1()
                                .border_color(rgb(COLOR_ACCENT_HOVER))
                                .hover(|style| style.bg(rgb(COLOR_ACCENT_HOVER)))
                                .text_color(rgb(COLOR_TEXT_BRIGHT))
                                .text_sm()
                                .child(if self.catalogue_loading { "Loading catalogue…" } else { "Refresh official catalogue" }),
                        ),
                )
                .when(self.review_loading, |content| {
                    content.child(div().rounded_md().bg(rgb(COLOR_SURFACE_SUBTLE)).p_3()
                        .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                        .child("Fetching release metadata and validating the permission manifest before download…"))
                })
                .when(self.catalogue_error.is_some(), |content| {
                    content.child(
                        div()
                            .rounded_md()
                            .bg(rgb(0x30252c))
                            .border_1()
                            .border_color(rgb(0x70414a))
                            .p_3()
                            .text_color(rgb(0xffa0a6))
                            .text_sm()
                            .child(self.catalogue_error.clone().unwrap_or_default()),
                    )
                })
                .when(self.catalogue_modules.is_empty() && self.catalogue_error.is_none(), |content| {
                    content.child(
                        div()
                            .rounded_lg()
                            .bg(rgb(COLOR_SURFACE_SUBTLE))
                            .border_1()
                            .border_color(rgb(COLOR_BORDER_SUBTLE))
                            .p_6()
                            .text_color(rgb(COLOR_TEXT_SECONDARY))
                            .text_sm()
                            .child(if self.catalogue_loading { "Connecting to the official module catalogues…" } else { "Refresh the catalogue to load available game modules." }),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .children(self.catalogue_modules.iter().map(|module| {
                            let installed_version = self.installed_modules.iter()
                                .find(|installed| installed.id == module.id)
                                .map(|installed| installed.version.clone());
                            let versions = module.versions.iter()
                                .filter(|version| !version.yanked)
                                .map(|version| version.version.as_str())
                                .collect::<Vec<_>>()
                                .join(", ");
                            let version_label = if versions.is_empty() {
                                "No published installable release".to_owned()
                            } else {
                                format!("Available versions: {versions}")
                            };
                            div()
                                .w(px(340.))
                                .rounded_lg()
                                .bg(rgb(COLOR_SURFACE))
                                .border_1()
                                .border_color(rgb(COLOR_BORDER))
                                .p_4()
                                .flex()
                                .flex_col()
                                .gap_3()
                                .child(module_artwork_element(&module.id, 156.))
                                .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child(module.name.clone()))
                                .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_sm().child(module.description.clone()))
                                .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child(module.id.clone()))
                                .when(installed_version.is_some(), |card| {
                                    card.child(div().text_color(rgb(COLOR_SUCCESS)).text_xs()
                                        .child(format!("Installed · v{}", installed_version.clone().unwrap_or_default())))
                                })
                                .child(div().text_color(rgb(COLOR_ACCENT_TEXT)).text_xs().child(version_label))
                                .children(module.versions.iter().filter(|version| !version.yanked).map(|version| {
                                    let release_url = version.release_metadata.clone();
                                    let version_name = version.version.clone();
                                    let is_current = installed_version.as_deref() == Some(version_name.as_str());
                                    let button_label = if is_current {
                                        format!("Installed · v{version_name}")
                                    } else if installed_version.is_some() {
                                        format!("Review update to v{version_name}")
                                    } else {
                                        format!("Review install v{version_name}")
                                    };
                                    let trigger_focus = if installed_version.is_some() {
                                        self.update_trigger_focus.clone()
                                    } else {
                                        self.install_trigger_focus.clone()
                                    };
                                    let return_focus = trigger_focus.clone();
                                    div()
                                        .id(format!("review-module-{}-{}", module.id, version_name))
                                        .track_focus(&trigger_focus)
                                        .when(!is_current, |button| {
                                            button.on_click(cx.listener(move |this, _, _, cx| {
                                                this.dialog_return_focus = Some(return_focus.clone());
                                                this.begin_module_install(release_url.clone(), cx);
                                            }))
                                        })
                                        .px_3().py_2().rounded_md()
                                        .bg(rgb(if is_current { COLOR_SURFACE_SUBTLE } else { COLOR_BUTTON_SECONDARY }))
                                        .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                        .when(!is_current, |button| button.hover(|style| style.bg(rgb(0x343d49))))
                                        .text_color(rgb(if is_current { COLOR_TEXT_QUIET } else { COLOR_TEXT_DEFAULT })).text_sm()
                                        .child(button_label)
                                }))
                        })),
                ),
            Destination::Downloads => {
                let progress_fraction = if self.install_progress_total > 0 {
                    (self.install_progress_done as f32 / self.install_progress_total as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let progress_label = if self.active_task_progress_is_bytes {
                    if self.install_progress_total > 0 {
                        format!(
                            "Downloaded {:.1} MiB of {:.1} MiB",
                            self.install_progress_done as f64 / 1_048_576.0,
                            self.install_progress_total as f64 / 1_048_576.0,
                        )
                    } else {
                        format!("Downloaded {:.1} MiB", self.install_progress_done as f64 / 1_048_576.0)
                    }
                } else if self.install_progress_total > 0 {
                    format!("Completed {} of {} files", self.install_progress_done, self.install_progress_total)
                } else if self.active_task_phase.as_deref().is_some_and(|phase| phase.to_ascii_lowercase().contains("update")) {
                    "Applying update…".to_owned()
                } else {
                    "Preparing installation…".to_owned()
                };
                let phase_label = self.active_task_phase.clone().unwrap_or_else(|| {
                    if self.install_progress_total > 0 && self.install_progress_done >= self.install_progress_total {
                        "Package downloaded · verifying and extracting".to_owned()
                    } else {
                        "Downloading package".to_owned()
                    }
                });
                div()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(
                        div()
                            .rounded_lg()
                            .bg(rgb(COLOR_SURFACE_HERO))
                            .border_1()
                            .border_color(rgb(0x34303a))
                            .p_6()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(div().text_xs().text_color(rgb(COLOR_ACCENT_TEXT)).child("ACTIVITY"))
                            .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_2xl().child("Downloads and updates"))
                            .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Live progress for module installs, Minecraft modpacks and content updates.")),
                    )
                    .when(self.active_task.is_some(), |content| {
                        content.child(
                            div().rounded_lg().bg(rgb(COLOR_SURFACE)).border_1()
                                .border_color(rgb(COLOR_BORDER)).p_5().flex().flex_col().gap_3()
                                .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child(self.active_task.clone().unwrap_or_default()))
                                .child(div().text_color(rgb(COLOR_ACCENT_TEXT)).text_sm().child(phase_label))
                                .child(div().w_full().h(px(7.)).rounded_full().bg(rgb(COLOR_BORDER_SUBTLE))
                                    .child(div().h(px(7.)).w(px(280. * progress_fraction)).rounded_full().bg(rgb(COLOR_ACCENT_PRIMARY))))
                                .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_xs().child(progress_label))
                                .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child("Verification and extraction continue after the package transfer completes."))
                                .when(self.install_cancel.is_some(), |card| {
                                    card.child(
                                        div()
                                            .id("cancel-module-download")
                                            .on_click(cx.listener(|this, _, _, cx| this.cancel_module_install(cx)))
                                            .px_3().py_2().rounded_md()
                                            .bg(rgb(COLOR_BUTTON_SECONDARY))
                                            .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                            .text_color(rgb(COLOR_TEXT_DEFAULT)).text_sm()
                                            .child("Cancel download")
                                    )
                                }),
                        )
                    })
                .when(self.download_history_error.is_some(), |content| {
                    content.child(
                        div().rounded_md().bg(rgb(COLOR_SURFACE_SUBTLE)).border_1()
                            .border_color(rgb(COLOR_BORDER_SUBTLE)).p_3()
                            .text_color(rgb(COLOR_ACCENT_TEXT)).text_sm()
                            .child(format!("Could not save or load task history: {}", self.download_history_error.clone().unwrap_or_default())),
                    )
                })
                .when(!self.download_history.is_empty(), |content| {
                    content.child(
                        div().flex().flex_col().gap_3()
                            .child(div().text_xs().text_color(rgb(COLOR_ACCENT_LABEL)).child("RECENT ACTIVITY"))
                            .children(self.download_history.iter().take(20).map(|task| {
                                let outcome_label = match task.outcome.as_str() {
                                    "installed" => "Installed",
                                    "updated" => "Updated",
                                    "cancelled" => "Cancelled",
                                    "failed" => "Failed",
                                    _ => "Unknown",
                                };
                                let outcome_color = match task.outcome.as_str() {
                                    "installed" | "updated" => COLOR_SUCCESS,
                                    "cancelled" => COLOR_TEXT_SECONDARY,
                                    _ => COLOR_ACCENT_TEXT,
                                };
                                div().rounded_lg().bg(rgb(COLOR_SURFACE)).border_1()
                                    .border_color(rgb(COLOR_BORDER)).p_4().flex().flex_col().gap_2()
                                    .child(
                                        div().flex().items_center().justify_between()
                                            .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_base().child(task.title.clone()))
                                            .child(div().text_color(rgb(outcome_color)).text_xs().child(outcome_label)),
                                    )
                                    .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child(task.detail.clone()))
                            })),
                    )
                })
                .when(self.download_history.is_empty() && self.active_task.is_none(), |content| {
                    content.child(
                        div()
                            .rounded_lg()
                            .bg(rgb(COLOR_SURFACE_SUBTLE))
                            .border_1()
                            .border_color(rgb(COLOR_BORDER_SUBTLE))
                            .p_6()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_2()
                            .child(div().text_color(rgb(COLOR_TEXT_DEFAULT)).text_lg().child("No recent tasks"))
                            .child(div().text_color(rgb(0x8792a0)).text_sm().child("Module and Minecraft install/update activity will appear here.")),
                    )
                })
            },
            Destination::Minecraft => div().child(self.minecraft_workspace(cx)),
            Destination::MassEffect => div().child(self.mass_effect_workspace(cx)),
            Destination::Settings => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(
                    div()
                        .rounded_lg()
                        .bg(rgb(COLOR_SURFACE_HERO))
                        .border_1()
                        .border_color(rgb(0x34303a))
                        .p_6()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_xs().text_color(rgb(COLOR_ACCENT_TEXT)).child("PREFERENCES"))
                        .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_2xl().child("Ferrum settings"))
                        .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("These preferences are loaded from and saved through Ferrum Core.")),
                )
                .child(
                    div().rounded_lg().bg(rgb(COLOR_SURFACE)).border_1()
                        .border_color(rgb(COLOR_BORDER)).p_5().flex().flex_col().gap_4()
                        .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child("Microsoft account"))
                        .when(self.microsoft_account.is_some(), |panel| {
                            let username = self.microsoft_account.as_ref().map(|account| account.username.clone()).unwrap_or_default();
                            panel.child(div().flex().items_center().justify_between()
                                .child(div().flex().flex_col().gap_1()
                                    .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_base().child(username))
                                    .child(div().text_color(rgb(COLOR_SUCCESS)).text_xs().child("Connected · Minecraft Java Edition session"))))
                                .child(div().flex().gap_2()
                                    .child(div().id("refresh-microsoft-session")
                                        .on_click(cx.listener(|this, _, _, cx| this.refresh_microsoft_account(cx)))
                                        .px_3().py_2().rounded_md().bg(rgb(COLOR_BUTTON_SECONDARY))
                                        .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                        .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                                        .child(if self.account_loading { "Checking…" } else { "Refresh session" }))
                                    .child(div().id("sign-out-microsoft-account")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm_account_sign_out = true;
                                            this.account_notice = Some("Sign out of this Microsoft account on this device?".to_owned());
                                            cx.notify();
                                        }))
                                        .px_3().py_2().rounded_md().bg(rgb(COLOR_BUTTON_SECONDARY))
                                        .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                        .text_color(rgb(COLOR_ACCENT_TEXT)).text_sm().child("Sign out")))
                        })
                        .when(self.microsoft_account.is_none(), |panel| {
                            panel.child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                                .child("No Microsoft account is connected. Sign in to play online and access your Minecraft profile."))
                                .child(div().id("microsoft-sign-in")
                                    .on_click(cx.listener(|this, _, _, cx| this.start_microsoft_sign_in(cx)))
                                    .px_4().py_3().rounded_md().bg(rgb(COLOR_ACCENT_PRIMARY))
                                    .border_1().border_color(rgb(COLOR_ACCENT_BORDER))
                                    .hover(|style| style.bg(rgb(COLOR_ACCENT_HOVER)))
                                    .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                                    .child(if self.account_signing_in { "Waiting for Microsoft…" } else { "Sign in with Microsoft" }))
                        })
                        .when(self.account_device_code.is_some(), |panel| {
                            let (uri, code) = self.account_device_code.clone().unwrap_or_default();
                            panel.child(div().rounded_md().bg(rgb(COLOR_SURFACE_SUBTLE)).border_1()
                                .border_color(rgb(COLOR_BORDER_SUBTLE)).p_4().flex().flex_col().gap_3()
                                .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm().child("Complete sign-in in your browser"))
                                .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Open the Microsoft device sign-in page and enter this code:"))
                                .child(div().text_color(rgb(COLOR_ACCENT_TEXT)).text_2xl().child(code))
                                .child(div().id("open-microsoft-device-login")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        match ferrum_launcher::open_external_url(&uri) {
                                            Ok(()) => this.account_notice = Some("Microsoft sign-in page opened in your browser.".to_owned()),
                                            Err(error) => this.account_notice = Some(format!("Could not open Microsoft sign-in page: {error:#}")),
                                        }
                                        cx.notify();
                                    }))
                                    .px_3().py_2().rounded_md().bg(rgb(COLOR_BUTTON_SECONDARY))
                                    .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                    .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm().child("Open Microsoft sign-in page"))
                            )
                        })
                        .when(self.confirm_account_sign_out, |panel| {
                            panel.child(div().flex().gap_2()
                                .child(div().id("confirm-microsoft-sign-out")
                                    .on_click(cx.listener(|this, _, _, cx| this.sign_out_microsoft_account(cx)))
                                    .px_3().py_2().rounded_md().bg(rgb(COLOR_ACCENT_PRIMARY))
                                    .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm().child("Confirm sign out"))
                                .child(div().id("cancel-microsoft-sign-out")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_account_sign_out = false;
                                        this.account_notice = None;
                                        cx.notify();
                                    }))
                                    .px_3().py_2().rounded_md().bg(rgb(COLOR_BUTTON_SECONDARY))
                                    .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                    .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm().child("Cancel")))
                        })
                        .when(self.account_notice.is_some(), |panel| {
                            panel.child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                                .child(self.account_notice.clone().unwrap_or_default()))
                        })
                )
                .child(
                    div()
                        .rounded_lg()
                        .bg(rgb(COLOR_SURFACE))
                        .border_1()
                        .border_color(rgb(COLOR_BORDER))
                        .p_5()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child("Game settings"))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child(format!("Memory allocation · {} GB", self.settings.memory_gb)))
                                .child(
                                    div().flex().gap_2()
                                        .child(
                                            div().id("memory-decrease")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    let previous = this.settings.memory_gb;
                                                    this.settings.memory_gb = previous.saturating_sub(1).max(1);
                                                    if let Err(error) = ferrum_launcher::save_settings(&this.settings) {
                                                        this.settings.memory_gb = previous;
                                                        this.settings_notice = Some(format!("Could not save settings: {error:#}"));
                                                    } else {
                                                        this.settings_notice = Some("Memory allocation saved.".to_owned());
                                                    }
                                                    cx.notify();
                                                }))
                                                .px_3().py_2().rounded_md()
                                                .bg(rgb(COLOR_BUTTON_SECONDARY))
                                                .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                                .text_color(rgb(COLOR_TEXT_BRIGHT))
                                                .child("−"),
                                        )
                                        .child(
                                            div().id("memory-increase")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    let previous = this.settings.memory_gb;
                                                    this.settings.memory_gb = previous.saturating_add(1).min(64);
                                                    if let Err(error) = ferrum_launcher::save_settings(&this.settings) {
                                                        this.settings.memory_gb = previous;
                                                        this.settings_notice = Some(format!("Could not save settings: {error:#}"));
                                                    } else {
                                                        this.settings_notice = Some("Memory allocation saved.".to_owned());
                                                    }
                                                    cx.notify();
                                                }))
                                                .px_3().py_2().rounded_md()
                                                .bg(rgb(COLOR_BUTTON_SECONDARY))
                                                .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                                .text_color(rgb(COLOR_TEXT_BRIGHT))
                                                .child("+"),
                                        ),
                                ),
                        )
                        .child(
                            div().flex().items_center().justify_between()
                                .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Offline mode"))
                                .child(
                                    div().id("toggle-offline-mode")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let previous = this.settings.offline;
                                            this.settings.offline = !previous;
                                            if let Err(error) = ferrum_launcher::save_settings(&this.settings) {
                                                this.settings.offline = previous;
                                                this.settings_notice = Some(format!("Could not save settings: {error:#}"));
                                            } else {
                                                this.settings_notice = Some("Offline mode preference saved.".to_owned());
                                            }
                                            cx.notify();
                                        }))
                                        .px_3().py_2().rounded_md()
                                        .bg(rgb(COLOR_BUTTON_SECONDARY))
                                        .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                        .text_color(rgb(COLOR_TEXT_BRIGHT))
                                        .text_sm()
                                        .child(if self.settings.offline { "On" } else { "Off" }),
                                ),
                        )
                        .child(
                            div().flex().items_center().justify_between()
                                .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Bubblewrap game sandbox"))
                                .child(
                                    div().id("toggle-game-sandbox")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let previous = this.settings.sandbox;
                                            this.settings.sandbox = !previous;
                                            if let Err(error) = ferrum_launcher::save_settings(&this.settings) {
                                                this.settings.sandbox = previous;
                                                this.settings_notice = Some(format!("Could not save settings: {error:#}"));
                                            } else {
                                                this.settings_notice = Some("Sandbox preference saved.".to_owned());
                                            }
                                            cx.notify();
                                        }))
                                        .px_3().py_2().rounded_md()
                                        .bg(rgb(COLOR_BUTTON_SECONDARY))
                                        .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                        .text_color(rgb(COLOR_TEXT_BRIGHT))
                                        .text_sm()
                                        .child(if self.settings.sandbox { "On" } else { "Off" }),
                                ),
                        )
                        .when(self.settings_notice.is_some(), |content| {
                            content.child(
                                div().text_color(rgb(COLOR_ACCENT_TEXT)).text_sm()
                                    .child(self.settings_notice.clone().unwrap_or_default()),
                            )
                        }),
                ),
        }
    }

    fn minecraft_workspace(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let contribution = self.minecraft_contribution.as_ref();
        let screen = contribution.and_then(|value| value.screens.iter().find(|screen| screen.id == self.minecraft_screen));
        div().flex().flex_col().gap_5()
            .child(
                div().rounded_lg().bg(rgb(COLOR_SURFACE_HERO)).border_1()
                    .border_color(rgb(0x34303a)).p_5().flex().flex_col().gap_3()
                    .child(div().text_xs().text_color(rgb(COLOR_ACCENT_TEXT)).child("NATIVE RUST ENGINE"))
                    .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_2xl().child("Minecraft"))
                    .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Modrinth and CurseForge share Ferrum's native installer, instance registry, update engine and launch pipeline."))
                    .child(module_artwork_element("io.github.waddon1.minecraft", 184.))
                    .child(div().flex().flex_wrap().gap_2()
                        .children(contribution.into_iter().flat_map(|value| value.screens.iter()).map(|candidate| {
                            let id = candidate.id.clone();
                            let selected = self.minecraft_screen == candidate.id;
                            div().id(format!("minecraft-screen-{id}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.minecraft_screen = id.clone();
                                    this.module_status = None;
                                    cx.notify();
                                }))
                                .px_3().py_2().rounded_md()
                                .bg(rgb(if selected { COLOR_SURFACE_SELECTED } else { COLOR_BUTTON_SECONDARY }))
                                .border_1().border_color(rgb(if selected { COLOR_ACCENT_BORDER } else { COLOR_BUTTON_BORDER }))
                                .hover(|style| style.bg(rgb(0x343d49)))
                                .text_color(rgb(if selected { COLOR_TEXT_BRIGHT } else { COLOR_TEXT_SECONDARY }))
                                .text_sm().child(candidate.title.clone())
                        }))
                    )
                    .child(div().flex().items_center().gap_2()
                        .child(div().id("refresh-minecraft-native-ui")
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_minecraft_module_ui(cx)))
                            .px_3().py_2().rounded_md().bg(rgb(COLOR_ACCENT_PRIMARY))
                            .border_1().border_color(rgb(COLOR_ACCENT_HOVER))
                            .hover(|style| style.bg(rgb(COLOR_ACCENT_HOVER)))
                            .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                            .child(if self.minecraft_ui_loading { "Connecting…" } else { "Refresh module" }))
                        .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child("No external launcher runtime or daemon"))
                    )
            )
            .when(self.minecraft_ui_loading, |panel| {
                panel.child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).child("Loading native Minecraft workflows…"))
            })
            .when(self.minecraft_ui_error.is_some(), |panel| {
                panel.child(div().rounded_md().bg(rgb(COLOR_SURFACE_SUBTLE)).p_4()
                    .text_color(rgb(COLOR_TEXT_SECONDARY))
                    .child(self.minecraft_ui_error.clone().unwrap_or_default()))
            })
            .when(screen.is_some(), |panel| {
                let screen = screen.unwrap();
                panel.child(div().flex().flex_col().gap_4()
                    .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_xl().child(screen.title.clone()))
                    .children(screen.nodes.iter().map(|node| self.render_module_node(node, cx))))
            })
            .when(self.module_status.is_some(), |panel| {
                panel.child(div().rounded_md().bg(rgb(COLOR_SURFACE_SUBTLE)).border_1()
                    .border_color(rgb(COLOR_BORDER_SUBTLE)).p_3()
                    .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                    .child(self.module_status.clone().unwrap_or_default()))
            })
    }

    fn mass_effect_workspace(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let contribution = self.mass_effect_contribution.as_ref();
        let screen = contribution.and_then(|value| value.screens.iter()
            .find(|screen| screen.id == self.mass_effect_screen));
        div().flex().flex_col().gap_5()
            .child(div().rounded_lg().bg(rgb(COLOR_SURFACE_HERO)).border_1()
                .border_color(rgb(0x34303a)).p_6().flex().flex_col().gap_3()
                .child(div().text_xs().text_color(rgb(COLOR_ACCENT_TEXT)).child("MASS EFFECT LEGENDARY EDITION"))
                .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_2xl().child("Legendary Edition Multiplayer"))
                .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Detect the game installation, install LMP, and update LMP, MilanHost and LMP Launcher independently."))
                .child(module_artwork_element("io.github.waddon1.mass-effect", 184.))
                .child(div().flex().flex_wrap().gap_2()
                    .children(contribution.into_iter().flat_map(|value| value.screens.iter()).map(|candidate| {
                        let id = candidate.id.clone();
                        let selected = self.mass_effect_screen == candidate.id;
                        div().id(format!("mass-effect-screen-{id}"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.mass_effect_screen = id.clone();
                                this.mass_effect_status = None;
                                this.module_status = None;
                                cx.notify();
                            }))
                            .px_3().py_2().rounded_md()
                            .bg(rgb(if selected { COLOR_SURFACE_SELECTED } else { COLOR_BUTTON_SECONDARY }))
                            .border_1().border_color(rgb(if selected { COLOR_ACCENT_BORDER } else { COLOR_BUTTON_BORDER }))
                            .hover(|style| style.bg(rgb(0x343d49)))
                            .text_color(rgb(if selected { COLOR_TEXT_BRIGHT } else { COLOR_TEXT_SECONDARY }))
                            .text_sm().child(candidate.title.clone())
                    }))
                )
                .child(div().id("refresh-mass-effect-module")
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_mass_effect_module(cx)))
                    .px_3().py_2().rounded_md().bg(rgb(COLOR_BUTTON_SECONDARY))
                    .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                    .hover(|style| style.bg(rgb(0x343d49)))
                    .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                    .child(if self.mass_effect_loading { "Connecting…" } else { "Reconnect module" }))
            )
            .when(self.mass_effect_loading, |panel| {
                panel.child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).child("Loading Mass Effect workflows…"))
            })
            .when(self.mass_effect_status.is_some(), |panel| {
                panel.child(div().rounded_md().bg(rgb(COLOR_SURFACE_SUBTLE)).p_4()
                    .text_color(rgb(COLOR_TEXT_SECONDARY))
                    .child(self.mass_effect_status.clone().unwrap_or_default()))
            })
            .when(screen.is_some(), |panel| {
                let screen = screen.unwrap();
                panel.child(div().flex().flex_col().gap_4()
                    .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_xl().child(screen.title.clone()))
                    .children(screen.nodes.iter().map(|node| self.render_module_node(node, cx))))
            })
            .when(self.module_status.is_some(), |panel| {
                panel.child(div().rounded_md().bg(rgb(COLOR_SURFACE_SUBTLE)).border_1()
                    .border_color(rgb(COLOR_BORDER_SUBTLE)).p_3()
                    .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                    .child(self.module_status.clone().unwrap_or_default()))
            })
    }

    fn render_module_node(
        &self,
        node: &ferrum_launcher::module_system::protocol::UiNode,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        use ferrum_launcher::module_system::protocol::UiNode;
        let shell = div().w_full().flex().flex_col().gap_2();
        match node {
            UiNode::Text { text, .. } => shell.child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child(text.clone())),
            UiNode::Link { id, label, url } => {
                let target = url.clone();
                let label_text = label.clone();
                shell.child(div().id(format!("minecraft-link-{id}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match ferrum_launcher::open_external_url(&target) {
                            Ok(()) => this.module_status = Some(format!("Opened {label_text} in your browser.")),
                            Err(error) => this.module_status = Some(format!("Could not open {label_text}: {error:#}")),
                        }
                        cx.notify();
                    }))
                    .px_2().py_1().rounded_sm()
                    .hover(|style| style.bg(rgb(COLOR_BUTTON_SECONDARY)))
                    .text_color(rgb(COLOR_ACCENT_TEXT)).text_sm()
                    .child(format!("↗ {label} · {url}")))
            },
            UiNode::Action { id, label, action } => {
                let action_id = id.clone();
                let action = action.clone();
                let running = self.module_action_running.as_deref() == Some(id.as_str());
                let disabled = self.module_action_running.is_some();
                shell.child(div().id(format!("minecraft-action-{id}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.invoke_module_action(action_id.clone(), action.clone(), None, None, cx);
                    }))
                    .px_4().py_2().rounded_md()
                    .bg(rgb(if disabled { COLOR_BUTTON_SECONDARY } else { COLOR_ACCENT_PRIMARY }))
                    .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                    .hover(|style| style.bg(rgb(COLOR_ACCENT_HOVER)))
                    .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                    .child(if running { format!("{label} · Working…") } else { label.clone() }))
            }
            UiNode::ModpackCard { id, title, description, downloads, followers, versions, version_labels, badges, default_version, action_label, action, .. } => {
                let selected_key = format!("minecraft-card:{id}");
                let selected = self.module_selected_versions.get(&selected_key).cloned()
                    .or_else(|| default_version.clone()).or_else(|| versions.first().cloned()).unwrap_or_default();
                let label = versions.iter().position(|v| v == &selected)
                    .and_then(|index| version_labels.get(index).cloned()).unwrap_or_else(|| selected.clone());
                let mut card = div().rounded_lg().bg(rgb(COLOR_SURFACE)).border_1()
                    .border_color(rgb(COLOR_BORDER)).p_4().flex().flex_col().gap_3()
                    .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child(title.clone()))
                    .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child(description.clone()));
                let mut meta = Vec::new();
                if let Some(value) = downloads { meta.push(format!("{value} downloads")); }
                if let Some(value) = followers { meta.push(format!("{value} followers")); }
                meta.extend(badges.iter().cloned());
                if !meta.is_empty() { card = card.child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_xs().child(meta.join(" · "))); }
                if !versions.is_empty() {
                    let id_for_version = id.clone();
                    card = card.child(div().flex().flex_wrap().gap_2()
                        .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child(format!("Version: {label}")))
                        .children(versions.iter().enumerate().map(|(index, version)| {
                            let chosen = version.clone();
                            let key = id_for_version.clone();
                            let selected = version == &selected;
                            div().id(format!("minecraft-card-version-{key}-{index}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.module_selected_versions.insert(format!("minecraft-card:{key}"), chosen.clone());
                                    cx.notify();
                                }))
                                .px_2().py_1().rounded_sm()
                                .bg(rgb(if selected { COLOR_SURFACE_SELECTED } else { COLOR_BUTTON_SECONDARY }))
                                .text_color(rgb(COLOR_TEXT_SECONDARY)).text_xs()
                                .child(version_labels.get(index).cloned().unwrap_or_else(|| version.clone()))
                        }))
                    );
                }
                let action_id = id.clone();
                let action = action.clone();
                let selected_version = selected.clone();
                card = card.child(div().id(format!("minecraft-card-install-{id}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.invoke_module_action(format!("minecraft-card:{action_id}"), action.clone(), None, Some(selected_version.clone()), cx);
                    }))
                    .px_4().py_2().rounded_md().bg(rgb(COLOR_ACCENT_PRIMARY))
                    .border_1().border_color(rgb(COLOR_ACCENT_HOVER))
                    .hover(|style| style.bg(rgb(COLOR_ACCENT_HOVER)))
                    .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                    .child(action_label.clone().unwrap_or_else(|| "Install".to_owned())));
                shell.child(card)
            }
            UiNode::TextInput { id, label, placeholder, secret, value_from, value_path } => {
                let value = self.module_inputs.get(id).cloned().or_else(|| {
                    let raw = self.module_results.get(value_from.as_ref()?)?;
                    let value = value_path.as_ref().and_then(|path| raw.pointer(path)).unwrap_or(raw);
                    value.as_str().map(str::to_owned)
                }).unwrap_or_default();
                let input = self.module_input_control(id, placeholder.as_deref(), &value, *secret, cx);
                let shell = shell.child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child(label.clone()));
                if id.contains("archive") {
                    let picker_id = id.clone();
                    shell.child(div().flex().items_center().gap_2()
                        .child(input)
                        .child(div().id(format!("minecraft-browse-{id}"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.choose_minecraft_archive(picker_id.clone(), cx);
                            }))
                            .px_3().py_2().rounded_md().bg(rgb(COLOR_BUTTON_SECONDARY))
                            .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                            .hover(|style| style.bg(rgb(0x343d49)))
                            .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Browse…")))
                } else {
                    shell.child(input)
                }
            }
            UiNode::FolderPicker { id, label, placeholder } => {
                let value = self.module_inputs.get(id).cloned().unwrap_or_default();
                let input = self.module_input_control(id, placeholder.as_deref(), &value, false, cx);
                let picker_id = id.clone();
                shell.child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child(label.clone()))
                    .child(div().flex().items_center().gap_2().child(input)
                        .child(div().id(format!("minecraft-folder-browse-{id}"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.choose_minecraft_path(picker_id.clone(), true, cx);
                            }))
                            .px_3().py_2().rounded_md().bg(rgb(COLOR_BUTTON_SECONDARY))
                            .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                            .hover(|style| style.bg(rgb(0x343d49)))
                            .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Browse…")))
            }
            UiNode::FilePicker { id, label, placeholder } => {
                let value = self.module_inputs.get(id).cloned().unwrap_or_default();
                let input = self.module_input_control(id, placeholder.as_deref(), &value, false, cx);
                let picker_id = id.clone();
                shell.child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child(label.clone()))
                    .child(div().flex().items_center().gap_2().child(input)
                        .child(div().id(format!("minecraft-file-browse-{id}"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.choose_minecraft_path(picker_id.clone(), false, cx);
                            }))
                            .px_3().py_2().rounded_md().bg(rgb(COLOR_BUTTON_SECONDARY))
                            .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                            .hover(|style| style.bg(rgb(0x343d49)))
                            .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Browse…")))
            }
            UiNode::Select { id, label, options, default, options_from, options_field, value_from, value_path } => {
                let mut resolved = options.clone();
                if let (Some(source), Some(field)) = (options_from, options_field) {
                    if let Some(values) = self.module_results.get(source)
                        .and_then(|raw| json_value_at_path(raw, field)).and_then(serde_json::Value::as_array) {
                        resolved = values.iter().filter_map(|value| value.as_str().map(str::to_owned)).collect();
                    }
                }
                let selected_from_result = value_from.as_ref()
                    .and_then(|source| self.module_results.get(source))
                    .and_then(|raw| value_path.as_deref().and_then(|path| raw.pointer(path)).or(Some(raw)))
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned);
                let selected = self.module_inputs.get(id).cloned()
                    .or(selected_from_result)
                    .or_else(|| default.clone()).or_else(|| resolved.first().cloned()).unwrap_or_default();
                let control_id = id.clone();
                shell.child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child(label.clone()))
                    .child(div().flex().flex_wrap().gap_2()
                        .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_xs().child(selected.clone()))
                        .children(resolved.iter().enumerate().map(|(index, option)| {
                            let value = option.clone();
                            let key = control_id.clone();
                            let active = option == &selected;
                            div().id(format!("minecraft-select-{key}-{index}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.module_inputs.insert(key.clone(), value.clone());
                                    cx.notify();
                                }))
                                .px_2().py_1().rounded_sm()
                                .bg(rgb(if active { COLOR_SURFACE_SELECTED } else { COLOR_BUTTON_SECONDARY }))
                                .text_color(rgb(COLOR_TEXT_SECONDARY)).text_xs().child(option.clone())
                        }))
                    )
            }
            UiNode::DataList { id, key, collection, primary_field, secondary_fields, row_action, row_action_label, row_actions, subtitle_field, badge_fields, versions_field, default_version_field, refresh_action, .. } => {
                let response = self.module_results.get(key).cloned().unwrap_or(serde_json::Value::Null);
                let items = json_value_at_path(&response, collection).and_then(serde_json::Value::as_array).map(|values| values.to_vec()).unwrap_or_default();
                let mut list = div().rounded_lg().bg(rgb(COLOR_SURFACE_SUBTLE)).border_1()
                    .border_color(rgb(COLOR_BORDER_SUBTLE)).p_3().flex().flex_col().gap_3();
                if let Some(action) = refresh_action {
                    let action = action.clone();
                    let result_key = key.clone();
                    list = list.child(div().id(format!("minecraft-list-refresh-{id}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.invoke_module_action(result_key.clone(), action.clone(), None, None, cx);
                        }))
                        .px_3().py_2().rounded_md().bg(rgb(COLOR_BUTTON_SECONDARY))
                        .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                        .hover(|style| style.bg(rgb(0x343d49)))
                        .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Refresh"));
                }
                if items.is_empty() {
                    list = list.child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_sm().child("No results yet. Run the corresponding action or refresh."));
                } else {
                    list = list.children(items.iter().enumerate().map(|(index, item)| {
                        let row_key = item.get("slug").or_else(|| item.get("id"))
                            .or_else(|| item.get("directory_name")).or_else(|| item.get("project_id"))
                            .and_then(serde_json::Value::as_str).unwrap_or("").to_owned();
                        let selection_key = format!("minecraft-list:{key}:{row_key}:{index}");
                        let versions = versions_field.as_ref().and_then(|field| json_value_at_path(item, field))
                            .and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
                        let default_version = default_version_field.as_ref().and_then(|field| json_value_at_path(item, field))
                            .and_then(serde_json::Value::as_str).map(str::to_owned);
                        let selected_version = self.module_selected_versions.get(&selection_key).cloned()
                            .or(default_version).or_else(|| versions.first().and_then(serde_json::Value::as_str).map(str::to_owned))
                            .unwrap_or_default();
                        let mut row = div().rounded_md().bg(rgb(COLOR_SURFACE)).p_3().flex().flex_col().gap_2()
                            .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm().child(json_field_display(item, primary_field)));
                        if let Some(field) = subtitle_field {
                            row = row.child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_xs().child(json_field_display(item, field)));
                        }
                        for field in secondary_fields {
                            if let Some(value) = item.get(field) {
                                if !value.is_null() && value.as_str() != Some("") {
                                    row = row.child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_xs()
                                        .child(format!("{field}: {}", json_value_display(value))));
                                }
                            }
                        }
                        for field in badge_fields {
                            if let Some(value) = item.get(field) {
                                row = row.child(div().text_color(rgb(COLOR_ACCENT_TEXT)).text_xs()
                                    .child(format!("{field}: {}", json_value_display(value))));
                            }
                        }
                        if !versions.is_empty() {
                            row = row.child(div().flex().flex_wrap().gap_1()
                                .children(versions.iter().enumerate().filter_map(|(v_index, version)| {
                                    let value = version.as_str()?.to_owned();
                                    let click_value = value.clone();
                                    let key = selection_key.clone();
                                    let active = value == selected_version;
                                    Some(div().id(format!("minecraft-version-{index}-{v_index}"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.module_selected_versions.insert(key.clone(), click_value.clone());
                                            cx.notify();
                                        }))
                                        .px_2().py_1().rounded_sm()
                                        .bg(rgb(if active { COLOR_SURFACE_SELECTED } else { COLOR_BUTTON_SECONDARY }))
                                        .text_color(rgb(COLOR_TEXT_SECONDARY)).text_xs().child(value))
                                }))
                            );
                        }
                        if let Some(action) = row_action {
                            let action = action.clone();
                            let item = item.clone();
                            let action_id = format!("minecraft-row:{key}:{index}");
                            let selected = selected_version.clone();
                            row = row.child(div().id(format!("minecraft-row-action-{key}-{index}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.invoke_module_action(action_id.clone(), action.clone(), Some(item.clone()), Some(selected.clone()), cx);
                                }))
                                .px_3().py_2().rounded_md().bg(rgb(COLOR_ACCENT_PRIMARY))
                                .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                                .child(row_action_label.clone().unwrap_or_else(|| "Run".to_owned())));
                        }
                        for row_action in row_actions {
                            let action = row_action.action.clone();
                            let item = item.clone();
                            let label = row_action.label.clone();
                            let action_id = format!("minecraft-row:{key}:{index}:{label}");
                            let selected = selected_version.clone();
                            row = row.child(div().id(format!("minecraft-row-action-{key}-{index}-{label}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.invoke_module_action(action_id.clone(), action.clone(), Some(item.clone()), Some(selected.clone()), cx);
                                }))
                                .px_3().py_2().rounded_md().bg(rgb(COLOR_BUTTON_SECONDARY))
                                .border_1().border_color(rgb(COLOR_BUTTON_BORDER))
                                .hover(|style| style.bg(rgb(0x343d49)))
                                .text_color(rgb(COLOR_TEXT_SECONDARY)).text_xs().child(label.clone()));
                        }
                        row
                    }));
                }
                shell.child(list)
            }
            UiNode::Group { label, children, .. } => {
                let mut group = div().rounded_lg().bg(rgb(COLOR_SURFACE)).border_1()
                    .border_color(rgb(COLOR_BORDER)).p_4().flex().flex_col().gap_3();
                if let Some(label) = label {
                    group = group.child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child(label.clone()));
                }
                shell.child(group.children(children.iter().map(|child| self.render_module_node(child, cx))))
            }
            UiNode::Dialog { label, children, .. } => {
                let group = div().rounded_lg().bg(rgb(COLOR_SURFACE)).border_1()
                    .border_color(rgb(COLOR_ACCENT_BORDER)).p_4().flex().flex_col().gap_3()
                    .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child(label.clone()))
                    .children(children.iter().map(|child| self.render_module_node(child, cx)));
                shell.child(group)
            }
            UiNode::Status { key, .. } => shell.child(div().rounded_md().bg(rgb(COLOR_SURFACE_SUBTLE)).p_3()
                .text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                .child(self.module_results.get(key).map(summarize_minecraft_result)
                    .unwrap_or_else(|| "No operation has run yet.".to_owned()))),
            UiNode::AvatarPreview { key, .. } => shell.child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm()
                .child(self.module_results.get(key).map(summarize_minecraft_result)
                    .unwrap_or_else(|| "No preview is loaded.".to_owned()))),
        }
    }

    fn module_input_control(
        &self,
        id: &str,
        placeholder: Option<&str>,
        value: &str,
        secret: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let click_input_id = id.to_owned();
        let key_input_id = id.to_owned();
        let initial_value = value.to_owned();
        let initial_cursor = value.len();
        let selection = self.module_input_selection.get(id).copied()
            .unwrap_or_else(|| InputSelection::collapsed(initial_cursor));
        let selected = selection.range();
        let is_empty = value.is_empty();

        let (before, selected_text, after) = if secret {
            let before_chars = value.get(..selected.start).unwrap_or("").chars().count();
            let selected_chars = value.get(selected.clone()).unwrap_or("").chars().count();
            let after_chars = value.get(selected.end..).unwrap_or("").chars().count();
            (
                "•".repeat(before_chars),
                "•".repeat(selected_chars),
                "•".repeat(after_chars),
            )
        } else {
            (
                value.get(..selected.start).unwrap_or("").to_owned(),
                value.get(selected.clone()).unwrap_or("").to_owned(),
                value.get(selected.end..).unwrap_or("").to_owned(),
            )
        };

        let field = div()
            .id(format!("minecraft-input-{id}"))
            .track_focus(&self.module_input_focus)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.module_focused_input = Some(click_input_id.clone());
                let text = this.module_inputs.entry(click_input_id.clone())
                    .or_insert_with(|| initial_value.clone());
                this.module_input_selection.entry(click_input_id.clone())
                    .or_insert_with(|| InputSelection::collapsed(text.len()));
                window.focus(&this.module_input_focus, cx);
                cx.notify();
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                if this.module_focused_input.as_deref() != Some(key_input_id.as_str()) {
                    return;
                }

                let value = this.module_inputs.get(&key_input_id).cloned().unwrap_or_default();
                let mut selection = this.module_input_selection.get(&key_input_id).copied()
                    .unwrap_or_else(|| InputSelection::collapsed(value.len()));
                let selected = selection.range();
                let key = event.keystroke.key.as_str().to_ascii_lowercase();
                let modifiers = &event.keystroke.modifiers;
                let command = modifiers.control || modifiers.platform;
                let mut updated_value: Option<String> = None;

                if command && key == "a" {
                    selection = InputSelection { anchor: 0, cursor: value.len() };
                } else if command && key == "c" {
                    if !selected.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(value[selected].to_owned()));
                    }
                } else if command && key == "x" {
                    if !selected.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(value[selected.clone()].to_owned()));
                        let (updated, next) = replace_input_range(&value, selected, "");
                        updated_value = Some(updated);
                        selection = next;
                    }
                } else if command && key == "v" {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let text = text.replace('\r', " ").replace('\n', " ");
                        let (updated, next) = replace_input_range(&value, selected, &text);
                        updated_value = Some(updated);
                        selection = next;
                    }
                } else if key == "left" {
                    if !modifiers.shift && !selection.is_empty() {
                        selection = InputSelection::collapsed(selected.start);
                    } else {
                        let cursor = previous_char_boundary(&value, selection.cursor);
                        if modifiers.shift {
                            selection.cursor = cursor;
                        } else {
                            selection = InputSelection::collapsed(cursor);
                        }
                    }
                } else if key == "right" {
                    if !modifiers.shift && !selection.is_empty() {
                        selection = InputSelection::collapsed(selected.end);
                    } else {
                        let cursor = next_char_boundary(&value, selection.cursor);
                        if modifiers.shift {
                            selection.cursor = cursor;
                        } else {
                            selection = InputSelection::collapsed(cursor);
                        }
                    }
                } else if key == "home" {
                    if modifiers.shift {
                        selection.cursor = 0;
                    } else {
                        selection = InputSelection::collapsed(0);
                    }
                } else if key == "end" {
                    if modifiers.shift {
                        selection.cursor = value.len();
                    } else {
                        selection = InputSelection::collapsed(value.len());
                    }
                } else if key == "backspace" {
                    let range = if selected.is_empty() {
                        previous_char_boundary(&value, selection.cursor)..selection.cursor
                    } else {
                        selected
                    };
                    if !range.is_empty() {
                        let (updated, next) = replace_input_range(&value, range, "");
                        updated_value = Some(updated);
                        selection = next;
                    }
                } else if key == "delete" {
                    let range = if selected.is_empty() {
                        selection.cursor..next_char_boundary(&value, selection.cursor)
                    } else {
                        selected
                    };
                    if !range.is_empty() {
                        let (updated, next) = replace_input_range(&value, range, "");
                        updated_value = Some(updated);
                        selection = next;
                    }
                } else if !command && !modifiers.alt {
                    let typed = if key == "space" {
                        Some(" ".to_owned())
                    } else {
                        event.keystroke.key_char.as_ref().map(|typed| typed.to_string())
                    };
                    if let Some(typed) = typed.filter(|typed| !typed.is_empty() && !typed.chars().any(char::is_control)) {
                        let (updated, next) = replace_input_range(&value, selected, &typed);
                        updated_value = Some(updated);
                        selection = next;
                    }
                }

                if let Some(updated) = updated_value {
                    this.module_inputs.insert(key_input_id.clone(), updated);
                }
                this.module_input_selection.insert(key_input_id.clone(), selection);
                cx.notify();
            }))
            .w_full()
            .min_h(px(38.))
            .px_3()
            .py_2()
            .rounded_md()
            .bg(rgb(COLOR_SURFACE_SUBTLE))
            .border_1()
            .border_color(rgb(if self.module_focused_input.as_deref() == Some(id) {
                COLOR_ACCENT_BORDER
            } else {
                COLOR_BORDER
            }))
            .flex()
            .items_center()
            .text_sm();

        if is_empty {
            return field
                .text_color(rgb(COLOR_TEXT_QUIET))
                .child(placeholder.unwrap_or("Enter a value").to_owned());
        }

        let mut content = field.text_color(rgb(COLOR_TEXT_DEFAULT));
        if !before.is_empty() {
            content = content.child(before);
        }
        if selected.is_empty() {
            if self.module_focused_input.as_deref() == Some(id) {
                content = content.child(
                    div().w(px(1.)).h(px(16.)).bg(rgb(COLOR_ACCENT_TEXT))
                );
            }
        } else {
            content = content.child(
                div().px_1().rounded_xs()
                    .bg(rgb(COLOR_SURFACE_SELECTED))
                    .text_color(rgb(COLOR_TEXT_BRIGHT))
                    .child(selected_text)
            );
        }
        if !after.is_empty() {
            content = content.child(after);
        }
        content
    }

    fn main_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .gap_6()
            .p_8()
            .bg(rgb(COLOR_CANVAS))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .id("sidebar-toggle")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sidebar_collapsed = !this.sidebar_collapsed;
                                        cx.notify();
                                    }))
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(rgb(COLOR_BUTTON_SECONDARY))
                                    .hover(|style| style.bg(rgb(0x343d49)))
                                    .border_1()
                                    .border_color(rgb(COLOR_BUTTON_BORDER))
                                    .text_color(rgb(COLOR_TEXT_SECONDARY))
                                    .text_sm()
                                    .child(if self.sidebar_collapsed { "Expand" } else { "Collapse" }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(div().text_xs().text_color(rgb(COLOR_ACCENT_LABEL)).child(self.active.eyebrow()))
                                    .child(div().text_color(rgb(COLOR_TEXT_PRIMARY)).text_2xl().child(self.active.title())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(rgb(0x191f28))
                                    .border_1()
                                    .border_color(rgb(COLOR_BORDER))
                                    .text_color(rgb(0x9ca7b4))
                                    .text_sm()
                                    .child(self.module_count_label.clone()),
                            )
                            .child(
                                div()
                                    .id("refresh-module-inventory")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_module_inventory();
                                        cx.notify();
                                    }))
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(rgb(COLOR_BUTTON_SECONDARY))
                                    .hover(|style| style.bg(rgb(0x343d49)))
                                    .text_color(rgb(COLOR_TEXT_SECONDARY))
                                    .text_sm()
                                    .child("Refresh"),
                            )
                            .child(
                                div()
                                    .w(px(34.))
                                    .h(px(34.))
                                    .rounded_full()
                                    .bg(rgb(COLOR_AVATAR))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(rgb(COLOR_TEXT_PRIMARY))
                                    .child("F"),
                            ),
                    ),
            )
            .child(self.page_content(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .rounded_md()
                    .bg(rgb(COLOR_SURFACE_SUBTLE))
                    .border_1()
                    .border_color(rgb(COLOR_BORDER_SUBTLE))
                    .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(rgb(COLOR_SUCCESS)))
                    .child(div().text_color(rgb(0xaab4c0)).text_sm().child(self.notice)),
            )
    }
}

impl Render for AuroraShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.show_permission_review
            && !self.decline_focus.is_focused(window)
            && !self.accept_focus.is_focused(window)
        {
            window.focus(&self.decline_focus, cx);
        }

        div()
            .size_full()
            .relative()
            .flex()
            .bg(rgb(COLOR_CANVAS))
            .text_color(rgb(COLOR_TEXT_DEFAULT))
            .child(self.sidebar(cx))
            .child(self.main_panel(cx))
            .when(self.show_permission_review, |root| {
                root.child(self.dialog_overlay(
                    "aurora-dialog-backdrop",
                    self.permission_review(cx),
                    cx,
                ))
            })
    }
}

fn substitute_module_action_tokens(
    value: &mut serde_json::Value,
    inputs: &HashMap<String, String>,
    item: Option<&serde_json::Value>,
    selected_version: Option<&str>,
) {
    if let serde_json::Value::Object(object) = value {
        if object.len() == 1 {
            if let Some(key) = object.get("$input").and_then(serde_json::Value::as_str) {
                *value = serde_json::Value::String(inputs.get(key).cloned().unwrap_or_default());
                return;
            }
            if let Some(field) = object.get("$item").and_then(serde_json::Value::as_str) {
                *value = item.and_then(|row| json_value_at_path(row, field)).cloned()
                    .unwrap_or(serde_json::Value::Null);
                return;
            }
            if object.get("$selected_version").is_some() {
                *value = selected_version.map(|version| serde_json::Value::String(version.to_owned()))
                    .unwrap_or(serde_json::Value::Null);
                return;
            }
        }
        for child in object.values_mut() {
            substitute_module_action_tokens(child, inputs, item, selected_version);
        }
    } else if let serde_json::Value::Array(values) = value {
        for child in values {
            substitute_module_action_tokens(child, inputs, item, selected_version);
        }
    }
}

fn find_module_refresh_action(
    screens: &[ferrum_launcher::module_system::protocol::UiScreen],
    key: &str,
) -> Option<ferrum_launcher::module_system::protocol::UiAction> {
    use ferrum_launcher::module_system::protocol::UiNode;
    fn search(nodes: &[UiNode], key: &str) -> Option<ferrum_launcher::module_system::protocol::UiAction> {
        for node in nodes {
            match node {
                UiNode::DataList { key: list_key, refresh_action: Some(action), .. } if list_key == key => {
                    return Some(action.clone());
                }
                UiNode::Group { children, .. } | UiNode::Dialog { children, .. } => {
                    if let Some(action) = search(children, key) { return Some(action); }
                }
                _ => {}
            }
        }
        None
    }
    screens.iter().find_map(|screen| search(&screen.nodes, key))
}

fn json_value_at_path<'a>(value: &'a serde_json::Value, path: &str) -> Option<&'a serde_json::Value> {
    if path.starts_with('/') {
        return value.pointer(path);
    }
    path.split('.').filter(|part| !part.is_empty()).try_fold(value, |current, part| {
        current.get(part).or_else(|| part.parse::<usize>().ok().and_then(|index| current.get(index)))
    })
}

fn json_value_display(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Bool(value) => if *value { "Yes".to_owned() } else { "No".to_owned() },
        serde_json::Value::Null => "—".to_owned(),
        serde_json::Value::Array(values) => values.iter().map(json_value_display).collect::<Vec<_>>().join(", "),
        serde_json::Value::Object(_) => serde_json::to_string(value).unwrap_or_else(|_| "Details unavailable".to_owned()),
        _ => value.to_string(),
    }
}

fn json_field_display(value: &serde_json::Value, field: &str) -> String {
    json_value_at_path(value, field).map(json_value_display).unwrap_or_else(|| "—".to_owned())
}

fn module_task_outcome(method: &str) -> Option<&'static str> {
    match method {
        "minecraft.instances.install.modrinth"
        | "minecraft.instances.install.curseforge"
        | "minecraft.instances.install.mrpack"
        | "minecraft.instances.install.curseforge_archive"
        | "minecraft.instances.install.vanilla"
        | "minecraft.instances.native.content.install"
        | "mass_effect.lmp.install.execute"
        | "mass_effect.lmp.package.import"
        | "mass_effect.me3tweaks.manager.install" => Some("installed"),
        "minecraft.instances.native.modpack.update.apply"
        | "minecraft.instances.native.content.update"
        | "mass_effect.lmp.update.delta.apply"
        | "mass_effect.lmp.update.full.apply"
        | "mass_effect.update.classic.apply"
        | "mass_effect.milanlauncher.update.apply"
        | "mass_effect.milanhost.update.apply" => Some("updated"),
        _ => None,
    }
}

fn summarize_minecraft_progress(value: &serde_json::Value) -> String {
    let stage = value.get("stage").and_then(serde_json::Value::as_str)
        .unwrap_or("Working").to_owned();
    let current_file = value.get("current_file").and_then(serde_json::Value::as_str);
    let bytes_received = value.get("bytes_received").and_then(serde_json::Value::as_u64);
    let bytes_total = value.get("bytes_total").and_then(serde_json::Value::as_u64);
    if let (Some(done), Some(total)) = (bytes_received, bytes_total) {
        let format_bytes = |bytes: u64| {
            if bytes >= 1024 * 1024 {
                format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
            } else if bytes >= 1024 {
                format!("{:.0} KiB", bytes as f64 / 1024.0)
            } else {
                format!("{bytes} B")
            }
        };
        let suffix = current_file.map(|file| format!(" · {file}")).unwrap_or_default();
        return format!("{stage} · {} / {}{suffix}", format_bytes(done), format_bytes(total));
    }
    let completed = value.get("completed_files").and_then(serde_json::Value::as_u64);
    let total = value.get("total_files").and_then(serde_json::Value::as_u64);
    if let (Some(done), Some(total)) = (completed, total) {
        let suffix = current_file.map(|file| format!(" · {file}")).unwrap_or_default();
        return format!("{stage} · {done} / {total}{suffix}");
    }
    current_file.map(|file| format!("{stage} · {file}")).unwrap_or(stage)
}

fn summarize_minecraft_result(value: &serde_json::Value) -> String {
    if let Some(message) = value.get("message").and_then(serde_json::Value::as_str) {
        return message.to_owned();
    }
    if let Some(code) = value.get("user_code").and_then(serde_json::Value::as_str) {
        let url = value.get("verification_uri").and_then(serde_json::Value::as_str).unwrap_or("the Microsoft sign-in page");
        return format!("Open {url} and enter code {code}.");
    }
    if value.get("signed_in").and_then(serde_json::Value::as_bool) == Some(true) {
        let username = value.get("username").and_then(serde_json::Value::as_str).unwrap_or("Minecraft account");
        return format!("Signed in as {username}.");
    }
    for key in ["results", "instances", "updates", "items"] {
        if let Some(items) = value.get(key).and_then(serde_json::Value::as_array) {
            return format!("{} {key} returned.", items.len());
        }
    }
    if let Some(status) = value.get("status").and_then(serde_json::Value::as_str) {
        return status.replace('_', " ");
    }
    if value.is_null() { "The module returned no details.".to_owned() }
    else { serde_json::to_string_pretty(value).unwrap_or_else(|_| "Operation completed.".to_owned()) }
}

#[allow(unsafe_code)]
pub fn run() {
    // Ferrum's Linux target is Vulkan-only. Set the backend before GPUI
    // initializes WGPU, while the process is still single-threaded.
    #[cfg(target_os = "linux")]
    unsafe {
        std::env::set_var("WGPU_BACKEND", "vulkan");
    }

    // GPUI's foreground executor is not a Tokio executor, but Aurora's UI
    // tasks call Core services that use Tokio (including reqwest, Tokio
    // channels, timers and process/filesystem APIs). Keep a Tokio runtime
    // alive and enter its context on the GUI thread for the lifetime of the
    // GPUI event loop, so those foreground tasks have an active reactor.
    //
    // Do not block_on the GPUI event loop: GPUI must retain control of the
    // thread to process window events and render frames.
    let tokio_runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to start Tokio runtime for Aurora");

    let _tokio_context = tokio_runtime.enter();

    gpui_platform::application().run(|cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_, cx| {
            cx.new(|cx| AuroraShell::new(cx))
        })
        .detach_and_log_err(cx);
    });
}

#[cfg(test)]
mod minecraft_ui_binding_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn substitutes_nested_inputs_item_fields_and_selected_version() {
        let mut params = json!({
            "project": {"slug": {"$item": "slug"}},
            "version": {"$selected_version": true},
            "directory": {"$input": "instance_dir"},
            "nested": [{"$item": "file.id"}]
        });
        let inputs = HashMap::from([("instance_dir".to_owned(), "/games/test".to_owned())]);
        let item = json!({"slug": "example-pack", "file": {"id": 1234}});
        substitute_module_action_tokens(&mut params, &inputs, Some(&item), Some("version-42"));
        assert_eq!(params, json!({
            "project": {"slug": "example-pack"},
            "version": "version-42",
            "directory": "/games/test",
            "nested": [1234]
        }));
    }

    #[test]
    fn missing_action_inputs_do_not_invent_values() {
        let mut params = json!({
            "project": {"$item": "slug"},
            "version": {"$selected_version": true},
            "directory": {"$input": "missing"}
        });
        substitute_module_action_tokens(&mut params, &HashMap::new(), None, None);
        assert_eq!(params, json!({
            "project": null,
            "version": null,
            "directory": ""
        }));
    }

    #[test]
    fn records_install_and_update_operations_for_all_game_modules() {
        assert_eq!(module_task_outcome("minecraft.instances.install.modrinth"), Some("installed"));
        assert_eq!(module_task_outcome("minecraft.instances.install.curseforge"), Some("installed"));
        assert_eq!(module_task_outcome("minecraft.instances.native.modpack.update.apply"), Some("updated"));
        assert_eq!(module_task_outcome("minecraft.instances.native.content.update"), Some("updated"));
        assert_eq!(module_task_outcome("minecraft.instances.native.content.remove"), None);
        assert_eq!(module_task_outcome("mass_effect.lmp.install.execute"), Some("installed"));
        assert_eq!(module_task_outcome("mass_effect.lmp.update.delta.apply"), Some("updated"));
        assert_eq!(module_task_outcome("mass_effect.lmp.update.full.apply"), Some("updated"));
        assert_eq!(module_task_outcome("mass_effect.milanhost.update.apply"), Some("updated"));
        assert_eq!(module_task_outcome("mass_effect.update.chain.check"), None);
    }

    #[test]
    fn text_input_ranges_handle_unicode_boundaries() {
        let value = "Aé🧀B";
        assert_eq!(previous_char_boundary(value, value.len()), 7);
        assert_eq!(next_char_boundary(value, 0), 1);
        assert_eq!(next_char_boundary(value, 1), 3);
        assert_eq!(next_char_boundary(value, 3), 7);
        assert_eq!(next_char_boundary(value, 7), value.len());

        let (updated, selection) = replace_input_range(value, 3..7, "MC");
        assert_eq!(updated, "AéMCB");
        assert_eq!(selection, InputSelection::collapsed(5));
    }

    #[test]
    fn text_input_selection_and_replacement_preserve_unselected_text() {
        let value = "C:/Games/Minecraft";
        let selection = InputSelection { anchor: 3, cursor: 8 };
        assert_eq!(&value[selection.range()], "Games");
        let (updated, caret) = replace_input_range(value, selection.range(), "Aurum");
        assert_eq!(updated, "C:/Aurum/Minecraft");
        assert_eq!(caret, InputSelection::collapsed(8));
    }
}
