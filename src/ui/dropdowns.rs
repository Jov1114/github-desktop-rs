use egui::{Align2, Area, Color32, FontId, Frame, Id, Order, Rect, ScrollArea, Sense, Stroke, TextEdit, Ui, pos2, vec2};
use std::path::PathBuf;

use crate::config::RepoEntry;
use crate::git::models::{BranchInfo, WorktreeInfo};
use crate::github::PullRequestInfo;
use crate::icons::{Icon, paint_icon};
use crate::theme::{Palette, RADIUS, TOOLBAR_HEIGHT};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BranchDropdownTab {
    #[default]
    Branches,
    PullRequests,
}

#[derive(Debug, Clone)]
pub enum DropdownAction {
    Close,
    SelectRepo(PathBuf),
    RemoveRepo(PathBuf),
    OpenAddLocalModal,
    OpenCloneModal,
    OpenCreateRepoModal,
    ScanGitHubFolder,
    CheckoutBranch { name: String, is_remote: bool },
    CheckoutPullRequest { number: u64, head_ref: String },
    OpenExternalUrl(String),
    OpenCreateBranchModal,
    MergeBranch(String),
    DeleteBranch(String),
    OpenSignInPreferences,
    OpenCreateWorktreeModal,
    RemoveWorktree(PathBuf),
}

pub fn show_repo_dropdown(
    ctx: &egui::Context,
    p: &Palette,
    repos: &[RepoEntry],
    active_repo: Option<&PathBuf>,
    filter: &mut String,
) -> Option<DropdownAction> {
    let mut action = None;
    let screen = ctx.screen_rect();
    let scrim_rect = Rect::from_min_max(pos2(screen.left(), screen.top() + TOOLBAR_HEIGHT), screen.max);

    if show_scrim(ctx, "repo-scrim", scrim_rect, p) {
        return Some(DropdownAction::Close);
    }

    let panel_w = 340.0_f32.min(screen.width() - 20.0);
    let max_h = (screen.height() - TOOLBAR_HEIGHT - 40.0).clamp(240.0, 540.0);

    Area::new(Id::new("repo-foldout"))
        .order(Order::Foreground)
        .fixed_pos(pos2(0.0, TOOLBAR_HEIGHT))
        .show(ctx, |ui| {
            Frame::new()
                .fill(p.box_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: RADIUS,
                    se: RADIUS,
                })
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(panel_w - 20.0);
                    ui.set_max_height(max_h);

                    ui.horizontal(|ui| {
                        let edit_w = (ui.available_width() - 62.0).max(120.0);
                        ui.add_sized(
                            vec2(edit_w, 26.0),
                            TextEdit::singleline(filter).hint_text("Filter repositories"),
                        );
                        if ui.button("Add +").clicked() {
                            action = Some(DropdownAction::OpenAddLocalModal);
                        }
                    });

                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Clone...").clicked() {
                            action = Some(DropdownAction::OpenCloneModal);
                        }
                        if ui.small_button("Create new...").clicked() {
                            action = Some(DropdownAction::OpenCreateRepoModal);
                        }
                        if ui.small_button("Add local...").clicked() {
                            action = Some(DropdownAction::OpenAddLocalModal);
                        }
                        if ui.small_button("Scan ~/Documents/GitHub").clicked() {
                            action = Some(DropdownAction::ScanGitHubFolder);
                        }
                    });

                    ui.add_space(6.0);
                    ui.separator();

                    let needle = filter.trim().to_lowercase();
                    let filtered: Vec<&RepoEntry> = repos
                        .iter()
                        .filter(|r| {
                            needle.is_empty()
                                || r.display_name().to_lowercase().contains(&needle)
                                || r.path.to_string_lossy().to_lowercase().contains(&needle)
                        })
                        .collect();

                    if filtered.is_empty() {
                        ui.add_space(16.0);
                        ui.label(
                            egui::RichText::new(if repos.is_empty() {
                                "No repositories added yet. Use Add local, Clone, or Scan above."
                            } else {
                                "No matching repositories."
                            })
                            .color(p.text_secondary)
                            .size(12.0),
                        );
                        ui.add_space(16.0);
                    } else {
                        ScrollArea::vertical()
                            .id_salt("repo-list-scroll")
                            .max_height(max_h - 110.0)
                            .show(ui, |ui| {
                                for repo in filtered {
                                    let is_active = active_repo == Some(&repo.path);
                                    let row_h = 36.0;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), row_h),
                                        Sense::click(),
                                    );
                                    let painter = ui.painter();
                                    let bg = if is_active {
                                        p.selected_active_bg
                                    } else if resp.hovered() {
                                        p.hover_bg
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    painter.rect_filled(rect, 4.0, bg);

                                    let (fg, fg_sub) = if is_active {
                                        (p.selected_active_text, Color32::from_rgba_unmultiplied(255, 255, 255, 200))
                                    } else {
                                        (p.text, p.text_secondary)
                                    };

                                    let ir = Rect::from_center_size(
                                        pos2(rect.left() + 14.0, rect.center().y),
                                        vec2(14.0, 14.0),
                                    );
                                    paint_icon(painter, Icon::Repo, ir, fg_sub);

                                    let text_x = rect.left() + 28.0;
                                    let clip = Rect::from_min_max(
                                        pos2(text_x, rect.top()),
                                        pos2(rect.right() - 28.0, rect.bottom()),
                                    );
                                    let cp = painter.with_clip_rect(clip);
                                    cp.text(
                                        pos2(text_x, rect.top() + 5.0),
                                        Align2::LEFT_TOP,
                                        repo.display_name(),
                                        FontId::proportional(12.5),
                                        fg,
                                    );
                                    cp.text(
                                        pos2(text_x, rect.top() + 20.0),
                                        Align2::LEFT_TOP,
                                        short_home_path(&repo.path),
                                        FontId::proportional(10.5),
                                        fg_sub,
                                    );

                                    let rm_rect = Rect::from_center_size(
                                        pos2(rect.right() - 14.0, rect.center().y),
                                        vec2(18.0, 18.0),
                                    );
                                    let rm_resp = ui
                                        .interact(
                                            rm_rect,
                                            ui.make_persistent_id(("rm-repo", &repo.path)),
                                            Sense::click(),
                                        )
                                        .on_hover_text("Remove from list (keeps files on disk)");
                                    if resp.hovered() || rm_resp.hovered() {
                                        paint_icon(
                                            painter,
                                            Icon::X,
                                            Rect::from_center_size(rm_rect.center(), vec2(10.0, 10.0)),
                                            fg_sub,
                                        );
                                    }

                                    if rm_resp.clicked() {
                                        action = Some(DropdownAction::RemoveRepo(repo.path.clone()));
                                    } else if resp.clicked() {
                                        action = Some(DropdownAction::SelectRepo(repo.path.clone()));
                                    }
                                }
                            });
                    }
                });
        });

    action
}

