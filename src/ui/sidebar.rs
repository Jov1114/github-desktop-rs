use std::collections::HashSet;

use egui::{Align2, Color32, FontId, Rect, ScrollArea, Sense, Stroke, TextEdit, Ui, pos2, vec2};

use crate::git::diff::suggest_commit_summary;
use crate::git::models::{
    AuthorInfo, CommitInfo, FileChange, FileStatus, MergeState, RepoSnapshot, ResetMode,
};
use crate::github::IssueRef;
use crate::icons::{Icon, paint_icon, paint_status_badge};
use crate::theme::{Palette, RADIUS, TAB_BAR_HEIGHT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Changes,
    History,
}

#[derive(Debug, Clone)]
pub enum SidebarAction {
    SelectTab(SidebarTab),
    SelectChange(String),
    ToggleIncludeFile(String),
    ToggleIncludeAll(bool),
    Commit,
    ToggleAmend(bool),
    UndoLastCommit,
    RequestDiscardFile(FileChange),
    RequestDiscardAll,
    StashAll,
    PopStash(usize),
    DropStash(usize),
    SelectCommit(String),
    RevertCommit(String),
    CherryPickCommit(String),
    OpenCreateBranchFromCommit(String),
    OpenCreateTagModal(String),
    DeleteTag(String),
    ResetToCommit { sha: String, mode: ResetMode },
    SquashLastTwo(String),
    OpenCommitOnGitHub(String),
    OpenConflictsModal,
    ContinueMergeOrRebase,
    AbortMergeOrRebase,
    CopyPath(String),
    CopySha(String),
    RevealInFinder(String),
}

pub struct SidebarParams<'a> {
    pub palette: &'a Palette,
    pub tab: SidebarTab,
    pub snapshot: Option<&'a RepoSnapshot>,
    pub issues: &'a [IssueRef],
    pub loading_repo: bool,
    pub busy_label: Option<&'a str>,
    pub selected_change_path: Option<&'a str>,
    pub excluded_paths: &'a HashSet<String>,
    pub show_changes_filter: bool,
    pub changes_filter: &'a mut String,
    pub commit_summary: &'a mut String,
    pub commit_description: &'a mut String,
    pub amend_mode: &'a mut bool,
    pub show_co_authors: &'a mut bool,
    pub selected_co_authors: &'a mut Vec<String>,
    pub history_filter: &'a mut String,
    pub selected_commit_sha: Option<&'a str>,
    pub stash_expanded: &'a mut bool,
    pub focus_summary: &'a mut bool,
    pub focus_history_filter: &'a mut bool,
}

pub fn show_sidebar(ui: &mut Ui, params: SidebarParams<'_>) -> Option<SidebarAction> {
    let mut action = None;
    let p = params.palette;
    ui.spacing_mut().item_spacing.y = 0.0;
    let change_count = params.snapshot.map(|s| s.changes.len()).unwrap_or(0);

    if let Some(a) = show_tab_bar(ui, p, params.tab, change_count) {
        action = Some(a);
    }

    let Some(snap) = params.snapshot else {
        ui.add_space(20.0);
        ui.vertical_centered(|ui| {
            let msg = if params.loading_repo {
                "Loading repository..."
            } else {
                "No repository selected."
            };
            ui.label(egui::RichText::new(msg).color(p.text_secondary).size(12.0));
        });
        return action;
    };

    match params.tab {
        SidebarTab::Changes => {
            if let Some(a) = show_changes_tab(
                ui,
                p,
                snap,
                params.issues,
                params.busy_label,
                params.selected_change_path,
                params.excluded_paths,
                params.show_changes_filter,
                params.changes_filter,
                params.commit_summary,
                params.commit_description,
                params.amend_mode,
                params.show_co_authors,
                params.selected_co_authors,
                params.stash_expanded,
                params.focus_summary,
            ) {
                action = Some(a);
            }
        }
        SidebarTab::History => {
            if let Some(a) = show_history_tab(
                ui,
                p,
                snap,
                params.history_filter,
                params.selected_commit_sha,
                params.focus_history_filter,
            ) {
                action = Some(a);
            }
        }
    }

    action
}

