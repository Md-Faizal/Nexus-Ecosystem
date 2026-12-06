use eframe::egui;
use egui::{Color32, FontId, Frame, Margin, Rounding, Sense, Stroke, Vec2};

const fn to_color32(c: nexus_theme::Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

// ─── Nexus Obsidian Tokens (Canonical Reference: apps/mobile/DESIGN_LANGUAGE.md) ───
pub const BG_VOID: Color32 = to_color32(nexus_theme::BG_VOID);
pub const BG_RAIL: Color32 = to_color32(nexus_theme::BG_RAIL);
pub const BG_CARD: Color32 = to_color32(nexus_theme::BG_CARD);
pub const BG_TILE: Color32 = to_color32(nexus_theme::BG_TILE);
pub const BG_ROW: Color32 = to_color32(nexus_theme::BG_ROW);
pub const BG_ELEVATED: Color32 = to_color32(nexus_theme::BG_ELEVATED);
pub const BG_SHEET: Color32 = to_color32(nexus_theme::BG_SHEET);

pub const BORDER_SUBTLE: Color32 = to_color32(nexus_theme::BORDER_SUBTLE);
pub const BORDER_STRONG: Color32 = to_color32(nexus_theme::BORDER_STRONG);

pub const TEXT_1: Color32 = to_color32(nexus_theme::TEXT_1);
pub const TEXT_2: Color32 = to_color32(nexus_theme::TEXT_2);
pub const TEXT_3: Color32 = to_color32(nexus_theme::TEXT_3);

// ─── Surgical Semantic Accents + FZ Brand Lime ───
pub const BRAND_LIME: Color32 = to_color32(nexus_theme::BRAND_LIME);
pub const ACCENT_EMERALD: Color32 = to_color32(nexus_theme::ACCENT_EMERALD);
pub const ACCENT_CYAN: Color32 = to_color32(nexus_theme::ACCENT_CYAN);
pub const ACCENT_VIOLET: Color32 = to_color32(nexus_theme::ACCENT_VIOLET);
pub const ACCENT_AMBER: Color32 = to_color32(nexus_theme::ACCENT_AMBER);
pub const ACCENT_CRIMSON: Color32 = to_color32(nexus_theme::ACCENT_CRIMSON);

/// Responsive layout breakpoints computed from available content width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutTier {
    /// < 680px content width: 1-column cards, stacked tiles
    Compact,
    /// 680px .. 1040px content width: 2-column cards, 2x2 tiles
    Medium,
    /// >= 1040px content width: multi-column mission control grids
    Wide,
}

impl LayoutTier {
    pub fn from_width(width: f32) -> Self {
        if width < 680.0 {
            Self::Compact
        } else if width < 1040.0 {
            Self::Medium
        } else {
            Self::Wide
        }
    }

    pub fn is_compact(self) -> bool {
        matches!(self, Self::Compact)
    }
}

/// Renders two side-by-side columns with an exact `left_fraction` split and `gap`,
/// advancing the parent cursor to the taller of the two columns.
pub fn split_columns_weighted<S>(
    ui: &mut egui::Ui,
    state: &mut S,
    left_fraction: f32,
    gap: f32,
    left_fn: impl FnOnce(&mut egui::Ui, &mut S),
    right_fn: impl FnOnce(&mut egui::Ui, &mut S),
) {
    let avail = ui.available_rect_before_wrap();
    let total_w = avail.width().max(200.0);
    let left_w = ((total_w - gap) * left_fraction).max(100.0);
    let right_w = (total_w - gap - left_w).max(100.0);

    let left_rect = egui::Rect::from_min_size(avail.min, Vec2::new(left_w, avail.height().max(2000.0)));
    let right_rect = egui::Rect::from_min_size(
        egui::Pos2::new(avail.min.x + left_w + gap, avail.min.y),
        Vec2::new(right_w, avail.height().max(2000.0)),
    );

    let mut left_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left_rect)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );
    left_fn(&mut left_ui, state);
    let left_used = left_ui.min_rect();

    let mut right_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right_rect)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );
    right_fn(&mut right_ui, state);
    let right_used = right_ui.min_rect();

    let max_bottom = left_used.bottom().max(right_used.bottom());
    let combined = egui::Rect::from_min_max(avail.min, egui::Pos2::new(avail.right(), max_bottom));
    ui.advance_cursor_after_rect(combined);
}

pub fn configure_obsidian_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.dark_mode = true;
    visuals.override_text_color = Some(TEXT_1);
    visuals.panel_fill = BG_VOID;
    visuals.window_fill = BG_SHEET;
    visuals.window_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.window_rounding = Rounding::same(14.0);
    visuals.extreme_bg_color = BG_VOID;
    visuals.faint_bg_color = BG_TILE;

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(56, 189, 248, 42);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_CYAN);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.noninteractive.rounding = Rounding::same(12.0);

    visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 10);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);

    visuals.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 22);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);

    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 34);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, TEXT_1);
    visuals.widgets.active.rounding = Rounding::same(8.0);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    ctx.set_style(style);
}

pub fn card_frame() -> Frame {
    Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .rounding(Rounding::same(14.0))
        .inner_margin(Margin::same(20.0))
}

