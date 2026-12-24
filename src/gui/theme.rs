//! Colours, the egui theme, and the small reusable widgets.

use crate::settings::Accent;
use eframe::egui::{
    self, Align, Align2, Color32, FontFamily, FontId, Layout, Margin, RichText, Stroke, TextStyle,
};

// ---- palette ---------------------------------------------------------------------------------
pub(super) const BG: Color32 = Color32::from_rgb(0x14, 0x17, 0x1d);
pub(super) const SIDEBAR: Color32 = Color32::from_rgb(0x19, 0x1e, 0x27);
pub(super) const CARD: Color32 = Color32::from_rgb(0x20, 0x26, 0x31);
pub(super) const HOVER: Color32 = Color32::from_rgb(0x2a, 0x33, 0x41);
pub(super) const STROKE: Color32 = Color32::from_rgb(0x36, 0x42, 0x52);
pub(super) const TEXT: Color32 = Color32::from_rgb(0xe8, 0xeb, 0xee);
pub(super) const DIM: Color32 = Color32::from_rgb(0xa4, 0xad, 0xb5);
pub(super) static ACCENT_IDX: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub(super) fn set_accent(a: Accent) {
    let i = Accent::ALL.iter().position(|x| *x == a).unwrap_or(0) as u8;
    ACCENT_IDX.store(i, std::sync::atomic::Ordering::Relaxed);
}

pub(super) fn current_accent() -> Accent {
    Accent::ALL[ACCENT_IDX.load(std::sync::atomic::Ordering::Relaxed) as usize % Accent::ALL.len()]
}

pub(super) fn accent() -> Color32 {
    let [r, g, b] = current_accent().rgb();
    Color32::from_rgb(r, g, b)
}

pub(super) fn accent_dark() -> Color32 {
    let [r, g, b] = current_accent().dark_rgb();
    Color32::from_rgb(r, g, b)
}

/// Readable text colour on top of the accent.
pub(super) fn on_accent() -> Color32 {
    let [r, g, b] = current_accent().text_on_rgb();
    Color32::from_rgb(r, g, b)
}

pub(super) const BLUE: Color32 = Color32::from_rgb(0x6a, 0xa8, 0xe0);
pub(super) const SUCCESS: Color32 = Color32::from_rgb(0x62, 0xc9, 0x91);
pub(super) const DANGER: Color32 = Color32::from_rgb(0xe5, 0x6b, 0x63);
pub(super) const WARN: Color32 = Color32::from_rgb(0xe0, 0xb0, 0x4a);

// ---- theme -----------------------------------------------------------------------------------

pub(super) fn apply_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        let r = egui::CornerRadius::same(10);
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_corner_radius = egui::CornerRadius::same(18);
        v.window_stroke = Stroke::new(1.0, STROKE);
        v.extreme_bg_color = Color32::from_rgb(0x10, 0x13, 0x19);
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = accent();
        v.selection.bg_fill = accent_dark();
        v.selection.stroke = Stroke::new(1.0, accent());
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, STROKE);
        v.widgets.noninteractive.corner_radius = r;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = r;
        }
        v.widgets.inactive.bg_fill = Color32::from_rgb(0x25, 0x2d, 0x39);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x20, 0x27, 0x32);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, STROKE);
        v.widgets.hovered.bg_fill = Color32::from_rgb(0x31, 0x3c, 0x4b);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x2b, 0x35, 0x43);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, accent_dark());
        v.widgets.active.bg_fill = accent_dark();
        v.widgets.active.weak_bg_fill = accent_dark();

        s.spacing.item_spacing = egui::vec2(12.0, 9.0);
        s.spacing.button_padding = egui::vec2(16.0, 8.0);
        s.spacing.interact_size.y = 34.0;
        s.spacing.slider_width = 260.0;
        s.spacing.window_margin = Margin::same(16);
        s.text_styles.insert(
            TextStyle::Heading,
            FontId::new(24.0, FontFamily::Proportional),
        );
        s.text_styles
            .insert(TextStyle::Body, FontId::new(15.0, FontFamily::Proportional));
        s.text_styles.insert(
            TextStyle::Button,
            FontId::new(14.5, FontFamily::Proportional),
        );
        s.text_styles.insert(
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        );
        s.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        );
    });
}