#[allow(clippy::too_many_arguments)]
pub fn show_branch_dropdown(
    ctx: &egui::Context,
    p: &Palette,
    anchor_x: f32,
    branches: &[BranchInfo],
    pull_requests: &[PullRequestInfo],
    is_signed_in: bool,
    current_branch: &str,
    tab: &mut BranchDropdownTab,
    filter: &mut String,
) -> Option<DropdownAction> {
    let mut action = None;
    let screen = ctx.screen_rect();
    let scrim_rect = Rect::from_min_max(pos2(screen.left(), screen.top() + TOOLBAR_HEIGHT), screen.max);

    if show_scrim(ctx, "branch-scrim", scrim_rect, p) {
        return Some(DropdownAction::Close);
    }

    let panel_w = 380.0_f32.min(screen.width() - 20.0);
    let max_h = (screen.height() - TOOLBAR_HEIGHT - 40.0).clamp(260.0, 560.0);
    let x = anchor_x.min((screen.width() - panel_w).max(0.0));

    Area::new(Id::new("branch-foldout"))
        .order(Order::Foreground)
        .fixed_pos(pos2(x, TOOLBAR_HEIGHT))
        .show(ctx, |ui| {
            Frame::new()
                .fill(p.box_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: RADIUS,
                    se: RADIUS,
                })
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(panel_w - 20.0);
                    ui.set_max_height(max_h);

                    // Top Branches / Pull Requests tab switcher matching GitHub Desktop.
                    ui.horizontal(|ui| {
                        let br_sel = *tab == BranchDropdownTab::Branches;
                        if ui
                            .selectable_label(br_sel, format!("Branches ({})", branches.len()))
                            .clicked()
                        {
                            *tab = BranchDropdownTab::Branches;
                        }
                        let pr_sel = *tab == BranchDropdownTab::PullRequests;
                        if ui
                            .selectable_label(
                                pr_sel,
                                format!("Pull Requests ({})", pull_requests.len()),
                            )
                            .clicked()
                        {
                            *tab = BranchDropdownTab::PullRequests;
                        }
                    });
                    ui.add_space(4.0);

                    ui.horizontal(|ui| {
                        let edit_w = (ui.available_width() - 96.0).max(120.0);
                        ui.add_sized(
                            vec2(edit_w, 26.0),
                            TextEdit::singleline(filter).hint_text(match tab {
                                BranchDropdownTab::Branches => "Filter branches",
                                BranchDropdownTab::PullRequests => "Filter pull requests",
                            }),
                        );
                        if ui.button("New branch").clicked() {
                            action = Some(DropdownAction::OpenCreateBranchModal);
                        }
                    });

                    ui.add_space(6.0);
                    ui.separator();

                    let needle = filter.trim().to_lowercase();
                    match tab {
                        BranchDropdownTab::Branches => {
                            let local: Vec<&BranchInfo> = branches
                                .iter()
                                .filter(|b| {
                                    !b.is_remote
                                        && (needle.is_empty()
                                            || b.name.to_lowercase().contains(&needle))
                                })
                                .collect();
                            let remote: Vec<&BranchInfo> = branches
                                .iter()
                                .filter(|b| {
                                    b.is_remote
                                        && (needle.is_empty()
                                            || b.name.to_lowercase().contains(&needle))
                                })
                                .collect();

                            ScrollArea::vertical()
                                .id_salt("branch-list-scroll")
                                .max_height(max_h - 108.0)
                                .show(ui, |ui| {
                                    if !local.is_empty() {
                                        section_header(
                                            ui,
                                            p,
                                            &format!("Local branches ({})", local.len()),
                                        );
                                        for b in &local {
                                            if let Some(a) =
                                                paint_branch_row(ui, p, b, current_branch)
                                            {
                                                action = Some(a);
                                            }
                                        }
                                    }
                                    if !remote.is_empty() {
                                        ui.add_space(6.0);
                                        section_header(
                                            ui,
                                            p,
                                            &format!("Remote branches ({})", remote.len()),
                                        );
                                        for b in &remote {
                                            if let Some(a) =
                                                paint_branch_row(ui, p, b, current_branch)
                                            {
                                                action = Some(a);
                                            }
                                        }
                                    }
                                    if branches.is_empty() {
                                        ui.add_space(12.0);
                                        ui.label(
                                            egui::RichText::new("No branches found. Click Fetch origin to load remote branches.")
                                                .color(p.text_secondary)
                                                .size(12.0),
                                        );
                                    } else if local.is_empty() && remote.is_empty() {
                                        ui.add_space(12.0);
                                        ui.label(
                                            egui::RichText::new("No branches match this filter.")
                                                .color(p.text_secondary)
                                                .size(12.0),
                                        );
                                    }
                                });
                        }
                        BranchDropdownTab::PullRequests => {
                            if !is_signed_in {
                                ui.add_space(16.0);
                                ui.label(
                                    egui::RichText::new("Sign in to GitHub to view and check out Pull Requests.")
                                        .color(p.text_secondary)
                                        .size(12.0),
                                );
                                ui.add_space(8.0);
                                if ui.button("Sign in in Preferences...").clicked() {
                                    action = Some(DropdownAction::OpenSignInPreferences);
                                }
                            } else {
                                let filtered_prs: Vec<&PullRequestInfo> = pull_requests
                                    .iter()
                                    .filter(|pr| {
                                        needle.is_empty()
                                            || pr.title.to_lowercase().contains(&needle)
                                            || pr.head_ref.to_lowercase().contains(&needle)
                                            || pr.number.to_string().contains(&needle)
                                    })
                                    .collect();
                                ScrollArea::vertical()
                                    .id_salt("pr-list-scroll")
                                    .max_height(max_h - 108.0)
                                    .show(ui, |ui| {
                                        if filtered_prs.is_empty() {
                                            ui.add_space(14.0);
                                            ui.label(
                                                egui::RichText::new("No open pull requests found for this repository.")
                                                    .color(p.text_secondary)
                                                    .size(12.0),
                                            );
                                        } else {
                                            for pr in filtered_prs {
                                                if let Some(a) = paint_pr_row(ui, p, pr) {
                                                    action = Some(a);
                                                }
                                            }
                                        }
                                    });
                            }
                        }
                    }
                });
        });

    action
}