fn show_tab_bar(
    ui: &mut Ui,
    p: &Palette,
    active: SidebarTab,
    change_count: usize,
) -> Option<SidebarAction> {
    let mut action = None;
    let (full_rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), TAB_BAR_HEIGHT), Sense::hover());
    let half_w = full_rect.width() * 0.5;
    let left_rect = Rect::from_min_size(full_rect.min, vec2(half_w, TAB_BAR_HEIGHT));
    let right_rect = Rect::from_min_size(
        pos2(full_rect.left() + half_w, full_rect.top()),
        vec2(full_rect.width() - half_w, TAB_BAR_HEIGHT),
    );

    let painter = ui.painter();
    painter.rect_filled(full_rect, 0.0, p.tab_bg);

    for (tab, rect, label, badge) in [
        (SidebarTab::Changes, left_rect, "Changes", Some(change_count)),
        (SidebarTab::History, right_rect, "History", None),
    ] {
        let is_active = active == tab;
        let resp = ui.interact(rect, ui.make_persistent_id(("tab", label)), Sense::click());
        if resp.hovered() && !is_active {
            painter.rect_filled(rect, 0.0, p.tab_hover_bg);
        }

        let label_offset = if badge.is_some() { -12.0 } else { 0.0 };
        painter.text(
            pos2(rect.center().x + label_offset, rect.center().y),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            if is_active { p.text } else { p.text_secondary },
        );

        if let Some(count) = badge {
            let count_str = count.to_string();
            let pill_w = (count_str.len() as f32 * 6.5 + 10.0).max(18.0);
            let pill = Rect::from_center_size(
                pos2(rect.center().x + 28.0, rect.center().y),
                vec2(pill_w, 15.0),
            );
            painter.rect_filled(pill, 7.5, p.tab_count_bg);
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                count_str,
                FontId::proportional(10.0),
                p.tab_count_text,
            );
        }

        if is_active {
            let underline = Rect::from_min_max(
                pos2(rect.left(), rect.bottom() - 2.5),
                pos2(rect.right(), rect.bottom()),
            );
            painter.rect_filled(underline, 0.0, p.tab_active_border);
        } else {
            painter.line_segment(
                [rect.left_bottom(), rect.right_bottom()],
                Stroke::new(1.0_f32, p.border),
            );
        }

        if resp.clicked() && !is_active {
            action = Some(SidebarAction::SelectTab(tab));
        }
    }

    painter.line_segment(
        [
            pos2(left_rect.right(), full_rect.top()),
            pos2(left_rect.right(), full_rect.bottom()),
        ],
        Stroke::new(1.0_f32, p.border),
    );

    action
}

