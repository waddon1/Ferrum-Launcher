use gpui::{
    div, prelude::*, px, rgb, App, Context, IntoElement, Render, Window, WindowOptions,
};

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

struct FerrumShell {
    active: Destination,
    notice: &'static str,
}

impl Default for FerrumShell {
    fn default() -> Self {
        Self {
            active: Destination::Library,
            notice: "Your installed game modules are ready.",
        }
    }
}

impl FerrumShell {
    fn nav_item(
        &self,
        label: &'static str,
        destination: Destination,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.active == destination;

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
            .child(
                div()
                    .w(px(202.))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(if selected { rgb(0x29212a) } else { rgb(0x15191f) })
                    .text_color(if selected { rgb(0xff777f) } else { rgb(0xa4abb6) })
                    .child(
                        div()
                            .w(px(7.))
                            .h(px(7.))
                            .rounded_full()
                            .bg(if selected { rgb(0xf0525f) } else { rgb(0x515965) }),
                    )
                    .child(label),
            )
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(238.))
            .h_full()
            .flex()
            .flex_col()
            .gap_6()
            .p_4()
            .bg(rgb(0x11151b))
            .border_r_1()
            .border_color(rgb(0x272e38))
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
                            .bg(rgb(0xd94350))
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
                            .child(div().text_color(rgb(0xf2f3f5)).text_lg().child("FERRUM"))
                            .child(
                                div()
                                    .text_color(rgb(0x77818e))
                                    .text_xs()
                                    .child("GAME PLATFORM"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(self.nav_item("Library", Destination::Library, cx))
                    .child(self.nav_item("Discover", Destination::Discover, cx))
                    .child(self.nav_item("Downloads", Destination::Downloads, cx)),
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
                            .text_color(rgb(0x697482))
                            .child("YOUR MODULES"),
                    )
                    .child(self.nav_item("Minecraft", Destination::Minecraft, cx))
                    .child(self.nav_item("Mass Effect", Destination::MassEffect, cx)),
            )
            .child(div().flex_1())
            .child(self.nav_item("Settings", Destination::Settings, cx))
            .child(
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(rgb(0x65707d))
                    .child("FERRUM CORE  ·  UI PREVIEW"),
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
            .w(px(350.))
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .rounded_lg()
            .bg(if selected { rgb(0x20232d) } else { rgb(0x1a2029) })
            .border_1()
            .border_color(if selected { rgb(0xc94c59) } else { rgb(0x303946) })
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
                            .text_color(rgb(0xf5f6f8))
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
                            .child(div().text_color(rgb(0x929daa)).text_sm().child(subtitle)),
                    )
                    .child(
                        div()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(0x34303a))
                            .text_color(rgb(0xff858c))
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
            .bg(if primary { rgb(0xc83f4c) } else { rgb(0x252c36) })
            .border_1()
            .border_color(if primary { rgb(0xe45b67) } else { rgb(0x3a4552) })
            .text_color(rgb(0xf5f6f8))
            .text_sm()
            .child(label)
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
                        .bg(rgb(0x1b2029))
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
                                .child(div().text_xs().text_color(rgb(0xff858c)).child("YOUR LIBRARY"))
                                .child(div().text_color(rgb(0xf5f6f8)).text_2xl().child("Your games. Your mods. Your control."))
                                .child(div().text_color(rgb(0xa2acb8)).text_sm().child("Manage your installed game modules from one place."))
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
                .child(
                    div()
                        .flex()
                        .gap_4()
                        .child(self.game_card(
                            "Minecraft",
                            "Modrinth modpacks and instances",
                            "MODRINTH",
                            "MINECRAFT",
                            0x263a36,
                            Destination::Minecraft,
                            cx,
                        ))
                        .child(self.game_card(
                            "Mass Effect Legendary Edition",
                            "Legendary Edition Multiplayer",
                            "LMP",
                            "MASS EFFECT",
                            0x293344,
                            Destination::MassEffect,
                            cx,
                        )),
                ),
            Destination::Discover => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(
                    div()
                        .rounded_lg()
                        .bg(rgb(0x1b2029))
                        .border_1()
                        .border_color(rgb(0x34303a))
                        .p_6()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_xs().text_color(rgb(0xff858c)).child("MODULE CATALOGUE"))
                        .child(div().text_color(rgb(0xf5f6f8)).text_2xl().child("Discover games and tools"))
                        .child(div().text_color(rgb(0xa2acb8)).text_sm().child("Add a game module to bring its install, update and launch workflows into Ferrum.")),
                )
                .child(
                    div()
                        .flex()
                        .gap_4()
                        .child(self.game_card(
                            "Minecraft",
                            "Modrinth modpacks, instances and updates",
                            "AVAILABLE",
                            "MINECRAFT",
                            0x263a36,
                            Destination::Minecraft,
                            cx,
                        ))
                        .child(self.game_card(
                            "Mass Effect Legendary Edition",
                            "Legendary Edition Multiplayer tools",
                            "AVAILABLE",
                            "MASS EFFECT",
                            0x293344,
                            Destination::MassEffect,
                            cx,
                        )),
                ),
            Destination::Downloads => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(
                    div()
                        .rounded_lg()
                        .bg(rgb(0x1b2029))
                        .border_1()
                        .border_color(rgb(0x34303a))
                        .p_6()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_xs().text_color(rgb(0xff858c)).child("ACTIVITY"))
                        .child(div().text_color(rgb(0xf5f6f8)).text_2xl().child("Downloads and updates"))
                        .child(div().text_color(rgb(0xa2acb8)).text_sm().child("Installation progress and update history will be collected here.")),
                )
                .child(
                    div()
                        .rounded_lg()
                        .bg(rgb(0x151b22))
                        .border_1()
                        .border_color(rgb(0x29313b))
                        .p_6()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .child(div().text_color(rgb(0xe9edf2)).text_lg().child("No active tasks"))
                        .child(div().text_color(rgb(0x8792a0)).text_sm().child("When a module starts an installation or update, its progress will appear here.")),
                ),
            Destination::Minecraft => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(
                    div()
                        .rounded_lg()
                        .bg(rgb(0x1b2029))
                        .border_1()
                        .border_color(rgb(0x34303a))
                        .p_6()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_xs().text_color(rgb(0xff858c)).child("MINECRAFT MODULE"))
                        .child(div().text_color(rgb(0xf5f6f8)).text_2xl().child("Modrinth modpacks and instances"))
                        .child(div().text_color(rgb(0xa2acb8)).text_sm().child("Install modpacks, manage instances, review updates and launch Minecraft from a focused workspace.")),
                )
                .child(
                    div()
                        .flex()
                        .gap_4()
                        .child(
                            div()
                                .flex_1()
                                .rounded_lg()
                                .bg(rgb(0x1a2029))
                                .border_1()
                                .border_color(rgb(0x303946))
                                .p_5()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(div().text_color(rgb(0xf1f3f5)).text_lg().child("Featured modpacks"))
                                .child(div().text_color(rgb(0x929daa)).text_sm().child("Browse curated Modrinth packs and install a pack into your library.")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .rounded_lg()
                                .bg(rgb(0x1a2029))
                                .border_1()
                                .border_color(rgb(0x303946))
                                .p_5()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(div().text_color(rgb(0xf1f3f5)).text_lg().child("Your instances"))
                                .child(div().text_color(rgb(0x929daa)).text_sm().child("Launch, configure, update or remove installed modpacks.")),
                        ),
                ),
            Destination::MassEffect => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(
                    div()
                        .rounded_lg()
                        .bg(rgb(0x1b2029))
                        .border_1()
                        .border_color(rgb(0x34303a))
                        .p_6()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_xs().text_color(rgb(0xff858c)).child("MASS EFFECT LEGENDARY EDITION"))
                        .child(div().text_color(rgb(0xf5f6f8)).text_2xl().child("Legendary Edition Multiplayer"))
                        .child(div().text_color(rgb(0xa2acb8)).text_sm().child("Manage your LMP installation and its supporting components independently.")),
                )
                .child(
                    div()
                        .flex()
                        .gap_4()
                        .child(
                            div()
                                .flex_1()
                                .rounded_lg()
                                .bg(rgb(0x1a2029))
                                .border_1()
                                .border_color(rgb(0x303946))
                                .p_5()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(div().text_color(rgb(0xf1f3f5)).text_lg().child("LMP"))
                                .child(div().text_color(rgb(0x929daa)).text_sm().child("Install, detect and update the multiplayer files.")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .rounded_lg()
                                .bg(rgb(0x1a2029))
                                .border_1()
                                .border_color(rgb(0x303946))
                                .p_5()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(div().text_color(rgb(0xf1f3f5)).text_lg().child("MilanHost"))
                                .child(div().text_color(rgb(0x929daa)).text_sm().child("Check and update the host component separately.")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .rounded_lg()
                                .bg(rgb(0x1a2029))
                                .border_1()
                                .border_color(rgb(0x303946))
                                .p_5()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(div().text_color(rgb(0xf1f3f5)).text_lg().child("LMP Launcher"))
                                .child(div().text_color(rgb(0x929daa)).text_sm().child("Manage the launcher component when required.")),
                        ),
                ),
            Destination::Settings => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(
                    div()
                        .rounded_lg()
                        .bg(rgb(0x1b2029))
                        .border_1()
                        .border_color(rgb(0x34303a))
                        .p_6()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_xs().text_color(rgb(0xff858c)).child("PREFERENCES"))
                        .child(div().text_color(rgb(0xf5f6f8)).text_2xl().child("Ferrum settings"))
                        .child(div().text_color(rgb(0xa2acb8)).text_sm().child("Application-wide preferences, module configuration and storage locations.")),
                )
                .child(
                    div()
                        .rounded_lg()
                        .bg(rgb(0x1a2029))
                        .border_1()
                        .border_color(rgb(0x303946))
                        .p_5()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(div().text_color(rgb(0xf1f3f5)).text_lg().child("Application"))
                        .child(div().text_color(rgb(0x929daa)).text_sm().child("Appearance  ·  Dark"))
                        .child(div().text_color(rgb(0x929daa)).text_sm().child("Updates  ·  Check manually"))
                        .child(div().text_color(rgb(0x929daa)).text_sm().child("Diagnostics  ·  Local logs only")),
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
            .bg(rgb(0x0d1117))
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
                            .child(div().text_xs().text_color(rgb(0xe16a73)).child(self.active.eyebrow()))
                            .child(div().text_color(rgb(0xf2f4f7)).text_2xl().child(self.active.title())),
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
                                    .border_color(rgb(0x303946))
                                    .text_color(rgb(0x9ca7b4))
                                    .text_sm()
                                    .child("2 modules installed"),
                            )
                            .child(
                                div()
                                    .w(px(34.))
                                    .h(px(34.))
                                    .rounded_full()
                                    .bg(rgb(0x343b47))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(rgb(0xf2f4f7))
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
                    .bg(rgb(0x151b22))
                    .border_1()
                    .border_color(rgb(0x29313b))
                    .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(rgb(0x66bd8a)))
                    .child(div().text_color(rgb(0xaab4c0)).text_sm().child(self.notice)),
            )
    }
}

impl Render for FerrumShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .bg(rgb(0x0d1117))
            .text_color(rgb(0xe9edf2))
            .child(self.sidebar(cx))
            .child(self.main_panel(cx))
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_, cx| {
            cx.new(|_| FerrumShell::default())
        })
        .detach_and_log_err(cx);
    });
}