pub fn tile_frame() -> Frame {
    Frame::none()
        .fill(BG_TILE)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(14.0, 12.0))
}

pub fn row_frame() -> Frame {
    Frame::none()
        .fill(BG_ROW)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(14.0, 10.0))
}

pub fn render_section_header(
    ui: &mut egui::Ui,
    title: &str,
    right_badge: &str,
    badge_color: Color32,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(FontId::monospace(10.5))
                .color(TEXT_2),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(right_badge)
                    .font(FontId::monospace(10.5))
                    .color(badge_color),
            );
        });
    });
    ui.add_space(6.0);
    let (line_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [line_rect.left_center(), line_rect.right_center()],
        Stroke::new(1.0, BORDER_SUBTLE),
    );
    ui.add_space(12.0);
}

pub fn pill_badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 20);
    let stroke = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 70);
    Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .rounding(Rounding::same(20.0))
        .inner_margin(Margin::symmetric(9.0, 3.0))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(text)
                    .font(FontId::monospace(9.5))
                    .color(color),
            );
        });
}

pub fn kbd_badge(ui: &mut egui::Ui, keys: &str) {
    Frame::none()
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 10))
        .stroke(Stroke::new(1.0, BORDER_STRONG))
        .rounding(Rounding::same(5.0))
        .inner_margin(Margin::symmetric(5.0, 1.5))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(keys)
                    .font(FontId::monospace(9.0))
                    .color(TEXT_2),
            );
        });
}

pub fn action_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .font(FontId::proportional(12.0))
                .color(TEXT_1),
        )
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 10))
        .stroke(Stroke::new(1.0, BORDER_STRONG))
        .rounding(Rounding::same(8.0))
        .min_size(Vec2::new(0.0, 30.0)),
    )
}

pub fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .font(FontId::proportional(12.0))
                .strong()
                .color(BG_VOID),
        )
        .fill(TEXT_1)
        .stroke(Stroke::new(1.0, TEXT_1))
        .rounding(Rounding::same(8.0))
        .min_size(Vec2::new(0.0, 30.0)),
    )
}

pub fn accent_button(ui: &mut egui::Ui, label: &str, color: Color32) -> egui::Response {
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 26);
    let stroke = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 95);
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .font(FontId::proportional(11.5))
                .color(color),
        )
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .rounding(Rounding::same(8.0))
        .min_size(Vec2::new(0.0, 28.0)),
    )
}

pub fn render_metric_tile(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    sub: &str,
    accent: Color32,
) {
    tile_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
            ui.painter().circle_filled(dot_rect.center(), 2.8, accent);
            ui.label(
                egui::RichText::new(label)
                    .font(FontId::monospace(9.5))
                    .color(TEXT_3),
            );
        });
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(value)
                .font(FontId::proportional(20.0))
                .strong()
                .color(TEXT_1),
        );
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(sub)
                .font(FontId::monospace(10.0))
                .color(TEXT_2),
        );
    });
}

pub fn render_hairline_bar(
    ui: &mut egui::Ui,
    label: &str,
    right_label: &str,
    pct: f32,
    color: Color32,
) {
    let target = pct.clamp(0.0, 100.0);
    let anim_id = ui.make_persistent_id(("hairline_bar", label));
    let smoothed = ui.ctx().animate_value_with_time(anim_id, target, 0.35);
    let width = ui.available_width().max(80.0);
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(label)
                    .font(FontId::monospace(10.0))
                    .color(TEXT_2),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(right_label)
                        .font(FontId::monospace(10.0))
                        .color(TEXT_1),
                );
            });
        });
        ui.add_space(4.0);
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(width, 5.0), Sense::hover());
        ui.painter()
            .rect_filled(bar_rect, Rounding::same(2.5), Color32::from_rgb(24, 24, 32));
        if smoothed > 0.1 {
            let fill_w = (bar_rect.width() * (smoothed / 100.0)).max(4.0);
            let fill_rect = egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, 5.0));
            // Soft ambient bloom underneath
            let glow_rect = fill_rect.expand2(Vec2::new(1.0, 2.0));
            ui.painter().rect_filled(
                glow_rect,
                Rounding::same(3.5),
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36),
            );
            ui.painter()
                .rect_filled(fill_rect, Rounding::same(2.5), color);
        }
    });
}

pub fn render_toggle_row(ui: &mut egui::Ui, title: &str, subtitle: &str, value: &mut bool) {
    row_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .font(FontId::proportional(12.5))
                        .strong()
                        .color(TEXT_1),
                );
                ui.label(
                    egui::RichText::new(subtitle)
                        .font(FontId::proportional(11.0))
                        .color(TEXT_2),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
                if resp.clicked() {
                    *value = !*value;
                }
                let bg = if *value {
                    ACCENT_EMERALD
                } else {
                    Color32::from_rgb(38, 38, 46)
                };
                ui.painter().rect_filled(rect, Rounding::same(11.0), bg);
                let knob_x = if *value {
                    rect.right() - 11.0
                } else {
                    rect.left() + 11.0
                };
                ui.painter().circle_filled(
                    egui::Pos2::new(knob_x, rect.center().y),
                    8.0,
                    TEXT_1,
                );
            });
        });
    });
}

pub fn truncate_label(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub fn open_url_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