pub fn show_worktrees_dropdown(
    ctx: &egui::Context,
    p: &Palette,
    worktrees: &[WorktreeInfo],
    active_repo: Option<&PathBuf>,
) -> Option<DropdownAction> {
    let mut action = None;
    let screen = ctx.screen_rect();
    let scrim_rect = Rect::from_min_max(pos2(screen.left(), screen.top() + TOOLBAR_HEIGHT), screen.max);
    if show_scrim(ctx, "wt-scrim", scrim_rect, p) {
        return Some(DropdownAction::Close);
    }

    let panel_w = 380.0_f32.min(screen.width() - 20.0);
    let x = (screen.width() - panel_w - 16.0).max(10.0);

    Area::new(Id::new("wt-foldout"))
        .order(Order::Foreground)
        .fixed_pos(pos2(x, TOOLBAR_HEIGHT))
        .show(ctx, |ui| {
            Frame::new()
                .fill(p.box_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: RADIUS,
                    se: RADIUS,
                })
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(panel_w - 20.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("Worktrees ({})", worktrees.len()))
                                .strong()
                                .size(13.0)
                                .color(p.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("New worktree...").clicked() {
                                action = Some(DropdownAction::OpenCreateWorktreeModal);
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.separator();

                    ScrollArea::vertical()
                        .id_salt("wt-list-scroll")
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for wt in worktrees {
                                let is_cur = active_repo == Some(&wt.path);
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_max_width(panel_w - 120.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} ({})",
                                                wt.branch, wt.head_short
                                            ))
                                            .strong()
                                            .size(12.0)
                                            .color(if is_cur { p.focus } else { p.text }),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(short_home_path(&wt.path))
                                                    .size(10.5)
                                                    .color(p.text_secondary),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if !wt.is_main
                                                && !is_cur
                                                && ui
                                                    .small_button(
                                                        egui::RichText::new("Remove")
                                                            .color(p.error_text),
                                                    )
                                                    .clicked()
                                            {
                                                action = Some(DropdownAction::RemoveWorktree(
                                                    wt.path.clone(),
                                                ));
                                            }
                                            if !is_cur && ui.small_button("Open").clicked() {
                                                action =
                                                    Some(DropdownAction::SelectRepo(wt.path.clone()));
                                            }
                                        },
                                    );
                                });
                                ui.separator();
                            }
                        });
                });
        });

    action
}