// ---- small widgets ---------------------------------------------------------------------------

pub(super) fn card() -> egui::Frame {
    egui::Frame::NONE
        .fill(CARD)
        .corner_radius(16)
        .inner_margin(Margin::same(18))
        .stroke(Stroke::new(1.0, STROKE))
}

/// Shared frame for modal workflows, matching the Aurora card surfaces while
/// giving dialogs a little more separation from the page behind them.
pub(super) fn dialog_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(CARD)
        .corner_radius(18)
        .inner_margin(Margin::same(20))
        .stroke(Stroke::new(1.0, STROKE))
}

pub(super) fn primary(text: &str) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(text.to_string())
            .strong()
            .color(Color32::WHITE),
    )
    .fill(accent_dark())
    .stroke(Stroke::new(1.0, accent()))
    .corner_radius(10)
    .min_size(egui::vec2(96.0, 36.0))
}

pub(super) fn secondary(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(TEXT))
        .fill(CARD)
        .stroke(Stroke::new(1.0, STROKE))
        .corner_radius(10)
        .min_size(egui::vec2(84.0, 36.0))
}

/// Shared determinate progress indicator for downloads, installs and updates.
pub(super) fn progress_bar(
    ui: &mut egui::Ui,
    fraction: f32,
    label: impl Into<String>,
    width: f32,
) -> egui::Response {
    ui.add(
        egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
            .desired_width(width)
            .fill(accent())
            .text(label),
    )
}

/// Shared busy indicator for operations whose completion percentage is unknown.
pub(super) fn busy_indicator(ui: &mut egui::Ui, label: &str) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(16.0));
        ui.label(dim(label));
    });
}

pub(super) fn accent_outline(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).strong().color(accent()))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, accent()))
        .corner_radius(10)
        .min_size(egui::vec2(84.0, 36.0))
}

pub(super) fn danger(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(DANGER))
}

/// A small rounded tag. It is measured and painted directly, so it is sized to its text in any layout.
pub(super) fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(12.0), color);
    let size = galley.size() + egui::vec2(16.0, 7.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 8.0, color.gamma_multiply(0.16));
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

pub(super) fn dim(text: &str) -> RichText {
    RichText::new(text.to_string()).color(DIM)
}

pub(super) fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text.to_string()).size(17.0).strong());
    ui.add_space(2.0);
}

pub(super) fn page_header(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    right: impl FnOnce(&mut egui::Ui),
) {
    // Wrap header actions instead of allowing them to run underneath the title
    // on narrow/HiDPI displays (notably Steam Deck Gamescope).
    ui.horizontal_wrapped(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title.to_string()).size(26.0).strong());
            ui.label(dim(subtitle));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
    ui.add_space(10.0);
}

pub(super) fn nav_item(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    badge: usize,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 42.0), egui::Sense::click());
    let fill = if selected {
        accent().gamma_multiply(0.13)
    } else if resp.hovered() {
        HOVER
    } else {
        Color32::TRANSPARENT
    };
    let p = ui.painter();
    p.rect_filled(rect, 12.0, fill);
    if selected {
        p.rect_filled(
            egui::Rect::from_min_size(
                rect.left_center() - egui::vec2(0.0, 10.0),
                egui::vec2(3.0, 20.0),
            ),
            2.0,
            accent(),
        );
    }
    p.text(
        rect.left_center() + egui::vec2(18.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(15.0),
        if selected { TEXT } else { DIM },
    );
    if badge > 0 {
        let b = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 20.0, rect.center().y),
            egui::vec2(24.0, 18.0),
        );
        p.rect_filled(b, 9.0, accent());
        p.text(
            b.center(),
            Align2::CENTER_CENTER,
            badge.to_string(),
            FontId::proportional(12.0),
            on_accent(),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Leave room on the right so the scrollbar never sits on top of a card's edge.
pub(super) fn gutter(ui: &mut egui::Ui) {
    ui.set_max_width((ui.available_width() - 14.0).max(120.0));
}

pub(super) fn compact(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1e6)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1e3)
    } else {
        n.to_string()
    }
}

pub(super) fn gb(mb: u32) -> String {
    format!("{:.1} GB", mb as f64 / 1024.0)
}
