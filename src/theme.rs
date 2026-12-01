use egui::{Color32, CornerRadius, Stroke, Visuals};

use crate::config::{ThemeMode, detect_system_dark_mode};

pub const TOOLBAR_HEIGHT: f32 = 50.0;
pub const TAB_BAR_HEIGHT: f32 = 29.0;
pub const RADIUS: u8 = 6;

// Exact computed palette values extracted from GitHub Desktop 3.6.11 renderer.css.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub background: Color32,
    pub box_bg: Color32,
    pub box_alt_bg: Color32,
    pub border: Color32,
    pub border_contrast: Color32,
    pub hover_bg: Color32,
    pub selected_bg: Color32,
    pub selected_active_bg: Color32,
    pub selected_active_text: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub toolbar_bg: Color32,
    pub toolbar_border: Color32,
    pub toolbar_text: Color32,
    pub toolbar_text_secondary: Color32,
    pub toolbar_hover_bg: Color32,
    pub toolbar_active_bg: Color32,
    pub toolbar_badge_bg: Color32,
    pub tab_active_border: Color32,
    pub tab_bg: Color32,
    pub tab_hover_bg: Color32,
    pub tab_count_bg: Color32,
    pub tab_count_text: Color32,
    pub button_bg: Color32,
    pub button_text: Color32,
    pub secondary_btn_bg: Color32,
    pub secondary_btn_hover_bg: Color32,
    pub secondary_btn_text: Color32,
    pub color_new: Color32,
    pub color_deleted: Color32,
    pub color_modified: Color32,
    pub color_renamed: Color32,
    pub color_conflicted: Color32,
    pub diff_text: Color32,
    pub diff_gutter_bg: Color32,
    pub diff_gutter_border: Color32,
    pub diff_lineno: Color32,
    pub diff_hunk_bg: Color32,
    pub diff_hunk_gutter_bg: Color32,
    pub diff_hunk_text: Color32,
    pub diff_add_bg: Color32,
    pub diff_add_gutter_bg: Color32,
    pub diff_add_inner_bg: Color32,
    pub diff_del_bg: Color32,
    pub diff_del_gutter_bg: Color32,
    pub diff_del_inner_bg: Color32,
    pub diff_empty_bg: Color32,
    pub focus: Color32,
    pub error_text: Color32,
    pub error_bg: Color32,
    pub success_text: Color32,
    pub overlay_scrim: Color32,
}

