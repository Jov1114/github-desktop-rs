use egui::{Align2, Color32, FontId, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};
use std::time::SystemTime;

use crate::config::ThemeMode;
use crate::git::models::RepoSnapshot;
use crate::github::CheckRunSummary;
use crate::icons::{Icon, paint_icon};
use crate::theme::{Palette, TOOLBAR_HEIGHT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenDropdown {
    None,
    Repository,
    Branch,
    Worktrees,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarAction {
    ToggleRepoDropdown,
    ToggleBranchDropdown,
    ToggleWorktreesDropdown,
    FetchOrSync,
    PublishRepo,
    OpenCiChecks,
    Refresh,
    CycleTheme,
    OpenPreferences,
}

pub struct ToolbarParams<'a> {
    pub palette: &'a Palette,
    pub sidebar_width: f32,
    pub active_repo_name: Option<&'a str>,
    pub snapshot: Option<&'a RepoSnapshot>,
    pub check_runs: Option<&'a CheckRunSummary>,
    pub open_pr_count: usize,
    pub open_dropdown: OpenDropdown,
    pub busy_label: Option<&'a str>,
    pub theme_mode: ThemeMode,
    pub github_login: Option<&'a str>,
}

pub fn show_toolbar(ui: &mut Ui, params: ToolbarParams<'_>) -> Option<ToolbarAction> {
    let mut action = None;
    let p = params.palette;

    let full_rect = ui.available_rect_before_wrap();
    let bar_rect = Rect::from_min_size(full_rect.min, vec2(full_rect.width(), TOOLBAR_HEIGHT));
    ui.allocate_rect(bar_rect, Sense::hover());

    let painter = ui.painter();
    painter.rect_filled(bar_rect, 0.0, p.toolbar_bg);
    painter.line_segment(
        [bar_rect.left_bottom(), bar_rect.right_bottom()],
        Stroke::new(1.0_f32, p.toolbar_border),
    );

    let repo_w = params.sidebar_width.clamp(220.0, 360.0);
    let remaining = (bar_rect.width() - repo_w - 170.0).max(320.0);
    let branch_w = 230.0_f32.min(remaining * 0.5);
    let sync_w = 230.0_f32.min(remaining * 0.5);

    let repo_rect = Rect::from_min_size(bar_rect.min, vec2(repo_w, TOOLBAR_HEIGHT - 1.0));
    let repo_title = params.active_repo_name.unwrap_or("No repository");
    let repo_resp = paint_toolbar_dropdown_button(
        ui,
        p,
        repo_rect,
        "toolbar-repo",
        Icon::Repo,
        "Current repository",
        repo_title,
        params.open_dropdown == OpenDropdown::Repository,
        None,
        false,
    );
    if repo_resp.clicked() {
        action = Some(ToolbarAction::ToggleRepoDropdown);
    }

    let branch_rect = Rect::from_min_size(
        pos2(repo_rect.right(), bar_rect.top()),
        vec2(branch_w, TOOLBAR_HEIGHT - 1.0),
    );
    let branch_title = params
        .snapshot
        .map(|s| s.branch.as_str())
        .unwrap_or("No branch");
    let branch_top = if params.open_pr_count > 0 {
        format!("Current branch ({} PR)", params.open_pr_count)
    } else {
        "Current branch".to_string()
    };
    let branch_resp = paint_toolbar_dropdown_button(
        ui,
        p,
        branch_rect,
        "toolbar-branch",
        Icon::Branch,
        &branch_top,
        branch_title,
        params.open_dropdown == OpenDropdown::Branch,
        None,
        params.snapshot.is_none(),
    );
    if branch_resp.clicked() && params.snapshot.is_some() {
        action = Some(ToolbarAction::ToggleBranchDropdown);
    }

    let sync_rect = Rect::from_min_size(
        pos2(branch_rect.right(), bar_rect.top()),
        vec2(sync_w, TOOLBAR_HEIGHT - 1.0),
    );
    let is_local_only = params
        .snapshot
        .is_some_and(|s| s.remote_url.is_none());
    let (sync_icon, sync_primary, sync_secondary, ahead_behind) =
        compute_sync_button_state(params.snapshot, params.busy_label);
    let sync_resp = paint_toolbar_action_button(
        ui,
        p,
        sync_rect,
        "toolbar-sync",
        sync_icon,
        &sync_primary,
        &sync_secondary,
        ahead_behind,
        params.snapshot.is_none() || params.busy_label.is_some(),
    );
    if sync_resp.clicked() && params.snapshot.is_some() && params.busy_label.is_none() {
        action = Some(if is_local_only {
            ToolbarAction::PublishRepo
        } else {
            ToolbarAction::FetchOrSync
        });
    }

    // Right utility controls: CI status pill, Worktrees pill, Refresh, Theme, Settings/Account.
    let btn_size = vec2(32.0, 32.0);
    let right_y = bar_rect.center().y - btn_size.y * 0.5;
    let mut cursor_x = bar_rect.right() - 10.0;

    cursor_x -= btn_size.x;
    let prefs_rect = Rect::from_min_size(pos2(cursor_x, right_y), btn_size);
    let prefs_tip = match params.github_login {
        Some(login) => format!("Preferences (Cmd+,) - Signed in as @{login}"),
        None => "Preferences & GitHub Sign-in (Cmd+,)".into(),
    };
    if paint_toolbar_icon_btn(ui, p, prefs_rect, "tb-prefs", Icon::Settings, &prefs_tip).clicked() {
        action = Some(ToolbarAction::OpenPreferences);
    }

    cursor_x -= btn_size.x + 4.0;
    let theme_rect = Rect::from_min_size(pos2(cursor_x, right_y), btn_size);
    let (theme_icon, theme_tip) = match params.theme_mode {
        ThemeMode::Dark => (Icon::Moon, "Theme: Dark (click to switch)"),
        ThemeMode::Light => (Icon::Sun, "Theme: Light (click to switch)"),
        ThemeMode::System => (
            if p.is_dark { Icon::Moon } else { Icon::Sun },
            "Theme: System (click to switch)",
        ),
    };
    if paint_toolbar_icon_btn(ui, p, theme_rect, "tb-theme", theme_icon, theme_tip).clicked() {
        action = Some(ToolbarAction::CycleTheme);
    }

    cursor_x -= btn_size.x + 4.0;
    let refresh_rect = Rect::from_min_size(pos2(cursor_x, right_y), btn_size);
    if paint_toolbar_icon_btn(
        ui,
        p,
        refresh_rect,
        "tb-refresh",
        Icon::Sync,
        "Reload repository (Cmd+Opt+R)",
    )
    .clicked()
    {
        action = Some(ToolbarAction::Refresh);
    }

    if let Some(snap) = params.snapshot
        && snap.worktrees.len() > 1
    {
        let wt_label = format!("WT {}", snap.worktrees.len());
        let wt_w = 48.0;
        cursor_x -= wt_w + 6.0;
        if cursor_x > sync_rect.right() + 8.0 {
            let wt_rect = Rect::from_min_size(pos2(cursor_x, bar_rect.center().y - 11.0), vec2(wt_w, 22.0));
            let resp = ui
                .interact(wt_rect, ui.make_persistent_id("tb-worktrees"), Sense::click())
                .on_hover_text("Worktrees (Cmd+Opt+W)");
            ui.painter().rect_filled(
                wt_rect,
                4.0,
                if params.open_dropdown == OpenDropdown::Worktrees || resp.hovered() {
                    p.toolbar_hover_bg
                } else {
                    p.toolbar_badge_bg
                },
            );
            ui.painter().text(
                wt_rect.center(),
                Align2::CENTER_CENTER,
                wt_label,
                FontId::proportional(10.5),
                Color32::WHITE,
            );
            if resp.clicked() {
                action = Some(ToolbarAction::ToggleWorktreesDropdown);
            }
        }
    }

    if let Some(ci) = params.check_runs
        && ci.total > 0
    {
        let (ci_label, ci_color, ci_tip) = if ci.failed > 0 {
            (
                format!("CI {}/{} fail", ci.failed, ci.total),
                p.color_deleted,
                format!("{} of {} checks failed. Click to view on GitHub.", ci.failed, ci.total),
            )
        } else if ci.pending > 0 {
            (
                format!("CI {} running", ci.pending),
                p.color_modified,
                format!("{} checks running, {} passed.", ci.pending, ci.passed),
            )
        } else {
            (
                format!("CI {}/{} ok", ci.passed, ci.total),
                p.color_new,
                format!("All {} CI checks passed. Click to view on GitHub.", ci.total),
            )
        };
        let ci_w = (ci_label.len() as f32 * 6.4 + 14.0).clamp(66.0, 112.0);
        cursor_x -= ci_w + 6.0;
        if cursor_x > sync_rect.right() + 8.0 {
            let ci_rect = Rect::from_min_size(pos2(cursor_x, bar_rect.center().y - 11.0), vec2(ci_w, 22.0));
            let resp = ui
                .interact(ci_rect, ui.make_persistent_id("tb-ci"), Sense::click())
                .on_hover_text(ci_tip);
            ui.painter().rect_filled(
                ci_rect,
                4.0,
                if resp.hovered() { p.toolbar_hover_bg } else { p.toolbar_bg },
            );
            ui.painter().rect_stroke(
                ci_rect,
                4.0,
                Stroke::new(1.0_f32, ci_color),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                ci_rect.center(),
                Align2::CENTER_CENTER,
                ci_label,
                FontId::proportional(10.5),
                Color32::WHITE,
            );
            if resp.clicked() {
                action = Some(ToolbarAction::OpenCiChecks);
            }
        }
    }

    action
}

fn compute_sync_button_state(
    snapshot: Option<&RepoSnapshot>,
    busy_label: Option<&str>,
) -> (Icon, String, String, Option<(u32, u32)>) {
    if let Some(busy) = busy_label {
        return (Icon::Sync, busy.to_string(), "Running git...".into(), None);
    }
    let Some(snap) = snapshot else {
        return (
            Icon::Sync,
            "Fetch origin".into(),
            "Select a repository".into(),
            None,
        );
    };
    if snap.remote_url.is_none() {
        return (
            Icon::ArrowUp,
            "Publish repository".into(),
            "Publish to GitHub.com".into(),
            None,
        );
    }
    if snap.upstream.is_none() && !snap.detached_head {
        return (
            Icon::ArrowUp,
            "Publish branch".into(),
            "Push branch to origin".into(),
            None,
        );
    }
    if snap.behind > 0 {
        return (
            Icon::ArrowDown,
            "Pull origin".into(),
            format_last_fetched(snap.refreshed_at),
            Some((snap.ahead, snap.behind)),
        );
    }
    if snap.ahead > 0 {
        return (
            Icon::ArrowUp,
            "Push origin".into(),
            format_last_fetched(snap.refreshed_at),
            Some((snap.ahead, snap.behind)),
        );
    }
    (
        Icon::Sync,
        "Fetch origin".into(),
        format_last_fetched(snap.refreshed_at),
        None,
    )
}

fn format_last_fetched(ts: SystemTime) -> String {
    let secs = SystemTime::now()
        .duration_since(ts)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if secs < 15 {
        "Last fetched just now".into()
    } else if secs < 60 {
        format!("Last fetched {secs}s ago")
    } else if secs < 3600 {
        format!("Last fetched {}m ago", secs / 60)
    } else {
        format!("Last fetched {}h ago", secs / 3600)
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_toolbar_dropdown_button(
    ui: &mut Ui,
    p: &Palette,
    rect: Rect,
    id_str: &str,
    icon: Icon,
    label_top: &str,
    label_bottom: &str,
    is_open: bool,
    badge: Option<(u32, u32)>,
    disabled: bool,
) -> Response {
    let sense = if disabled { Sense::hover() } else { Sense::click() };
    let resp = ui.interact(rect, ui.make_persistent_id(id_str), sense);
    let painter = ui.painter();

    let bg = if is_open {
        p.toolbar_active_bg
    } else if resp.hovered() && !disabled {
        p.toolbar_hover_bg
    } else {
        p.toolbar_bg
    };

    let (fg_main, fg_sub) = if is_open {
        (p.text, p.text_secondary)
    } else {
        (p.toolbar_text, p.toolbar_text_secondary)
    };

    painter.rect_filled(rect, 0.0, bg);
    painter.line_segment(
        [rect.right_top(), rect.right_bottom()],
        Stroke::new(1.0_f32, p.toolbar_border),
    );
    if resp.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.5),
            2.0,
            Stroke::new(1.5_f32, p.focus),
            egui::StrokeKind::Inside,
        );
    }

    let icon_rect = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(15.0, 15.0));
    paint_icon(painter, icon, icon_rect, fg_sub);

    let text_left = rect.left() + 34.0;
    let text_right = rect.right() - 24.0;
    let text_clip = Rect::from_min_max(pos2(text_left, rect.top()), pos2(text_right, rect.bottom()));
    let clipped = painter.with_clip_rect(text_clip);

    clipped.text(
        pos2(text_left, rect.top() + 10.0),
        Align2::LEFT_TOP,
        label_top,
        FontId::proportional(11.0),
        fg_sub,
    );
    clipped.text(
        pos2(text_left, rect.top() + 24.0),
        Align2::LEFT_TOP,
        truncate_chars(label_bottom, 26),
        FontId::proportional(12.5),
        if disabled { fg_sub } else { fg_main },
    );

    if let Some((a, b)) = badge {
        paint_ahead_behind(painter, p, pos2(text_right - 4.0, rect.center().y), a, b);
    }

    let chev_rect = Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), vec2(10.0, 10.0));
    paint_icon(painter, Icon::ChevronDown, chev_rect, fg_sub);

    resp
}