#[allow(clippy::too_many_arguments)]
fn show_changes_tab(
    ui: &mut Ui,
    p: &Palette,
    snap: &RepoSnapshot,
    issues: &[IssueRef],
    busy_label: Option<&str>,
    selected_path: Option<&str>,
    excluded_paths: &HashSet<String>,
    show_changes_filter: bool,
    changes_filter: &mut String,
    summary: &mut String,
    description: &mut String,
    amend_mode: &mut bool,
    show_co_authors: &mut bool,
    selected_co_authors: &mut Vec<String>,
    stash_expanded: &mut bool,
    focus_summary: &mut bool,
) -> Option<SidebarAction> {
    let mut action = None;
    let total = snap.changes.len();
    let included_count = snap
        .changes
        .iter()
        .filter(|c| !excluded_paths.contains(&c.path))
        .count();

    if snap.merge_state != MergeState::None {
        let conflicts = snap.conflicted_files().len();
        egui::Frame::new()
            .fill(p.error_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new(format!(
                        "{} ({} conflict{})",
                        snap.merge_state.label(),
                        conflicts,
                        if conflicts == 1 { "" } else { "s" }
                    ))
                    .size(11.0)
                    .strong()
                    .color(p.error_text),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if conflicts > 0 && ui.small_button("Resolve...").clicked() {
                        action = Some(SidebarAction::OpenConflictsModal);
                    }
                    if conflicts == 0
                        && ui
                            .add_enabled(busy_label.is_none(), egui::Button::new(egui::RichText::new("Continue").size(11.0)))
                            .clicked()
                    {
                        action = Some(SidebarAction::ContinueMergeOrRebase);
                    }
                    if ui
                        .add_enabled(busy_label.is_none(), egui::Button::new(egui::RichText::new("Abort").size(11.0).color(p.error_text)))
                        .clicked()
                    {
                        action = Some(SidebarAction::AbortMergeOrRebase);
                    }
                });
            });
    }

    // Header row: master checkbox + file count + stash/discard shortcuts.
    let (hdr_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 29.0), Sense::hover());
    ui.painter().rect_filled(hdr_rect, 0.0, p.box_alt_bg);
    ui.painter().line_segment(
        [hdr_rect.left_bottom(), hdr_rect.right_bottom()],
        Stroke::new(1.0_f32, p.border),
    );

    let mut all_checked = total > 0 && included_count == total;
    let cb_rect = Rect::from_min_size(pos2(hdr_rect.left() + 8.0, hdr_rect.top() + 5.0), vec2(20.0, 20.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cb_rect), |ui| {
        if ui
            .add_enabled(total > 0, egui::Checkbox::without_text(&mut all_checked))
            .changed()
        {
            action = Some(SidebarAction::ToggleIncludeAll(all_checked));
        }
    });

    let count_label = match total {
        0 => "0 changed files".to_string(),
        1 => "1 changed file".to_string(),
        n => format!("{n} changed files"),
    };
    ui.painter().text(
        pos2(hdr_rect.left() + 30.0, hdr_rect.center().y),
        Align2::LEFT_CENTER,
        count_label,
        FontId::proportional(11.5),
        p.text,
    );

    if total > 0 && busy_label.is_none() {
        let discard_rect = Rect::from_center_size(
            pos2(hdr_rect.right() - 14.0, hdr_rect.center().y),
            vec2(20.0, 20.0),
        );
        let stash_rect = Rect::from_center_size(
            pos2(hdr_rect.right() - 36.0, hdr_rect.center().y),
            vec2(20.0, 20.0),
        );
        let stash_resp = ui
            .interact(stash_rect, ui.make_persistent_id("hdr-stash"), Sense::click())
            .on_hover_text("Stash all changes (Cmd+Shift+S)");
        let discard_resp = ui
            .interact(discard_rect, ui.make_persistent_id("hdr-discard"), Sense::click())
            .on_hover_text("Discard all changes... (Cmd+Shift+Backspace)");

        if stash_resp.hovered() {
            ui.painter().rect_filled(stash_rect, 4.0, p.hover_bg);
        }
        paint_icon(
            ui.painter(),
            Icon::Archive,
            Rect::from_center_size(stash_rect.center(), vec2(13.0, 13.0)),
            p.text_secondary,
        );
        if discard_resp.hovered() {
            ui.painter().rect_filled(discard_rect, 4.0, p.hover_bg);
        }
        paint_icon(
            ui.painter(),
            Icon::Trash,
            Rect::from_center_size(discard_rect.center(), vec2(13.0, 13.0)),
            p.text_secondary,
        );

        if stash_resp.clicked() {
            action = Some(SidebarAction::StashAll);
        }
        if discard_resp.clicked() {
            action = Some(SidebarAction::RequestDiscardAll);
        }
    }

    if show_changes_filter {
        egui::Frame::new()
            .fill(p.box_alt_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                ui.add_sized(
                    vec2(ui.available_width(), 22.0),
                    TextEdit::singleline(changes_filter).hint_text("Filter changed files (Cmd+L)"),
                );
            });
    }

    egui::TopBottomPanel::bottom("changes-footer")
        .frame(egui::Frame::NONE)
        .show_separator_line(false)
        .show_inside(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            if !snap.stashes.is_empty()
                && let Some(a) = show_stash_section(ui, p, snap, stash_expanded, busy_label.is_some())
            {
                action = Some(a);
            }

            if let Some(a) = show_commit_form(
                ui,
                p,
                snap,
                issues,
                included_count,
                busy_label,
                summary,
                description,
                amend_mode,
                show_co_authors,
                selected_co_authors,
                focus_summary,
            ) {
                action = Some(a);
            }

            if let Some(ref last) = snap.last_commit
                && last.can_undo
                && let Some(a) = show_undo_bar(ui, p, &last.summary, &last.sha, busy_label.is_some())
            {
                action = Some(a);
            }
        });

    let needle = if show_changes_filter {
        changes_filter.trim().to_lowercase()
    } else {
        String::new()
    };

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show_inside(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("changes-list-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let filtered: Vec<&FileChange> = snap
                        .changes
                        .iter()
                        .filter(|c| needle.is_empty() || c.path.to_lowercase().contains(&needle))
                        .collect();
                    if snap.changes.is_empty() {
                        ui.add_space(18.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("Working tree is clean.")
                                    .color(p.text_secondary)
                                    .size(12.0),
                            );
                        });
                    } else if filtered.is_empty() {
                        ui.add_space(18.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("No changed files match filter.")
                                    .color(p.text_secondary)
                                    .size(12.0),
                            );
                        });
                    } else {
                        for change in filtered {
                            if let Some(a) = paint_change_row(
                                ui,
                                p,
                                change,
                                selected_path == Some(change.path.as_str()),
                                !excluded_paths.contains(&change.path),
                            ) {
                                action = Some(a);
                            }
                        }
                    }
                });
        });

    action
}

