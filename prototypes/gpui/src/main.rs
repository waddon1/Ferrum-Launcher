use gpui::{
    div, prelude::*, px, rgb, rgba, App, AnimationExt as _, Context, IntoElement, Render,
    FocusHandle, KeyDownEvent, SpringAnimation, SpringConfig, Window, WindowOptions,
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Destination {
    Library,
    Discover,
    Downloads,
    Minecraft,
    MassEffect,
    Settings,
}

impl Destination {
    fn title(self) -> &'static str {
        match self {
            Self::Library => "Your games",
            Self::Discover => "Discover",
            Self::Downloads => "Downloads",
            Self::Minecraft => "Minecraft",
            Self::MassEffect => "Mass Effect",
            Self::Settings => "Settings",
        }
    }

    fn eyebrow(self) -> &'static str {
        match self {
            Self::Library => "LIBRARY",
            Self::Discover => "MODDING CATALOGUE",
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
    install_progress_done: u64,
    install_progress_total: u64,
    install_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    download_history: Vec<ferrum_launcher::DownloadTaskRecord>,
    download_history_error: Option<String>,
    settings: ferrum_launcher::settings::Settings,
    settings_notice: Option<String>,
    minecraft_instances: Vec<ferrum_launcher::module_system::minecraft_client::TheseusModpackInstance>,
    minecraft_loading: bool,
    minecraft_launching: Option<String>,
    minecraft_status: Option<String>,
    mass_effect_screens: Vec<String>,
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
            format!("{} modules installed", installed_modules.len())
        } else {
            module_count_label
        };
        let (download_history, download_history_error) = match ferrum_launcher::download_task_history() {
            Ok(records) => (records, None),
            Err(error) => (Vec::new(), Some(format!("{error:#}"))),
        };
        Self {
            active: Destination::Library,
            notice: "Your installed game modules are ready.",
            sidebar_collapsed: false,
            focused_nav: 0,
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
            install_progress_done: 0,
            install_progress_total: 0,
            install_cancel: None,
            download_history,
            download_history_error,
            settings: ferrum_launcher::load_settings(),
            settings_notice: None,
            minecraft_instances: Vec::new(),
            minecraft_loading: false,
            minecraft_launching: None,
            minecraft_status: None,
            mass_effect_screens: Vec::new(),
            mass_effect_loading: false,
            mass_effect_status: None,
        }
    }
}