#[allow(clippy::too_many_arguments)]
fn paint_toolbar_action_button(
    ui: &mut Ui,
    p: &Palette,
    rect: Rect,
    id_str: &str,
    icon: Icon,
    label_top: &str,
    label_bottom: &str,
    ahead_behind: Option<(u32, u32)>,
    disabled: bool,
) -> Response {
    let sense = if disabled { Sense::hover() } else { Sense::click() };
    let resp = ui.interact(rect, ui.make_persistent_id(id_str), sense);
    let painter = ui.painter();

    let bg = if resp.hovered() && !disabled {
        p.toolbar_hover_bg
    } else {
        p.toolbar_bg
    };
    painter.rect_filled(rect, 0.0, bg);
    painter.line_segment(
        [rect.right_top(), rect.right_bottom()],
        Stroke::new(1.0_f32, p.toolbar_border),
    );
    if resp.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.5),
            2.0,
            Stroke::new(1.5_f32, p.focus),
            egui::StrokeKind::Inside,
        );
    }

    let icon_rect = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(15.0, 15.0));
    paint_icon(painter, icon, icon_rect, p.toolbar_text_secondary);

    let badge_reserve = if ahead_behind.is_some() { 54.0 } else { 10.0 };
    let text_left = rect.left() + 34.0;
    let text_right = (rect.right() - badge_reserve).max(text_left + 20.0);
    let clipped = painter.with_clip_rect(Rect::from_min_max(
        pos2(text_left, rect.top()),
        pos2(text_right, rect.bottom()),
    ));

    clipped.text(
        pos2(text_left, rect.top() + 10.0),
        Align2::LEFT_TOP,
        label_top,
        FontId::proportional(12.5),
        if disabled {
            p.toolbar_text_secondary
        } else {
            p.toolbar_text
        },
    );
    clipped.text(
        pos2(text_left, rect.top() + 26.0),
        Align2::LEFT_TOP,
        label_bottom,
        FontId::proportional(11.0),
        p.toolbar_text_secondary,
    );

    if let Some((ahead, behind)) = ahead_behind {
        paint_ahead_behind(painter, p, pos2(rect.right() - 10.0, rect.center().y), ahead, behind);
    }

    resp
}