fn paint_change_row(
    ui: &mut Ui,
    p: &Palette,
    change: &FileChange,
    is_selected: bool,
    mut included: bool,
) -> Option<SidebarAction> {
    let mut action = None;
    let row_h = 28.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());

    let bg = if is_selected {
        p.selected_active_bg
    } else if resp.hovered() {
        p.hover_bg
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 0.0, bg);

    let cb_rect = Rect::from_min_size(pos2(rect.left() + 8.0, rect.top() + 4.0), vec2(20.0, 20.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cb_rect), |ui| {
        if ui.checkbox(&mut included, "").changed() {
            action = Some(SidebarAction::ToggleIncludeFile(change.path.clone()));
        }
    });

    let painter = ui.painter();
    let (fg_main, fg_sub) = if is_selected {
        (p.selected_active_text, Color32::from_rgba_unmultiplied(255, 255, 255, 200))
    } else {
        (p.text, p.text_secondary)
    };

    let badge_rect = Rect::from_center_size(pos2(rect.right() - 14.0, rect.center().y), vec2(15.0, 15.0));
    let badge_color = if is_selected {
        p.selected_active_text
    } else {
        status_color(p, change.status)
    };
    paint_status_badge(painter, badge_rect, change.status.short_badge(), badge_color);

    let text_clip = Rect::from_min_max(
        pos2(rect.left() + 30.0, rect.top()),
        pos2(rect.right() - 26.0, rect.bottom()),
    );
    let cp = painter.with_clip_rect(text_clip);
    let fname = change.file_name();
    if let Some(dir) = change.parent_dir() {
        let galley_dir = cp.layout_no_wrap(format!("{dir}/"), FontId::proportional(11.5), fg_sub);
        let dir_w = galley_dir.size().x;
        let galley_name = cp.layout_no_wrap(fname.to_string(), FontId::proportional(12.0), fg_main);
        let y = rect.center().y - galley_name.size().y * 0.5;
        cp.galley(pos2(rect.left() + 30.0, y), galley_dir, fg_sub);
        cp.galley(pos2(rect.left() + 30.0 + dir_w, y), galley_name, fg_main);
    } else {
        cp.text(
            pos2(rect.left() + 30.0, rect.center().y),
            Align2::LEFT_CENTER,
            fname,
            FontId::proportional(12.0),
            fg_main,
        );
    }

    resp.context_menu(|ui| {
        if ui.button("Discard changes...").clicked() {
            action = Some(SidebarAction::RequestDiscardFile(change.clone()));
            ui.close_menu();
        }
        if ui.button("Copy file path").clicked() {
            action = Some(SidebarAction::CopyPath(change.path.clone()));
            ui.close_menu();
        }
        if ui.button("Show in Finder").clicked() {
            action = Some(SidebarAction::RevealInFinder(change.path.clone()));
            ui.close_menu();
        }
    });

    if resp.clicked() {
        action = Some(SidebarAction::SelectChange(change.path.clone()));
    }

    action
}