impl Palette {
    pub fn resolve(mode: ThemeMode) -> Self {
        let dark = match mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => detect_system_dark_mode(),
        };
        if dark { Self::dark() } else { Self::light() }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            background: hex(0xffffff),
            box_bg: hex(0xffffff),
            box_alt_bg: hex(0xf6f8fa),
            border: hex(0xe1e4e8),
            border_contrast: hex(0x879099),
            hover_bg: hex(0xf6f8fa),
            selected_bg: hex(0xebeef1),
            selected_active_bg: hex(0x0366d6),
            selected_active_text: hex(0xffffff),
            text: hex(0x24292e),
            // #586069 ensures >= 5.9:1 on both #ffffff and #f6f8fa surfaces.
            text_secondary: hex(0x586069),
            toolbar_bg: hex(0x24292e),
            toolbar_border: hex(0x1b1f23),
            toolbar_text: hex(0xffffff),
            toolbar_text_secondary: hex(0xd1d5da),
            toolbar_hover_bg: hex(0x2f363d),
            toolbar_active_bg: hex(0xffffff),
            toolbar_badge_bg: hex(0x586069),
            tab_active_border: hex(0x0366d6),
            tab_bg: hex(0xffffff),
            tab_hover_bg: hex(0xf6f8fa),
            tab_count_bg: hex(0xe1e4e8),
            tab_count_text: hex(0x24292e),
            button_bg: hex(0x0366d6),
            button_text: hex(0xffffff),
            secondary_btn_bg: hex(0xf6f8fa),
            secondary_btn_hover_bg: hex(0xebeef1),
            secondary_btn_text: hex(0x24292e),
            color_new: hex(0x22863a),
            color_deleted: hex(0xcb2431),
            color_modified: hex(0xaa8507),
            color_renamed: hex(0x0366d6),
            color_conflicted: hex(0xc24e00),
            diff_text: hex(0x24292e),
            diff_gutter_bg: hex(0xffffff),
            diff_gutter_border: hex(0xe1e4e8),
            diff_lineno: hex(0x586069),
            diff_hunk_bg: hex(0xf1f8ff),
            diff_hunk_gutter_bg: hex(0xdbedff),
            diff_hunk_text: hex(0x586069),
            diff_add_bg: hex(0xe6ffed),
            diff_add_gutter_bg: hex(0xcdffd8),
            diff_add_inner_bg: hex(0xacf2bd),
            diff_del_bg: hex(0xffeef0),
            diff_del_gutter_bg: hex(0xffdce0),
            diff_del_inner_bg: hex(0xfdb8c0),
            diff_empty_bg: hex(0xfafbfc),
            focus: hex(0x0366d6),
            error_text: hex(0x9e1c23),
            error_bg: hex(0xffeef0),
            success_text: hex(0x165c26),
            overlay_scrim: Color32::from_rgba_unmultiplied(0, 0, 0, 105),
        }
    }

    pub fn dark() -> Self {
        Self {
            is_dark: true,
            background: hex(0x24292e),
            box_bg: hex(0x1d2125),
            box_alt_bg: hex(0x2b3137),
            border: hex(0x141414),
            border_contrast: hex(0x717b85),
            hover_bg: hex(0x2f363d),
            selected_bg: hex(0x444d56),
            selected_active_bg: hex(0x0366d6),
            selected_active_text: hex(0xffffff),
            text: hex(0xf6f8fa),
            text_secondary: hex(0x959da5),
            toolbar_bg: hex(0x1d2125),
            toolbar_border: hex(0x141414),
            toolbar_text: hex(0xf6f8fa),
            toolbar_text_secondary: hex(0x959da5),
            toolbar_hover_bg: hex(0x2f363d),
            toolbar_active_bg: hex(0x24292e),
            toolbar_badge_bg: hex(0x444d56),
            tab_active_border: hex(0x0366d6),
            tab_bg: hex(0x1d2125),
            tab_hover_bg: hex(0x2f363d),
            tab_count_bg: hex(0x444d56),
            tab_count_text: hex(0xf6f8fa),
            button_bg: hex(0x0366d6),
            button_text: hex(0xffffff),
            secondary_btn_bg: hex(0x2f363d),
            secondary_btn_hover_bg: hex(0x3b434b),
            secondary_btn_text: hex(0xf6f8fa),
            color_new: hex(0x28a745),
            color_deleted: hex(0xd73a49),
            color_modified: hex(0xdbab09),
            color_renamed: hex(0x2e8fff),
            color_conflicted: hex(0xf66a0a),
            diff_text: hex(0xf6f8fa),
            diff_gutter_bg: hex(0x1d2125),
            diff_gutter_border: hex(0x2f363d),
            diff_lineno: hex(0x959da5),
            diff_hunk_bg: hex(0x1d2125),
            diff_hunk_gutter_bg: hex(0x171a1d),
            diff_hunk_text: hex(0x959da5),
            diff_add_bg: hex(0x113a1b),
            diff_add_gutter_bg: hex(0x0b2611),
            diff_add_inner_bg: hex(0x22863a),
            diff_del_bg: hex(0x450c0f),
            diff_del_gutter_bg: hex(0x2f090a),
            diff_del_inner_bg: hex(0xb31d28),
            diff_empty_bg: hex(0x22262b),
            focus: hex(0x2e8fff),
            error_text: hex(0xf97583),
            error_bg: hex(0x3a1418),
            success_text: hex(0x3fb950),
            overlay_scrim: Color32::from_rgba_unmultiplied(0, 0, 0, 140),
        }
    }

    pub fn apply_to_ctx(&self, ctx: &egui::Context) {
        let mut visuals = if self.is_dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };

        visuals.override_text_color = Some(self.text);
        visuals.panel_fill = self.background;
        visuals.window_fill = self.box_bg;
        visuals.extreme_bg_color = self.box_bg;
        visuals.faint_bg_color = self.box_alt_bg;
        visuals.window_stroke = Stroke::new(1.0_f32, self.border);
        visuals.window_corner_radius = CornerRadius::same(RADIUS);

        visuals.selection.bg_fill = self.selected_active_bg;
        visuals.selection.stroke = Stroke::new(1.5_f32, self.focus);

        visuals.widgets.noninteractive.bg_fill = self.box_bg;
        visuals.widgets.noninteractive.weak_bg_fill = self.box_alt_bg;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS);

        visuals.widgets.inactive.bg_fill = self.secondary_btn_bg;
        visuals.widgets.inactive.weak_bg_fill = self.secondary_btn_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.border_contrast);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.secondary_btn_text);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS);

        visuals.widgets.hovered.bg_fill = self.secondary_btn_hover_bg;
        visuals.widgets.hovered.weak_bg_fill = self.secondary_btn_hover_bg;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.focus);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS);

        visuals.widgets.active.bg_fill = self.selected_bg;
        visuals.widgets.active.weak_bg_fill = self.selected_bg;
        visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, self.focus);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.text);
        visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS);

        visuals.widgets.open.bg_fill = self.hover_bg;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, self.focus);

        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(6.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.bar_inner_margin = 2.0;
        style.interaction.tooltip_delay = 0.4;
        ctx.set_style(style);
    }
}

pub const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb(
        ((rgb >> 16) & 0xff) as u8,
        ((rgb >> 8) & 0xff) as u8,
        (rgb & 0xff) as u8,
    )
}