fn paint_ahead_behind(
    painter: &egui::Painter,
    p: &Palette,
    right_center: egui::Pos2,
    ahead: u32,
    behind: u32,
) {
    let mut parts = Vec::new();
    if behind > 0 {
        parts.push(format!("{behind}v"));
    }
    if ahead > 0 {
        parts.push(format!("{ahead}^"));
    }
    if parts.is_empty() {
        return;
    }
    let text = parts.join(" ");
    let pill_w = (text.len() as f32 * 6.5 + 12.0).max(26.0);
    let pill = Rect::from_min_size(
        pos2(right_center.x - pill_w, right_center.y - 8.5),
        vec2(pill_w, 17.0),
    );
    painter.rect_filled(pill, 8.5, p.toolbar_badge_bg);
    painter.text(
        pill.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(10.0),
        Color32::WHITE,
    );
}

fn paint_toolbar_icon_btn(
    ui: &mut Ui,
    p: &Palette,
    rect: Rect,
    id_str: &str,
    icon: Icon,
    tooltip: &str,
) -> Response {
    let resp = ui
        .interact(rect, ui.make_persistent_id(id_str), Sense::click())
        .on_hover_text(tooltip);
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, 5.0, p.toolbar_hover_bg);
    }
    if resp.has_focus() {
        painter.rect_stroke(
            rect,
            5.0,
            Stroke::new(1.5_f32, p.focus),
            egui::StrokeKind::Inside,
        );
    }
    let ir = Rect::from_center_size(rect.center(), Vec2::splat(15.0));
    paint_icon(
        painter,
        icon,
        ir,
        if resp.hovered() {
            p.toolbar_text
        } else {
            p.toolbar_text_secondary
        },
    );
    resp
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push_str("...");
        out
    }
}