fn show_stash_section(
    ui: &mut Ui,
    p: &Palette,
    snap: &RepoSnapshot,
    expanded: &mut bool,
    disabled: bool,
) -> Option<SidebarAction> {
    let mut action = None;
    let (hdr_rect, hdr_resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), 29.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(
        hdr_rect,
        0.0,
        if hdr_resp.hovered() {
            p.hover_bg
        } else {
            p.box_alt_bg
        },
    );
    painter.line_segment(
        [hdr_rect.left_top(), hdr_rect.right_top()],
        Stroke::new(1.0_f32, p.border),
    );
    let chev = if *expanded {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    paint_icon(
        painter,
        chev,
        Rect::from_center_size(pos2(hdr_rect.left() + 14.0, hdr_rect.center().y), vec2(11.0, 11.0)),
        p.text_secondary,
    );
    painter.text(
        pos2(hdr_rect.left() + 26.0, hdr_rect.center().y),
        Align2::LEFT_CENTER,
        format!("Stashed changes ({})", snap.stashes.len()),
        FontId::proportional(11.5),
        p.text,
    );
    if hdr_resp.clicked() {
        *expanded = !*expanded;
    }

    if *expanded {
        ScrollArea::vertical()
            .id_salt("stash-scroll")
            .max_height(125.0)
            .show(ui, |ui| {
                for st in &snap.stashes {
                    egui::Frame::new()
                        .fill(p.box_bg)
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(&st.message).size(11.0).color(p.text));
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(&st.relative_date)
                                        .size(10.0)
                                        .color(p.text_secondary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add_enabled(
                                                !disabled,
                                                egui::Button::new(
                                                    egui::RichText::new("Drop")
                                                        .size(10.5)
                                                        .color(p.error_text),
                                                ),
                                            )
                                            .clicked()
                                        {
                                            action = Some(SidebarAction::DropStash(st.index));
                                        }
                                        if ui
                                            .add_enabled(
                                                !disabled,
                                                egui::Button::new(
                                                    egui::RichText::new("Restore").size(10.5),
                                                ),
                                            )
                                            .clicked()
                                        {
                                            action = Some(SidebarAction::PopStash(st.index));
                                        }
                                    },
                                );
                            });
                        });
                }
            });
    }
    action
}