fn paint_pr_row(ui: &mut Ui, p: &Palette, pr: &PullRequestInfo) -> Option<DropdownAction> {
    let mut act = None;
    let row_h = 46.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, 4.0, p.hover_bg);
    }
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0_f32, p.border),
    );

    let title_clip = Rect::from_min_max(
        pos2(rect.left() + 8.0, rect.top()),
        pos2(rect.right() - 56.0, rect.bottom()),
    );
    let cp = painter.with_clip_rect(title_clip);
    let draft_prefix = if pr.draft { "[Draft] " } else { "" };
    cp.text(
        pos2(rect.left() + 8.0, rect.top() + 7.0),
        Align2::LEFT_TOP,
        format!("{draft_prefix}#{} {}", pr.number, pr.title),
        FontId::proportional(12.0),
        p.text,
    );
    cp.text(
        pos2(rect.left() + 8.0, rect.top() + 25.0),
        Align2::LEFT_TOP,
        format!("@{}  {} -> {}", pr.author, pr.head_ref, pr.base_ref),
        FontId::proportional(10.5),
        p.text_secondary,
    );

    let web_rect = Rect::from_min_size(pos2(rect.right() - 48.0, rect.center().y - 10.0), vec2(44.0, 20.0));
    let web_resp = ui
        .interact(web_rect, ui.make_persistent_id(("pr-web", pr.number)), Sense::click())
        .on_hover_text("Open Pull Request on GitHub");
    painter.rect_filled(web_rect, 4.0, p.secondary_btn_bg);
    painter.text(
        web_rect.center(),
        Align2::CENTER_CENTER,
        "Web",
        FontId::proportional(10.5),
        p.text,
    );

    if web_resp.clicked() {
        act = Some(DropdownAction::OpenExternalUrl(pr.html_url.clone()));
    } else if resp.clicked() {
        act = Some(DropdownAction::CheckoutPullRequest {
            number: pr.number,
            head_ref: pr.head_ref.clone(),
        });
    }
    act
}