impl AuroraShell {
    fn refresh_mass_effect_module(&mut self, cx: &mut Context<Self>) {
        if self.mass_effect_loading {
            return;
        }
        self.mass_effect_loading = true;
        self.mass_effect_status = Some("Connecting to the installed Mass Effect module…".to_owned());
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = ferrum_launcher::mass_effect_ui_screens().await;
            let _ = this.update(cx, |this, cx| {
                this.mass_effect_loading = false;
                match result {
                    Ok(screens) => {
                        this.mass_effect_screens = screens;
                        this.mass_effect_status = Some(format!(
                            "Module protocol connected. {} workspace screens reported.",
                            this.mass_effect_screens.len()
                        ));
                    }
                    Err(error) => {
                        this.mass_effect_screens.clear();
                        this.mass_effect_status = Some(format!("Mass Effect module unavailable: {error:#}"));
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn refresh_minecraft_instances(&mut self, cx: &mut Context<Self>) {
        if self.minecraft_loading {
            return;
        }
        self.minecraft_loading = true;
        self.minecraft_status = Some("Reading installed Modrinth modpacks through Theseus…".to_owned());
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = ferrum_launcher::theseus_modpack_instances().await;
            let _ = this.update(cx, |this, cx| {
                this.minecraft_loading = false;
                match result {
                    Ok(Some(instances)) => {
                        this.minecraft_instances = instances;
                        this.minecraft_status = if this.minecraft_instances.is_empty() {
                            Some("Theseus is connected, but no Modrinth-linked modpack instances are installed.".to_owned())
                        } else {
                            None
                        };
                    }
                    Ok(None) => {
                        this.minecraft_instances.clear();
                        this.minecraft_status = Some("Minecraft module is not installed or its required read permission has not been approved.".to_owned());
                    }
                    Err(error) => {
                        this.minecraft_instances.clear();
                        this.minecraft_status = Some(format!("Could not read Minecraft instances: {error:#}"));
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn launch_minecraft_instance(&mut self, instance_id: String, cx: &mut Context<Self>) {
        if self.minecraft_launching.is_some() {
            return;
        }
        self.minecraft_launching = Some(instance_id.clone());
        self.minecraft_status = Some(format!("Sending launch request for {instance_id} to Theseus…"));
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = ferrum_launcher::launch_theseus_instance(&instance_id).await;
            let _ = this.update(cx, |this, cx| {
                this.minecraft_launching = None;
                match result {
                    Ok(Some(_)) => {
                        this.minecraft_status = Some("Theseus accepted the launch request.".to_owned());
                    }
                    Ok(None) => {
                        this.minecraft_status = Some("Launch unavailable: approve the Minecraft module's required account, network and data permissions, then retry.".to_owned());
                    }
                    Err(error) => {
                        this.minecraft_status = Some(format!("Could not launch the modpack: {error:#}"));
                    }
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
                self.module_count_label = format!("{} modules installed", modules.len());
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

    fn navigate_to(&mut self, destination: Destination) {
        self.active = destination;
        self.notice = match destination {
            Destination::Library => "Showing your installed game modules.",
            Destination::Discover => "Browse supported games and modding services.",
            Destination::Downloads => "Your installation and update activity.",
            Destination::Minecraft => "Minecraft module selected.",
            Destination::MassEffect => "Mass Effect module selected.",
            Destination::Settings => "Ferrum preferences.",
        };
    }

    fn nav_item(
        &self,
        label: &'static str,
        icon: &'static str,
        destination: Destination,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.active == destination;
        let destination_index = match destination {
            Destination::Library => 0,
            Destination::Discover => 1,
            Destination::Downloads => 2,
            Destination::Minecraft => 3,
            Destination::MassEffect => 4,
            Destination::Settings => 5,
        };

        div()
            .id(label)
            .track_focus(&cx.focus_handle())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.focused_nav = destination_index;
                this.navigate_to(destination);
                match destination {
                    Destination::Discover => this.refresh_catalogue(cx),
                    Destination::Minecraft => this.refresh_minecraft_instances(cx),
                    Destination::MassEffect => this.refresh_mass_effect_module(cx),
                    _ => cx.notify(),
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let next = match event.keystroke.key.as_str() {
                    "up" => Some((destination_index + 5) % 6),
                    "down" => Some((destination_index + 1) % 6),
                    "home" => Some(0),
                    "end" => Some(5),
                    "enter" | "space" => Some(destination_index),
                    _ => None,
                };
                if let Some(index) = next {
                    let target = match index {
                        0 => Destination::Library,
                        1 => Destination::Discover,
                        2 => Destination::Downloads,
                        3 => Destination::Minecraft,
                        4 => Destination::MassEffect,
                        _ => Destination::Settings,
                    };
                    this.focused_nav = index;
                    this.navigate_to(target);
                    match target {
                        Destination::Discover => this.refresh_catalogue(cx),
                        Destination::Minecraft => this.refresh_minecraft_instances(cx),
                        Destination::MassEffect => this.refresh_mass_effect_module(cx),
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
                    .child(self.nav_item("Discover", "⌕", Destination::Discover, cx))
                    .child(self.nav_item("Downloads", "↓", Destination::Downloads, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .px_3()
                            .text_xs()
                            .text_color(rgb(COLOR_TEXT_LABEL_DIM))
                            .child(if self.sidebar_collapsed { "" } else { "YOUR MODULES" }),
                    )
                    .child(self.nav_item("Minecraft", "◇", Destination::Minecraft, cx))
                    .child(self.nav_item("Mass Effect", "✦", Destination::MassEffect, cx)),
            )
            .child(div().flex_1())
            .child(self.nav_item("Settings", "⚙", Destination::Settings, cx))
            .child(
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(rgb(COLOR_TEXT_QUIET))
                    .child(if self.sidebar_collapsed { "AURORA 2.0" } else { "AURORA 2.0  ·  PREVIEW" }),
            )
    }

    fn game_card(
        &self,
        name: &'static str,
        subtitle: &'static str,
        category: &'static str,
        monogram: &'static str,
        art: u32,
        destination: Destination,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.active == destination;

        div()
            .id(name)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active = destination;
                this.notice = match destination {
                    Destination::Minecraft => "Minecraft module selected. Module actions will appear here.",
                    Destination::MassEffect => "Mass Effect module selected. Module actions will appear here.",
                    _ => "Game selected.",
                };
                cx.notify();
            }))
            .flex_1()
            .min_w(px(260.))
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .rounded_lg()
            .bg(if selected { rgb(COLOR_SURFACE_SELECTED) } else { rgb(COLOR_SURFACE) })
            .border_1()
            .border_color(if selected { rgb(COLOR_ACCENT_BORDER) } else { rgb(COLOR_BORDER) })
            .hover(|style| style.bg(rgb(0x252d38)).border_color(rgb(0x596675)))
            .child(
                div()
                    .h(px(142.))
                    .w_full()
                    .rounded_md()
                    .bg(rgb(art))
                    .flex()
                    .items_end()
                    .justify_between()
                    .p_4()
                    .child(
                        div()
                            .text_color(rgb(COLOR_TEXT_BRIGHT))
                            .text_2xl()
                            .child(monogram),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(0x10151d))
                            .text_color(rgb(0xe2e6eb))
                            .text_xs()
                            .child(category),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_color(rgb(0xf1f3f5)).text_lg().child(name))
                            .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_sm().child(subtitle)),
                    )
                    .child(
                        div()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(0x34303a))
                            .text_color(rgb(COLOR_ACCENT_TEXT))
                            .text_sm()
                            .child("Open"),
                    ),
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
                    Destination::Discover => "Browse supported games and modding services.",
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
                        .flex_col()
                        .gap_1()
                        .child(div().text_color(rgb(0xf0f2f5)).text_xl().child("Installed modules"))
                        .child(div().text_color(rgb(0x8792a0)).text_sm().child("Your games, ready when you are.")),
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
                        .children(self.installed_modules.iter().map(|module| {
                            div()
                                .w(px(320.))
                                .rounded_lg()
                                .bg(rgb(COLOR_SURFACE))
                                .border_1()
                                .border_color(rgb(COLOR_BORDER))
                                .p_5()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child(module.name.clone()))
                                .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_sm().child(module.description.clone()))
                                .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child(format!("{} · v{}", module.id, module.version)))
                        })),
                ),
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
                                .p_5()
                                .flex()
                                .flex_col()
                                .gap_2()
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
                let progress_label = if self.install_progress_total > 0 {
                    format!(
                        "Downloaded {:.1} MiB of {:.1} MiB",
                        self.install_progress_done as f64 / 1_048_576.0,
                        self.install_progress_total as f64 / 1_048_576.0,
                    )
                } else {
                    format!("Downloaded {:.1} MiB", self.install_progress_done as f64 / 1_048_576.0)
                };
                let phase_label = if self.install_progress_total > 0
                    && self.install_progress_done >= self.install_progress_total
                {
                    "Package downloaded · verifying and extracting"
                } else {
                    "Downloading and verifying module package"
                };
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
                            .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Live package transfer progress for module installations.")),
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
                                .when(self.install_progress_total == 0 || self.install_progress_done < self.install_progress_total, |card| {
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
                                    "cancelled" => "Cancelled",
                                    "failed" => "Failed",
                                    _ => "Unknown",
                                };
                                let outcome_color = match task.outcome.as_str() {
                                    "installed" => COLOR_SUCCESS,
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
                            .child(div().text_color(rgb(0x8792a0)).text_sm().child("Module installation activity will appear here.")),
                    )
                })
            },
            Destination::Minecraft => div()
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
                        .child(div().text_xs().text_color(rgb(COLOR_ACCENT_TEXT)).child("MINECRAFT MODULE"))
                        .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_2xl().child("Modrinth modpacks and instances"))
                        .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Instance inventory is queried through the installed Minecraft module and its host-approved permissions."))
                        .child(
                            div()
                                .id("refresh-minecraft-instances")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_minecraft_instances(cx);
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
                                .child(if self.minecraft_loading { "Loading instances…" } else { "Refresh instances" }),
                        ),
                )
                .when(self.minecraft_status.is_some(), |content| {
                    content.child(
                        div()
                            .rounded_md()
                            .bg(rgb(COLOR_SURFACE_SUBTLE))
                            .border_1()
                            .border_color(rgb(COLOR_BORDER_SUBTLE))
                            .p_4()
                            .text_color(rgb(COLOR_TEXT_SECONDARY))
                            .text_sm()
                            .child(self.minecraft_status.clone().unwrap_or_default()),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .children(self.minecraft_instances.iter().map(|instance| {
                            let loader = instance.loader_version.as_ref()
                                .map(|version| format!("{} {version}", instance.loader))
                                .unwrap_or_else(|| instance.loader.clone());
                            let details = format!("Minecraft {} · {} · {} {}", instance.minecraft_version, loader, instance.pack_name, instance.pack_version);
                            let instance_id = instance.id.clone();
                            let is_launching = self.minecraft_launching.as_deref() == Some(instance.id.as_str());
                            div()
                                .w(px(340.))
                                .rounded_lg()
                                .bg(rgb(COLOR_SURFACE))
                                .border_1()
                                .border_color(rgb(COLOR_BORDER))
                                .p_5()
                                .flex()
                                .flex_col()
                                .gap_3()
                                .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child(instance.name.clone()))
                                .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child(instance.pack_name.clone()))
                                .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_sm().child(details))
                                .when(instance.update_version.is_some(), |card| {
                                    card.child(
                                        div()
                                            .rounded_md()
                                            .bg(rgb(0x282b25))
                                            .px_3()
                                            .py_2()
                                            .text_color(rgb(0xe6b45c))
                                            .text_xs()
                                            .child(format!("Modpack update available · {}", instance.update_version.as_deref().unwrap_or_default())),
                                    )
                                })
                                .when(instance.update_check_failed, |card| {
                                    card.child(
                                        div()
                                            .text_color(rgb(COLOR_TEXT_QUIET))
                                            .text_xs()
                                            .child("Update status could not be checked. Your installed pack is unchanged."),
                                    )
                                })
                                .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child(format!("Theseus instance {}", instance.id)))
                                .child(
                                    div()
                                        .id(format!("launch-minecraft-{}", instance.id))
                                        .on_click(cx.listener(move |this, _, _, cx| this.launch_minecraft_instance(instance_id.clone(), cx)))
                                        .px_4().py_2().rounded_md()
                                        .bg(rgb(COLOR_ACCENT_PRIMARY))
                                        .border_1().border_color(rgb(COLOR_ACCENT_HOVER))
                                        .hover(|style| style.bg(rgb(COLOR_ACCENT_HOVER)))
                                        .text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm()
                                        .child(if is_launching { "Launching…" } else { "Play" })
                                )
                        })),
                ),
            Destination::MassEffect => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(
                    div()
                        .rounded_lg()
                        .bg(rgb(COLOR_SURFACE_SUBTLE))
                        .border_1()
                        .border_color(rgb(COLOR_BORDER_SUBTLE))
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_sm().child("Module connection"))
                        .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child(self.mass_effect_status.clone().unwrap_or_else(|| "Open this workspace to connect to the installed Mass Effect module.".to_owned())))
                        .child(
                            div()
                                .id("refresh-mass-effect-module")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_mass_effect_module(cx);
                                }))
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(rgb(COLOR_BUTTON_SECONDARY))
                                .border_1()
                                .border_color(rgb(COLOR_BUTTON_BORDER))
                                .hover(|style| style.bg(rgb(0x343d49)))
                                .text_color(rgb(COLOR_TEXT_SECONDARY))
                                .text_sm()
                                .child(if self.mass_effect_loading { "Connecting…" } else { "Reconnect module" }),
                        )
                        .children(self.mass_effect_screens.iter().map(|screen| {
                            div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child(screen.clone())
                        })),
                )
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
                        .child(div().text_xs().text_color(rgb(COLOR_ACCENT_TEXT)).child("MASS EFFECT LEGENDARY EDITION"))
                        .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_2xl().child("Legendary Edition Multiplayer"))
                        .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_sm().child("Detect the game installation, manage LMP and update its supporting components independently."))
                        .child(div().flex().items_center().gap_2().mt_2()
                            .child(div().px_2().py_1().rounded_sm().bg(rgb(0x30252c)).text_color(rgb(COLOR_ACCENT_TEXT)).text_xs().child("LINUX · PROTON"))
                            .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child("INSTALLATION STATUS NOT CONNECTED"))),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child("Components"))
                        .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_sm().child("Each component has its own version and update path. Updating one does not imply the others are current."))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_4()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(230.))
                                        .rounded_lg()
                                        .bg(rgb(COLOR_SURFACE))
                                        .border_1()
                                        .border_color(rgb(COLOR_BORDER))
                                        .p_5()
                                        .flex()
                                        .flex_col()
                                        .gap_3()
                                        .child(div().flex().items_center().justify_between()
                                            .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child("LMP"))
                                            .child(div().text_color(rgb(COLOR_ACCENT_TEXT)).text_xs().child("CORE")))
                                        .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_sm().child("Legendary Edition Multiplayer files. Detect an existing installation or choose a game directory."))
                                        .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child("Version · Not detected"))
                                        .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child("LMP installation controls are unavailable until the Mass Effect module RPC is connected."))
                                        .child(div().text_color(rgb(COLOR_TEXT_SECONDARY)).text_xs().child("Manual archive installation available in a future integration.")),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(230.))
                                        .rounded_lg()
                                        .bg(rgb(COLOR_SURFACE))
                                        .border_1()
                                        .border_color(rgb(COLOR_BORDER))
                                        .p_5()
                                        .flex()
                                        .flex_col()
                                        .gap_3()
                                        .child(div().flex().items_center().justify_between()
                                            .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child("MilanHost"))
                                            .child(div().text_color(rgb(COLOR_ACCENT_TEXT)).text_xs().child("HOST")))
                                        .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_sm().child("Independent host component. Check and apply its updates separately from the LMP files."))
                                        .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child("Version · Not detected"))
                                        .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child("MilanHost status will be provided by the Mass Effect module.")),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(230.))
                                        .rounded_lg()
                                        .bg(rgb(COLOR_SURFACE))
                                        .border_1()
                                        .border_color(rgb(COLOR_BORDER))
                                        .p_5()
                                        .flex()
                                        .flex_col()
                                        .gap_3()
                                        .child(div().flex().items_center().justify_between()
                                            .child(div().text_color(rgb(COLOR_TEXT_BRIGHT)).text_lg().child("LMP Launcher"))
                                            .child(div().text_color(rgb(COLOR_ACCENT_TEXT)).text_xs().child("LAUNCHER")))
                                        .child(div().text_color(rgb(COLOR_TEXT_MUTED)).text_sm().child("Track and update the launcher component independently when the installed LMP version requires it."))
                                        .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child("Version · Not detected"))
                                        .child(div().text_color(rgb(COLOR_TEXT_QUIET)).text_xs().child("Launcher status will be provided by the Mass Effect module.")),
                                ),
                        ),
                ),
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

fn main() {
    // Ferrum's Linux target is Vulkan-only. GPUI's Linux WGPU renderer reads
    // WGPU_BACKEND during GPU initialization; set it before creating the
    // application so it cannot silently select the OpenGL backend.
    #[cfg(target_os = "linux")]
    unsafe {
        std::env::set_var("WGPU_BACKEND", "vulkan");
    }

    gpui_platform::application().run(|cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_, cx| {
            cx.new(|cx| AuroraShell::new(cx))
        })
        .detach_and_log_err(cx);
    });
}