#[allow(clippy::too_many_arguments)]
fn show_commit_form(
    ui: &mut Ui,
    p: &Palette,
    snap: &RepoSnapshot,
    issues: &[IssueRef],
    included_count: usize,
    busy_label: Option<&str>,
    summary: &mut String,
    description: &mut String,
    amend_mode: &mut bool,
    show_co_authors: &mut bool,
    selected_co_authors: &mut Vec<String>,
    focus_summary: &mut bool,
) -> Option<SidebarAction> {
    let mut action = None;

    egui::Frame::new()
        .fill(p.box_alt_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            let summary_len = summary.chars().count();
            let summary_resp = ui.add_sized(
                vec2(ui.available_width(), 26.0),
                TextEdit::singleline(summary).hint_text("Summary (required)"),
            );
            if *focus_summary {
                summary_resp.request_focus();
                *focus_summary = false;
            }
            if summary_len > 50 {
                ui.label(
                    egui::RichText::new(format!(
                        "Summary is {summary_len} chars (recommended <= 50)"
                    ))
                    .size(10.0)
                    .color(p.color_modified),
                );
            }

            // Inline autocomplete for #issue, @author, or :shortcode in summary.
            show_commit_autocomplete(ui, p, summary, &snap.authors, issues);

            ui.add_space(4.0);
            let desc_resp = ui.add_sized(
                vec2(ui.available_width(), 56.0),
                TextEdit::multiline(description)
                    .hint_text("Description (#issue, @author, :shortcode)")
                    .desired_rows(3),
            );

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let can_amend = snap.last_commit.is_some();
                if ui
                    .add_enabled(can_amend, egui::Checkbox::new(amend_mode, egui::RichText::new("Amend").size(11.0)))
                    .changed()
                {
                    action = Some(SidebarAction::ToggleAmend(*amend_mode));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button(egui::RichText::new(if *show_co_authors { "Co-authors (-)" } else { "Co-authors" }).size(10.5))
                        .on_hover_text("Attach Co-authored-by trailers")
                        .clicked()
                    {
                        *show_co_authors = !*show_co_authors;
                    }
                    if !snap.changes.is_empty()
                        && ui
                            .small_button(egui::RichText::new("Suggest").size(10.5))
                            .on_hover_text("Suggest summary from changed files")
                            .clicked()
                    {
                        *summary = suggest_commit_summary(&snap.changes);
                    }
                });
            });

            if *show_co_authors {
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(p.box_bg)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(egui::CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(5))
                    .show(ui, |ui| {
                        ScrollArea::vertical()
                            .id_salt("co-authors-scroll")
                            .max_height(72.0)
                            .show(ui, |ui| {
                                if snap.authors.is_empty() {
                                    ui.label(
                                        egui::RichText::new("No prior commit authors found.")
                                            .size(10.5)
                                            .color(p.text_secondary),
                                    );
                                } else {
                                    for a in snap.authors.iter().take(20) {
                                        let trailer = a.co_author_trailer();
                                        let mut checked = selected_co_authors.contains(&trailer);
                                        if ui
                                            .checkbox(
                                                &mut checked,
                                                egui::RichText::new(format!(
                                                    "{} <{}>",
                                                    a.name, a.email
                                                ))
                                                .size(10.5),
                                            )
                                            .changed()
                                        {
                                            if checked {
                                                if !selected_co_authors.contains(&trailer) {
                                                    selected_co_authors.push(trailer);
                                                }
                                            } else {
                                                selected_co_authors.retain(|t| t != &trailer);
                                            }
                                        }
                                    }
                                }
                            });
                    });
            }

            ui.add_space(6.0);
            let can_commit = busy_label.is_none()
                && (*amend_mode || included_count > 0)
                && !summary.trim().is_empty();
            let btn_label = if busy_label == Some("Committing...") {
                "Committing...".to_string()
            } else if *amend_mode {
                format!("Amend last commit on {}", snap.branch)
            } else {
                format!("Commit to {}", snap.branch)
            };

            let btn = egui::Button::new(
                egui::RichText::new(btn_label)
                    .color(p.button_text)
                    .size(12.0)
                    .strong(),
            )
            .fill(if can_commit {
                p.button_bg
            } else {
                p.button_bg.gamma_multiply(0.45)
            })
            .stroke(Stroke::NONE)
            .corner_radius(egui::CornerRadius::same(RADIUS));

            let btn_resp = ui
                .add_enabled_ui(can_commit, |ui| {
                    ui.add_sized(vec2(ui.available_width(), 28.0), btn)
                })
                .inner;

            if btn_resp.clicked()
                || ((summary_resp.has_focus() || desc_resp.has_focus())
                    && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter))
                    && can_commit)
            {
                action = Some(SidebarAction::Commit);
            }
        });

    action
}