fn paint_branch_row(
    ui: &mut Ui,
    p: &Palette,
    b: &BranchInfo,
    current_branch: &str,
) -> Option<DropdownAction> {
    let mut act = None;
    let row_h = 34.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
    let painter = ui.painter();

    let bg = if b.is_current {
        p.selected_bg
    } else if resp.hovered() {
        p.hover_bg
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, 4.0, bg);

    let icon_rect = Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), vec2(13.0, 13.0));
    paint_icon(
        painter,
        if b.is_current { Icon::Check } else { Icon::Branch },
        icon_rect,
        if b.is_current { p.focus } else { p.text_secondary },
    );

    let right_reserve = if b.is_current { 80.0 } else { 112.0 };
    let clip = Rect::from_min_max(
        pos2(rect.left() + 28.0, rect.top()),
        pos2(rect.right() - right_reserve, rect.bottom()),
    );
    painter.with_clip_rect(clip).text(
        pos2(rect.left() + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        &b.name,
        FontId::proportional(12.5),
        p.text,
    );

    if !b.is_current && !b.is_remote && resp.hovered() {
        let merge_rect = Rect::from_min_size(pos2(rect.right() - 104.0, rect.center().y - 10.0), vec2(48.0, 20.0));
        let del_rect = Rect::from_min_size(pos2(rect.right() - 52.0, rect.center().y - 10.0), vec2(48.0, 20.0));
        let merge_resp = ui
            .interact(merge_rect, ui.make_persistent_id(("merge-br", &b.name)), Sense::click())
            .on_hover_text(format!("Merge {} into {}", b.name, current_branch));
        let del_resp = ui
            .interact(del_rect, ui.make_persistent_id(("del-br", &b.name)), Sense::click())
            .on_hover_text(format!("Delete branch {}", b.name));

        painter.rect_filled(merge_rect, 4.0, p.secondary_btn_bg);
        painter.text(merge_rect.center(), Align2::CENTER_CENTER, "Merge", FontId::proportional(10.5), p.text);
        painter.rect_filled(del_rect, 4.0, p.secondary_btn_bg);
        painter.text(del_rect.center(), Align2::CENTER_CENTER, "Delete", FontId::proportional(10.5), p.error_text);

        if merge_resp.clicked() {
            return Some(DropdownAction::MergeBranch(b.name.clone()));
        }
        if del_resp.clicked() {
            return Some(DropdownAction::DeleteBranch(b.name.clone()));
        }
    } else {
        painter.text(
            pos2(rect.right() - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            &b.last_commit_relative,
            FontId::proportional(10.5),
            p.text_secondary,
        );
    }

    if resp.clicked() && !b.is_current {
        act = Some(DropdownAction::CheckoutBranch {
            name: b.name.clone(),
            is_remote: b.is_remote,
        });
    }
    act
}

fn section_header(ui: &mut Ui, p: &Palette, title: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(title).size(11.0).strong().color(p.text_secondary));
    ui.add_space(2.0);
}

fn show_scrim(ctx: &egui::Context, id: &str, rect: Rect, p: &Palette) -> bool {
    let mut clicked = false;
    Area::new(Id::new(id))
        .order(Order::Middle)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(rect.size(), Sense::click());
            ui.painter().rect_filled(r, 0.0, p.overlay_scrim);
            if resp.clicked() {
                clicked = true;
            }
        });
    clicked
}

fn short_home_path(path: &std::path::Path) -> String {
    let s = path.display().to_string();
    if let Some(home) = dirs::home_dir() {
        let hs = home.display().to_string();
        if let Some(rest) = s.strip_prefix(&hs) {
            return format!("~{rest}");
        }
    }
    s
}