fn show_commit_autocomplete(
    ui: &mut Ui,
    p: &Palette,
    target: &mut String,
    authors: &[AuthorInfo],
    issues: &[IssueRef],
) {
    let last_token = target.split_whitespace().last().unwrap_or("").to_string();
    if last_token.is_empty() {
        return;
    }

    let mut suggestions: Vec<(String, String)> = Vec::new();
    if let Some(q) = last_token.strip_prefix('#') {
        for iss in issues.iter().take(20) {
            let num_s = iss.number.to_string();
            if q.is_empty()
                || num_s.starts_with(q)
                || iss.title.to_lowercase().contains(&q.to_lowercase())
            {
                suggestions.push((format!("#{num_s} {}", iss.title), format!("#{num_s}")));
            }
            if suggestions.len() >= 4 {
                break;
            }
        }
    } else if let Some(q) = last_token.strip_prefix('@') {
        let ql = q.to_lowercase();
        for a in authors.iter().take(20) {
            if ql.is_empty() || a.name.to_lowercase().contains(&ql) || a.email.to_lowercase().contains(&ql) {
                suggestions.push((format!("{} <{}>", a.name, a.email), format!("@{}", a.name)));
            }
            if suggestions.len() >= 4 {
                break;
            }
        }
    } else if let Some(q) = last_token.strip_prefix(':') {
        let shortcodes = [
            (":bug:", "Bug fix"),
            (":memo:", "Documentation"),
            (":wrench:", "Configuration"),
            (":recycle:", "Refactor"),
            (":white_check_mark:", "Tests"),
            (":zap:", "Performance"),
            (":lock:", "Security"),
        ];
        let ql = q.to_lowercase();
        for (code, desc) in shortcodes {
            if ql.is_empty() || code.contains(&ql) || desc.to_lowercase().contains(&ql) {
                suggestions.push((format!("{code} {desc}"), code.to_string()));
            }
            if suggestions.len() >= 4 {
                break;
            }
        }
    }

    if suggestions.is_empty() {
        return;
    }

    egui::Frame::new()
        .fill(p.box_bg)
        .stroke(Stroke::new(1.0_f32, p.border_contrast))
        .corner_radius(egui::CornerRadius::same(4))
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            for (display, insert) in suggestions {
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(display).size(10.5).color(p.text))
                            .frame(false),
                    )
                    .clicked()
                    && let Some(pos) = target.rfind(&last_token)
                {
                    target.truncate(pos);
                    target.push_str(&insert);
                    target.push(' ');
                }
            }
        });
}

fn show_undo_bar(
    ui: &mut Ui,
    p: &Palette,
    summary: &str,
    short_sha: &str,
    disabled: bool,
) -> Option<SidebarAction> {
    let mut action = None;
    egui::Frame::new()
        .fill(p.box_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.set_max_width((ui.available_width() - 56.0).max(80.0));
                    ui.label(
                        egui::RichText::new(format!("Last commit ({short_sha})"))
                            .size(10.5)
                            .color(p.text_secondary),
                    );
                    ui.add(
                        egui::Label::new(egui::RichText::new(summary).size(11.5).color(p.text))
                            .truncate(),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(!disabled, egui::Button::new(egui::RichText::new("Undo").size(11.5)))
                        .on_hover_text("Soft-reset HEAD~1 and keep changes in working tree")
                        .clicked()
                    {
                        action = Some(SidebarAction::UndoLastCommit);
                    }
                });
            });
        });
    action
}

fn show_history_tab(
    ui: &mut Ui,
    p: &Palette,
    snap: &RepoSnapshot,
    filter: &mut String,
    selected_sha: Option<&str>,
    focus_filter: &mut bool,
) -> Option<SidebarAction> {
    let mut action = None;
    let commits = &snap.commits;
    let has_github = snap.github_web_url().is_some();

    egui::Frame::new()
        .fill(p.box_alt_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(egui::Margin::same(6))
        .show(ui, |ui| {
            let filter_resp = ui.add_sized(
                vec2(ui.available_width(), 24.0),
                TextEdit::singleline(filter).hint_text("Filter commits by message, author, SHA"),
            );
            if *focus_filter {
                filter_resp.request_focus();
                *focus_filter = false;
            }
        });

    let needle = filter.trim().to_lowercase();
    let filtered: Vec<&CommitInfo> = commits
        .iter()
        .filter(|c| {
            needle.is_empty()
                || c.summary.to_lowercase().contains(&needle)
                || c.author_name.to_lowercase().contains(&needle)
                || c.short_sha.to_lowercase().contains(&needle)
        })
        .collect();

    if filtered.is_empty() {
        ui.add_space(18.0);
        ui.vertical_centered(|ui| {
            let msg = if commits.is_empty() {
                "No commits in this branch yet."
            } else {
                "No commits match this filter."
            };
            ui.label(egui::RichText::new(msg).color(p.text_secondary).size(12.0));
        });
        return action;
    }

    let head_sha = commits.first().map(|c| c.sha.as_str());
    let row_h = 46.0;
    ScrollArea::vertical()
        .id_salt("history-commit-list")
        .auto_shrink([false, false])
        .show_rows(ui, row_h, filtered.len(), |ui, range| {
            for idx in range {
                let c = filtered[idx];
                let is_selected = selected_sha == Some(c.sha.as_str());
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                let painter = ui.painter();

                let bg = if is_selected {
                    p.selected_active_bg
                } else if resp.hovered() {
                    p.hover_bg
                } else {
                    Color32::TRANSPARENT
                };
                painter.rect_filled(rect, 0.0, bg);
                painter.line_segment(
                    [rect.left_bottom(), rect.right_bottom()],
                    Stroke::new(1.0_f32, p.border),
                );

                let (fg, fg_sub) = if is_selected {
                    (
                        p.selected_active_text,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 200),
                    )
                } else {
                    (p.text, p.text_secondary)
                };

                let right_pad = if c.is_unpushed { 24.0 } else { 10.0 };
                let clip = Rect::from_min_max(
                    pos2(rect.left() + 10.0, rect.top()),
                    pos2(rect.right() - right_pad, rect.bottom()),
                );
                let cp = painter.with_clip_rect(clip);
                cp.text(
                    pos2(rect.left() + 10.0, rect.top() + 8.0),
                    Align2::LEFT_TOP,
                    &c.summary,
                    FontId::proportional(12.0),
                    fg,
                );
                cp.text(
                    pos2(rect.left() + 10.0, rect.top() + 25.0),
                    Align2::LEFT_TOP,
                    format!("{} - {}", c.author_name, c.relative_date),
                    FontId::proportional(10.5),
                    fg_sub,
                );

                if c.is_unpushed {
                    let ur = Rect::from_center_size(
                        pos2(rect.right() - 12.0, rect.center().y),
                        vec2(12.0, 12.0),
                    );
                    paint_icon(painter, Icon::ArrowUp, ur, fg_sub);
                }

                resp.context_menu(|ui| {
                    if ui.button("Revert changes in commit").clicked() {
                        action = Some(SidebarAction::RevertCommit(c.sha.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Cherry-pick commit").clicked() {
                        action = Some(SidebarAction::CherryPickCommit(c.sha.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Create branch from commit...").clicked() {
                        action = Some(SidebarAction::OpenCreateBranchFromCommit(c.sha.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Create tag...").clicked() {
                        action = Some(SidebarAction::OpenCreateTagModal(c.sha.clone()));
                        ui.close_menu();
                    }
                    for tag in &c.tags {
                        if ui.button(format!("Delete tag \"{tag}\"")).clicked() {
                            action = Some(SidebarAction::DeleteTag(tag.clone()));
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if head_sha == Some(c.sha.as_str())
                        && commits.len() >= 2
                        && ui.button("Squash with previous commit").clicked()
                    {
                        action = Some(SidebarAction::SquashLastTwo(commits[1].summary.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Reset to commit (Soft)").clicked() {
                        action = Some(SidebarAction::ResetToCommit {
                            sha: c.sha.clone(),
                            mode: ResetMode::Soft,
                        });
                        ui.close_menu();
                    }
                    if ui.button("Reset to commit (Mixed)").clicked() {
                        action = Some(SidebarAction::ResetToCommit {
                            sha: c.sha.clone(),
                            mode: ResetMode::Mixed,
                        });
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Copy SHA").clicked() {
                        action = Some(SidebarAction::CopySha(c.sha.clone()));
                        ui.close_menu();
                    }
                    if has_github && ui.button("View on GitHub").clicked() {
                        action = Some(SidebarAction::OpenCommitOnGitHub(c.sha.clone()));
                        ui.close_menu();
                    }
                });

                if resp.clicked() {
                    action = Some(SidebarAction::SelectCommit(c.sha.clone()));
                }
            }
        });

    action
}

pub fn status_color(p: &Palette, status: FileStatus) -> Color32 {
    match status {
        FileStatus::Added | FileStatus::Untracked => p.color_new,
        FileStatus::Modified => p.color_modified,
        FileStatus::Deleted => p.color_deleted,
        FileStatus::Renamed | FileStatus::Copied => p.color_renamed,
        FileStatus::Conflicted => p.color_conflicted,
    }
}
