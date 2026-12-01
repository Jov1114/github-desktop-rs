use std::collections::HashSet;

use egui::text::LayoutJob;
use egui::{
    Align2, Color32, ColorImage, FontId, Rect, ScrollArea, Sense, Stroke, TextFormat, TextureHandle,
    TextureOptions, Ui, pos2, vec2,
};

use crate::config::DiffDisplayMode;
use crate::git::diff::{DiffLine, DiffLineKind, ParsedDiff, SplitRow};
use crate::git::highlight::{SyntaxLang, token_color, tokenize_line};
use crate::git::models::{
    CommitDetail, ConflictStrategy, FileChange, FileStatus, ImageDiffData, ImageFrame, RepoSnapshot,
};
use crate::icons::{Icon, paint_icon, paint_status_badge};
use crate::theme::{Palette, RADIUS};
use crate::ui::sidebar::{SidebarTab, status_color};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageDiffMode {
    #[default]
    TwoUp,
    Swipe,
}

#[derive(Default)]
pub struct ImageTextureCache {
    pub key: String,
    pub old_tex: Option<TextureHandle>,
    pub new_tex: Option<TextureHandle>,
    pub mode: ImageDiffMode,
    pub swipe_pos: f32,
}

impl ImageTextureCache {
    pub fn ensure(&mut self, ctx: &egui::Context, path: &str, data: &ImageDiffData) {
        if self.key == path {
            return;
        }
        self.key = path.to_string();
        self.old_tex = data
            .old_image
            .as_ref()
            .map(|f| upload_image(ctx, &format!("img-old-{path}"), f));
        self.new_tex = data
            .new_image
            .as_ref()
            .map(|f| upload_image(ctx, &format!("img-new-{path}"), f));
        self.swipe_pos = 0.5;
    }

    pub fn clear(&mut self) {
        self.key.clear();
        self.old_tex = None;
        self.new_tex = None;
    }
}

fn upload_image(ctx: &egui::Context, name: &str, frame: &ImageFrame) -> TextureHandle {
    let img = ColorImage::from_rgba_unmultiplied([frame.width, frame.height], &frame.rgba);
    ctx.load_texture(name, img, TextureOptions::LINEAR)
}

#[derive(Debug, Clone)]
pub enum MainPaneAction {
    OpenAddLocalModal,
    OpenCloneModal,
    OpenCreateRepoModal,
    ScanGitHubFolder,
    OpenPublishModal,
    OpenInEditor,
    OpenInFinder,
    OpenInTerminal,
    OpenOnGitHub(String),
    SetDiffMode(DiffDisplayMode),
    ToggleHideWhitespace,
    CycleContextLines,
    LoadFullWorkingDiff,
    LoadFullCommitDiff(String, String),
    ToggleDiffLine(usize),
    ToggleDiffHunk(Vec<usize>, bool),
    RequestDiscardChange(FileChange),
    ResolveConflict {
        path: String,
        strategy: ConflictStrategy,
    },
    SelectCommitFile(String),
    CopySha(String),
    DismissBanner,
    RetryRefresh,
}

pub struct BannerMessage {
    pub is_error: bool,
    pub text: String,
}

pub struct MainPaneParams<'a> {
    pub palette: &'a Palette,
    pub tab: SidebarTab,
    pub has_any_repos: bool,
    pub snapshot: Option<&'a RepoSnapshot>,
    pub branch_rules: &'a [String],
    pub loading_repo: bool,
    pub loading_diff: bool,
    pub diff_mode: DiffDisplayMode,
    pub hide_whitespace: bool,
    pub context_lines: u32,
    pub syntax_highlight: bool,
    pub selected_change: Option<&'a FileChange>,
    pub working_diff: Option<&'a ParsedDiff>,
    pub excluded_diff_lines: &'a HashSet<usize>,
    pub commit_detail: Option<&'a CommitDetail>,
    pub loading_commit_detail: bool,
    pub selected_commit_file: Option<&'a str>,
    pub commit_file_diff: Option<&'a ParsedDiff>,
    pub history_files_width: &'a mut f32,
    pub image_cache: &'a mut ImageTextureCache,
    pub external_editor: &'a str,
    pub banner: Option<&'a BannerMessage>,
}

pub fn show_main_pane(ui: &mut Ui, params: MainPaneParams<'_>) -> Option<MainPaneAction> {
    let mut action = None;
    let p = params.palette;

    if let Some(banner) = params.banner
        && let Some(a) = show_banner(ui, p, banner)
    {
        action = Some(a);
    }

    if !params.has_any_repos {
        return show_welcome_empty_state(ui, p).or(action);
    }

    let Some(snap) = params.snapshot else {
        ui.centered_and_justified(|ui| {
            if params.loading_repo {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.38);
                    ui.spinner();
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("Loading repository status and history...")
                            .color(p.text_secondary)
                            .size(13.0),
                    );
                });
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.38);
                    ui.label(
                        egui::RichText::new("Could not load the selected repository.")
                            .color(p.text)
                            .size(14.0),
                    );
                    ui.add_space(8.0);
                    if ui.button("Retry").clicked() {
                        action = Some(MainPaneAction::RetryRefresh);
                    }
                });
            }
        });
        return action;
    };

    if !params.branch_rules.is_empty() {
        egui::Frame::new()
            .fill(p.box_alt_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .inner_margin(egui::Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Branch protection rules on {}: {}",
                        snap.branch,
                        params.branch_rules.join(", ")
                    ))
                    .size(11.0)
                    .color(p.color_modified),
                );
            });
    }

    match params.tab {
        SidebarTab::Changes => {
            if snap.changes.is_empty() {
                if let Some(a) = show_no_changes_screen(ui, p, snap, params.external_editor) {
                    action = Some(a);
                }
            } else if let Some(change) = params.selected_change {
                let conflict_cnt = snap.conflict_counts.get(&change.path).copied();
                if let Some(a) = show_working_diff_view(
                    ui,
                    p,
                    change,
                    conflict_cnt,
                    params.working_diff,
                    params.excluded_diff_lines,
                    params.loading_diff,
                    params.diff_mode,
                    params.hide_whitespace,
                    params.context_lines,
                    params.syntax_highlight,
                    params.image_cache,
                ) {
                    action = Some(a);
                }
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(60.0);
                    ui.label(
                        egui::RichText::new("Select a changed file from the sidebar to inspect its diff.")
                            .color(p.text_secondary)
                            .size(13.0),
                    );
                });
            }
        }
        SidebarTab::History => {
            if let Some(a) = show_history_detail_view(
                ui,
                p,
                params.commit_detail,
                params.loading_commit_detail,
                params.selected_commit_file,
                params.commit_file_diff,
                params.loading_diff,
                params.diff_mode,
                params.hide_whitespace,
                params.context_lines,
                params.syntax_highlight,
                params.history_files_width,
                params.image_cache,
            ) {
                action = Some(a);
            }
        }
    }

    action
}

fn show_banner(ui: &mut Ui, p: &Palette, banner: &BannerMessage) -> Option<MainPaneAction> {
    let mut action = None;
    let (bg, fg) = if banner.is_error {
        (p.error_bg, p.error_text)
    } else {
        (p.box_alt_bg, p.success_text)
    };
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(egui::Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if banner.is_error {
                    let (ir, _) = ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
                    paint_icon(ui.painter(), Icon::Alert, ir, fg);
                }
                ui.label(egui::RichText::new(&banner.text).color(fg).size(12.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Dismiss").clicked() {
                        action = Some(MainPaneAction::DismissBanner);
                    }
                    if banner.is_error && ui.small_button("Retry").clicked() {
                        action = Some(MainPaneAction::RetryRefresh);
                    }
                });
            });
        });
    action
}

fn show_welcome_empty_state(ui: &mut Ui, p: &Palette) -> Option<MainPaneAction> {
    let mut action = None;
    ui.vertical_centered(|ui| {
        ui.add_space(72.0);
        let (ir, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
        paint_icon(ui.painter(), Icon::Repo, ir, p.text_secondary);
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new("No repositories configured")
                .size(20.0)
                .strong()
                .color(p.text),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("Add an existing Git repository, clone from URL/GitHub, or scan ~/Documents/GitHub.")
                .size(12.5)
                .color(p.text_secondary),
        );
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            let group_w = 430.0;
            let pad = ((ui.available_width() - group_w) * 0.5).max(0.0);
            ui.add_space(pad);
            if primary_button(ui, p, "Add Local Repository").clicked() {
                action = Some(MainPaneAction::OpenAddLocalModal);
            }
            if ui.button("Clone Repository").clicked() {
                action = Some(MainPaneAction::OpenCloneModal);
            }
            if ui.button("Create New").clicked() {
                action = Some(MainPaneAction::OpenCreateRepoModal);
            }
            if ui.button("Scan GitHub Dir").clicked() {
                action = Some(MainPaneAction::ScanGitHubFolder);
            }
        });
    });
    action
}

fn show_no_changes_screen(
    ui: &mut Ui,
    p: &Palette,
    snap: &RepoSnapshot,
    editor: &str,
) -> Option<MainPaneAction> {
    let mut action = None;
    ScrollArea::vertical().show(ui, |ui| {
        let max_w = 540.0_f32.min(ui.available_width() - 40.0).max(280.0);
        let left_margin = ((ui.available_width() - max_w) * 0.5).max(20.0);

        ui.add_space(48.0);
        ui.horizontal(|ui| {
            ui.add_space(left_margin);
            ui.vertical(|ui| {
                ui.set_width(max_w);
                ui.label(
                    egui::RichText::new("No local changes")
                        .size(22.0)
                        .strong()
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "There are no uncommitted changes on branch \"{}\". Here are some friendly suggestions for what to do next.",
                        snap.branch
                    ))
                    .size(12.5)
                    .color(p.text_secondary),
                );
                ui.add_space(20.0);

                if snap.remote_url.is_none() {
                    if no_changes_action_row(
                        ui,
                        p,
                        Icon::ArrowUp,
                        "Publish this repository to GitHub",
                        "Create a GitHub repository and push your local branch.",
                        "Publish repository",
                    ) {
                        action = Some(MainPaneAction::OpenPublishModal);
                    }
                    ui.add_space(10.0);
                }

                if no_changes_action_row(
                    ui,
                    p,
                    Icon::Code,
                    "Open this repository in your external editor",
                    &format!("Launch \"{editor}\" at {}", snap.repo_path.display()),
                    &format!("Open in {editor}"),
                ) {
                    action = Some(MainPaneAction::OpenInEditor);
                }

                ui.add_space(10.0);
                if no_changes_action_row(
                    ui,
                    p,
                    Icon::Folder,
                    "View the files of your repository in Finder",
                    "Inspect files directly in the system file manager.",
                    "Show in Finder",
                ) {
                    action = Some(MainPaneAction::OpenInFinder);
                }

                ui.add_space(10.0);
                if no_changes_action_row(
                    ui,
                    p,
                    Icon::Terminal,
                    "Open a terminal at this repository",
                    "Run custom Git or build commands in Terminal.",
                    "Open in Terminal",
                ) {
                    action = Some(MainPaneAction::OpenInTerminal);
                }

                if let Some(url) = snap.github_web_url() {
                    ui.add_space(10.0);
                    if no_changes_action_row(
                        ui,
                        p,
                        Icon::ExternalLink,
                        "View the repository page on GitHub",
                        &url,
                        "View on GitHub",
                    ) {
                        action = Some(MainPaneAction::OpenOnGitHub(url));
                    }
                }
            });
        });
    });
    action
}

fn no_changes_action_row(
    ui: &mut Ui,
    p: &Palette,
    icon: Icon,
    title: &str,
    subtitle: &str,
    button_text: &str,
) -> bool {
    let mut clicked = false;
    egui::Frame::new()
        .fill(p.box_alt_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(egui::CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                paint_icon(ui.painter(), icon, ir, p.text_secondary);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 150.0).max(140.0));
                    ui.label(egui::RichText::new(title).size(13.0).strong().color(p.text));
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(subtitle)
                                .size(11.5)
                                .color(p.text_secondary),
                        )
                        .truncate(),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(button_text).clicked() {
                        clicked = true;
                    }
                });
            });
        });
    clicked
}

#[allow(clippy::too_many_arguments)]
fn show_working_diff_view(
    ui: &mut Ui,
    p: &Palette,
    change: &FileChange,
    conflict_count: Option<usize>,
    diff: Option<&ParsedDiff>,
    excluded_lines: &HashSet<usize>,
    loading: bool,
    diff_mode: DiffDisplayMode,
    hide_whitespace: bool,
    context_lines: u32,
    syntax_highlight: bool,
    image_cache: &mut ImageTextureCache,
) -> Option<MainPaneAction> {
    let mut action = None;

    egui::Frame::new()
        .fill(p.box_alt_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (br, br_resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                paint_status_badge(
                    ui.painter(),
                    br,
                    change.status.short_badge(),
                    status_color(p, change.status),
                );
                br_resp.on_hover_text(change.status.label());
                let title = if let Some(ref old) = change.old_path {
                    format!("{old} -> {}", change.path)
                } else {
                    change.path.clone()
                };
                ui.add(
                    egui::Label::new(egui::RichText::new(title).size(12.0).strong().color(p.text))
                        .truncate(),
                );

                if let Some(d) = diff
                    && !d.is_binary
                {
                    ui.label(
                        egui::RichText::new(format!("+{}", d.additions))
                            .size(11.0)
                            .color(p.color_new),
                    );
                    ui.label(
                        egui::RichText::new(format!("-{}", d.deletions))
                            .size(11.0)
                            .color(p.color_deleted),
                    );
                    if !excluded_lines.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("({} partial excluded)", excluded_lines.len()))
                                .size(10.5)
                                .color(p.color_modified),
                        );
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("Discard")
                        .on_hover_text("Discard local changes in this file")
                        .clicked()
                    {
                        action = Some(MainPaneAction::RequestDiscardChange(change.clone()));
                    }
                    if let Some(a) = show_diff_mode_toggle(ui, p, diff_mode) {
                        action = Some(a);
                    }
                    let ctx_lbl = if context_lines >= 500 {
                        "Ctx: All".to_string()
                    } else {
                        format!("Ctx: {context_lines}")
                    };
                    if ui
                        .small_button(ctx_lbl)
                        .on_hover_text("Cycle diff context lines (3 / 15 / All)")
                        .clicked()
                    {
                        action = Some(MainPaneAction::CycleContextLines);
                    }
                    let ws_btn = egui::Button::new(
                        egui::RichText::new("No WS")
                            .size(11.0)
                            .color(if hide_whitespace { p.button_text } else { p.text }),
                    )
                    .fill(if hide_whitespace {
                        p.button_bg
                    } else {
                        p.secondary_btn_bg
                    });
                    if ui
                        .add(ws_btn)
                        .on_hover_text("Hide whitespace changes (git diff -w)")
                        .clicked()
                    {
                        action = Some(MainPaneAction::ToggleHideWhitespace);
                    }
                });
            });
        });

    if change.status == FileStatus::Conflicted {
        egui::Frame::new()
            .fill(p.error_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Conflicted file ({} conflict marker{}):",
                            conflict_count.unwrap_or(1),
                            if conflict_count == Some(1) { "" } else { "s" }
                        ))
                        .size(11.5)
                        .strong()
                        .color(p.error_text),
                    );
                    if ui.small_button("Open in Editor").clicked() {
                        action = Some(MainPaneAction::OpenInEditor);
                    }
                    if ui.small_button("Use Ours").clicked() {
                        action = Some(MainPaneAction::ResolveConflict {
                            path: change.path.clone(),
                            strategy: ConflictStrategy::Ours,
                        });
                    }
                    if ui.small_button("Use Theirs").clicked() {
                        action = Some(MainPaneAction::ResolveConflict {
                            path: change.path.clone(),
                            strategy: ConflictStrategy::Theirs,
                        });
                    }
                    if ui.small_button("Mark Resolved").clicked() {
                        action = Some(MainPaneAction::ResolveConflict {
                            path: change.path.clone(),
                            strategy: ConflictStrategy::MarkResolved,
                        });
                    }
                });
            });
    }

    if loading {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.spinner();
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(format!("Loading diff for {}...", change.path))
                    .size(12.0)
                    .color(p.text_secondary),
            );
        });
        return action;
    }

    let Some(parsed) = diff else {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(
                egui::RichText::new("No diff loaded.")
                    .size(12.0)
                    .color(p.text_secondary),
            );
        });
        return action;
    };

    let allow_partial = change.status != FileStatus::Untracked && !parsed.is_binary;
    if let Some(a) = render_parsed_diff(
        ui,
        p,
        parsed,
        diff_mode,
        syntax_highlight,
        if allow_partial {
            Some(excluded_lines)
        } else {
            None
        },
        image_cache,
    ) {
        action = Some(a);
    }

    action
}

#[allow(clippy::too_many_arguments)]
fn show_history_detail_view(
    ui: &mut Ui,
    p: &Palette,
    detail: Option<&CommitDetail>,
    loading_detail: bool,
    selected_file: Option<&str>,
    file_diff: Option<&ParsedDiff>,
    loading_diff: bool,
    diff_mode: DiffDisplayMode,
    hide_whitespace: bool,
    context_lines: u32,
    syntax_highlight: bool,
    history_files_width: &mut f32,
    image_cache: &mut ImageTextureCache,
) -> Option<MainPaneAction> {
    let mut action = None;

    if loading_detail {
        ui.vertical_centered(|ui| {
            ui.add_space(50.0);
            ui.spinner();
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Loading commit details...")
                    .size(12.5)
                    .color(p.text_secondary),
            );
        });
        return action;
    }

    let Some(det) = detail else {
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            ui.label(
                egui::RichText::new("Select a commit from the History tab to inspect its changes.")
                    .size(13.0)
                    .color(p.text_secondary),
            );
        });
        return action;
    };

    egui::Frame::new()
        .fill(p.box_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(&det.commit.summary)
                    .size(15.0)
                    .strong()
                    .color(p.text),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(&det.commit.author_name)
                        .size(12.0)
                        .strong()
                        .color(p.text),
                );
                ui.label(
                    egui::RichText::new(&det.commit.relative_date)
                        .size(11.5)
                        .color(p.text_secondary),
                );
                if ui
                    .small_button(
                        egui::RichText::new(&det.commit.short_sha)
                            .monospace()
                            .size(11.0),
                    )
                    .on_hover_text("Copy full commit SHA")
                    .clicked()
                {
                    action = Some(MainPaneAction::CopySha(det.commit.sha.clone()));
                }
                ui.label(
                    egui::RichText::new(format!("{} files changed", det.files.len()))
                        .size(11.5)
                        .color(p.text_secondary),
                );
                ui.label(
                    egui::RichText::new(format!("+{}", det.total_additions))
                        .size(11.5)
                        .color(p.color_new),
                );
                ui.label(
                    egui::RichText::new(format!("-{}", det.total_deletions))
                        .size(11.5)
                        .color(p.color_deleted),
                );
                for tag in &det.commit.tags {
                    egui::Frame::new()
                        .fill(p.tab_count_bg)
                        .corner_radius(egui::CornerRadius::same(4))
                        .inner_margin(egui::Margin::symmetric(5, 1))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(tag).size(10.5).color(p.tab_count_text));
                        });
                }
            });

            if !det.commit.body.is_empty() {
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(p.box_alt_bg)
                    .corner_radius(egui::CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(&det.commit.body)
                                .size(11.5)
                                .color(p.text_secondary),
                        );
                    });
            }
        });

    let avail = ui.available_rect_before_wrap();
    let files_w = (*history_files_width).clamp(150.0, (avail.width() * 0.45).max(160.0));
    let files_rect = Rect::from_min_size(avail.min, vec2(files_w, avail.height()));
    let sep_rect = Rect::from_min_size(pos2(files_rect.right(), avail.top()), vec2(4.0, avail.height()));
    let diff_rect = Rect::from_min_max(pos2(sep_rect.right(), avail.top()), avail.max);

    ui.allocate_rect(avail, Sense::hover());

    let sep_resp = ui
        .interact(sep_rect, ui.make_persistent_id("hist-split-sep"), Sense::drag())
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    if sep_resp.dragged() {
        *history_files_width = (*history_files_width + sep_resp.drag_delta().x).clamp(150.0, 480.0);
    }
    ui.painter().line_segment(
        [
            pos2(sep_rect.center().x, sep_rect.top()),
            pos2(sep_rect.center().x, sep_rect.bottom()),
        ],
        Stroke::new(1.0_f32, p.border),
    );

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(files_rect), |ui| {
        ui.painter().rect_filled(files_rect, 0.0, p.box_bg);
        ScrollArea::vertical()
            .id_salt("commit-files-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for f in &det.files {
                    let is_sel = selected_file == Some(f.path.as_str());
                    let row_h = 28.0;
                    let (r, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                    let painter = ui.painter();
                    let bg = if is_sel {
                        p.selected_active_bg
                    } else if resp.hovered() {
                        p.hover_bg
                    } else {
                        Color32::TRANSPARENT
                    };
                    painter.rect_filled(r, 0.0, bg);
                    let fg = if is_sel { p.selected_active_text } else { p.text };

                    let br = Rect::from_center_size(pos2(r.right() - 14.0, r.center().y), vec2(15.0, 15.0));
                    paint_status_badge(
                        painter,
                        br,
                        f.status.short_badge(),
                        if is_sel {
                            p.selected_active_text
                        } else {
                            status_color(p, f.status)
                        },
                    );
                    let clip = Rect::from_min_max(pos2(r.left() + 8.0, r.top()), pos2(r.right() - 26.0, r.bottom()));
                    painter.with_clip_rect(clip).text(
                        pos2(r.left() + 8.0, r.center().y),
                        Align2::LEFT_CENTER,
                        &f.path,
                        FontId::proportional(11.5),
                        fg,
                    );
                    if resp.clicked() {
                        action = Some(MainPaneAction::SelectCommitFile(f.path.clone()));
                    }
                }
            });
    });

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(diff_rect), |ui| {
        if let Some(path) = selected_file {
            egui::Frame::new()
                .fill(p.box_alt_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .inner_margin(egui::Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(path).size(12.0).strong().color(p.text),
                            )
                            .truncate(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(a) = show_diff_mode_toggle(ui, p, diff_mode) {
                                action = Some(a);
                            }
                            let ctx_lbl = if context_lines >= 500 {
                                "Ctx: All".to_string()
                            } else {
                                format!("Ctx: {context_lines}")
                            };
                            if ui.small_button(ctx_lbl).clicked() {
                                action = Some(MainPaneAction::CycleContextLines);
                            }
                            if ui
                                .selectable_label(hide_whitespace, egui::RichText::new("No WS").size(11.0))
                                .clicked()
                            {
                                action = Some(MainPaneAction::ToggleHideWhitespace);
                            }
                        });
                    });
                });

            if loading_diff {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("Loading file diff...")
                            .size(12.0)
                            .color(p.text_secondary),
                    );
                });
            } else if let Some(parsed) = file_diff
                && let Some(a) =
                    render_parsed_diff(ui, p, parsed, diff_mode, syntax_highlight, None, image_cache)
            {
                action = Some(match a {
                    MainPaneAction::LoadFullWorkingDiff => {
                        MainPaneAction::LoadFullCommitDiff(det.commit.sha.clone(), path.to_string())
                    }
                    other => other,
                });
            }
        } else {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label(
                    egui::RichText::new("Select a file from this commit to view its diff.")
                        .size(12.0)
                        .color(p.text_secondary),
                );
            });
        }
    });

    action
}

fn show_diff_mode_toggle(
    ui: &mut Ui,
    p: &Palette,
    current: DiffDisplayMode,
) -> Option<MainPaneAction> {
    let mut action = None;
    let split_active = current == DiffDisplayMode::Split;
    let unified_active = !split_active;

    let split_btn = egui::Button::new(
        egui::RichText::new("Split")
            .size(11.0)
            .color(if split_active { p.button_text } else { p.text }),
    )
    .fill(if split_active {
        p.button_bg
    } else {
        p.secondary_btn_bg
    });
    let unified_btn = egui::Button::new(
        egui::RichText::new("Unified")
            .size(11.0)
            .color(if unified_active { p.button_text } else { p.text }),
    )
    .fill(if unified_active {
        p.button_bg
    } else {
        p.secondary_btn_bg
    });

    if ui.add(split_btn).clicked() && !split_active {
        action = Some(MainPaneAction::SetDiffMode(DiffDisplayMode::Split));
    }
    if ui.add(unified_btn).clicked() && !unified_active {
        action = Some(MainPaneAction::SetDiffMode(DiffDisplayMode::Unified));
    }
    action
}

fn render_parsed_diff(
    ui: &mut Ui,
    p: &Palette,
    diff: &ParsedDiff,
    mode: DiffDisplayMode,
    syntax_highlight: bool,
    excluded_lines: Option<&HashSet<usize>>,
    image_cache: &mut ImageTextureCache,
) -> Option<MainPaneAction> {
    let mut action = None;

    if let Some(ref img_data) = diff.image_diff {
        render_image_diff(ui, p, &diff.path, img_data, image_cache);
        return None;
    }

    if let Some(ref notice) = diff.notice {
        egui::Frame::new()
            .fill(p.box_alt_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(notice).size(12.0).color(p.text_secondary));
                    if diff.is_truncated && ui.button("Show full diff").clicked() {
                        action = Some(MainPaneAction::LoadFullWorkingDiff);
                    }
                });
            });
    }

    if diff.hunks.is_empty() {
        return action;
    }

    let lang = if syntax_highlight {
        SyntaxLang::from_path(&diff.path)
    } else {
        SyntaxLang::Plain
    };

    match mode {
        DiffDisplayMode::Unified => {
            if let Some(a) = render_unified_diff(ui, p, diff, lang, excluded_lines) {
                action = Some(a);
            }
        }
        DiffDisplayMode::Split => render_split_diff(ui, p, diff, lang),
    }

    action
}

fn render_image_diff(
    ui: &mut Ui,
    p: &Palette,
    path: &str,
    data: &ImageDiffData,
    cache: &mut ImageTextureCache,
) {
    cache.ensure(ui.ctx(), path, data);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        if ui
            .selectable_label(cache.mode == ImageDiffMode::TwoUp, "2-up")
            .clicked()
        {
            cache.mode = ImageDiffMode::TwoUp;
        }
        if data.old_image.is_some()
            && data.new_image.is_some()
            && ui
                .selectable_label(cache.mode == ImageDiffMode::Swipe, "Swipe")
                .clicked()
        {
            cache.mode = ImageDiffMode::Swipe;
        }
        if cache.mode == ImageDiffMode::Swipe {
            ui.add(egui::Slider::new(&mut cache.swipe_pos, 0.0..=1.0).text("Split"));
        }
    });
    ui.add_space(8.0);

    ScrollArea::both().show(ui, |ui| {
        let max_side = ((ui.available_width() - 48.0) * 0.48).clamp(180.0, 520.0);
        match cache.mode {
            ImageDiffMode::TwoUp => {
                ui.horizontal_top(|ui| {
                    ui.add_space(12.0);
                    if let (Some(frame), Some(tex)) = (&data.old_image, &cache.old_tex) {
                        paint_image_card(ui, p, "Deleted / Previous", p.color_deleted, frame, tex, max_side);
                    }
                    if let (Some(frame), Some(tex)) = (&data.new_image, &cache.new_tex) {
                        paint_image_card(ui, p, "Added / Current", p.color_new, frame, tex, max_side);
                    }
                });
            }
            ImageDiffMode::Swipe => {
                if let (Some(old_tex), Some(new_tex)) = (&cache.old_tex, &cache.new_tex) {
                    let size = old_tex.size_vec2().max(new_tex.size_vec2());
                    let scale = (max_side * 1.6 / size.x.max(size.y).max(1.0)).min(1.0);
                    let display_sz = size * scale;
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        let (rect, _) = ui.allocate_exact_size(display_sz, Sense::hover());
                        let split_x = rect.left() + rect.width() * cache.swipe_pos;
                        let uv_full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                        ui.painter()
                            .with_clip_rect(Rect::from_min_max(rect.min, pos2(split_x, rect.bottom())))
                            .image(old_tex.id(), rect, uv_full, Color32::WHITE);
                        ui.painter()
                            .with_clip_rect(Rect::from_min_max(pos2(split_x, rect.top()), rect.max))
                            .image(new_tex.id(), rect, uv_full, Color32::WHITE);
                        ui.painter().line_segment(
                            [pos2(split_x, rect.top()), pos2(split_x, rect.bottom())],
                            Stroke::new(2.0_f32, p.focus),
                        );
                    });
                }
            }
        }
    });
}

fn paint_image_card(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    accent: Color32,
    frame: &ImageFrame,
    tex: &TextureHandle,
    max_side: f32,
) {
    egui::Frame::new()
        .fill(p.box_alt_bg)
        .stroke(Stroke::new(1.0_f32, accent))
        .corner_radius(egui::CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(title).size(11.5).strong().color(accent));
            ui.label(
                egui::RichText::new(format!(
                    "{}x{} px ({:.1} KB)",
                    frame.width,
                    frame.height,
                    frame.bytes as f64 / 1024.0
                ))
                .size(10.5)
                .color(p.text_secondary),
            );
            ui.add_space(6.0);
            let sz = tex.size_vec2();
            let scale = (max_side / sz.x.max(sz.y).max(1.0)).min(1.0);
            ui.image((tex.id(), sz * scale));
        });
}

enum UnifiedRow<'a> {
    Hunk(&'a str, Vec<usize>),
    Line(&'a DiffLine),
}

fn render_unified_diff(
    ui: &mut Ui,
    p: &Palette,
    diff: &ParsedDiff,
    lang: SyntaxLang,
    excluded_lines: Option<&HashSet<usize>>,
) -> Option<MainPaneAction> {
    let mut action = None;
    let mut rows = Vec::new();
    for hunk in &diff.hunks {
        let hunk_line_ids: Vec<usize> = hunk
            .lines
            .iter()
            .filter(|l| matches!(l.kind, DiffLineKind::Add | DiffLineKind::Delete))
            .map(|l| l.id)
            .collect();
        rows.push(UnifiedRow::Hunk(&hunk.header, hunk_line_ids));
        for line in &hunk.lines {
            rows.push(UnifiedRow::Line(line));
        }
    }

    let row_h = 19.0;
    let partial_w = if excluded_lines.is_some() { 22.0 } else { 0.0 };
    let gutter_w = 46.0;
    let font_mono = FontId::monospace(11.5);

    ScrollArea::both()
        .id_salt(("unified-diff", &diff.path))
        .auto_shrink([false, false])
        .show_rows(ui, row_h, rows.len(), |ui, range| {
            let content_w = ui.available_width().max(700.0);
            for idx in range {
                let (rect, _) = ui.allocate_exact_size(vec2(content_w, row_h), Sense::hover());
                match &rows[idx] {
                    UnifiedRow::Hunk(header, hunk_ids) => {
                        let g_rect = Rect::from_min_size(rect.min, vec2(partial_w + gutter_w * 2.0, row_h));
                        let code_rect = Rect::from_min_max(pos2(g_rect.right(), rect.top()), rect.max);
                        ui.painter().rect_filled(g_rect, 0.0, p.diff_hunk_gutter_bg);
                        ui.painter().rect_filled(code_rect, 0.0, p.diff_hunk_bg);
                        ui.painter().line_segment(
                            [pos2(g_rect.right(), rect.top()), pos2(g_rect.right(), rect.bottom())],
                            Stroke::new(1.0_f32, p.diff_gutter_border),
                        );

                        if let Some(excl) = excluded_lines
                            && !hunk_ids.is_empty()
                        {
                            let all_included = hunk_ids.iter().all(|id| !excl.contains(id));
                            let cb_rect = Rect::from_center_size(
                                pos2(rect.left() + 11.0, rect.center().y),
                                vec2(12.0, 12.0),
                            );
                            let resp = ui
                                .interact(
                                    cb_rect.expand(3.0),
                                    ui.make_persistent_id(("hunk-cb", idx)),
                                    Sense::click(),
                                )
                                .on_hover_text("Include or exclude this hunk in commit");
                            paint_mini_checkbox(ui.painter(), p, cb_rect, all_included);
                            if resp.clicked() {
                                action = Some(MainPaneAction::ToggleDiffHunk(
                                    hunk_ids.clone(),
                                    !all_included,
                                ));
                            }
                        }

                        ui.painter().text(
                            pos2(code_rect.left() + 8.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            *header,
                            font_mono.clone(),
                            p.diff_hunk_text,
                        );
                    }
                    UnifiedRow::Line(line) => {
                        let is_changeable = matches!(line.kind, DiffLineKind::Add | DiffLineKind::Delete);
                        let is_excluded = excluded_lines.is_some_and(|e| e.contains(&line.id));
                        let (mut row_bg, mut gutter_bg, inner_bg, sign) = line_colors(p, line.kind);
                        if is_excluded {
                            row_bg = p.background;
                            gutter_bg = p.diff_gutter_bg;
                        }

                        let cb_col = Rect::from_min_size(rect.min, vec2(partial_w, row_h));
                        let old_g = Rect::from_min_size(pos2(cb_col.right(), rect.top()), vec2(gutter_w, row_h));
                        let new_g = Rect::from_min_size(pos2(old_g.right(), rect.top()), vec2(gutter_w, row_h));
                        let code_r = Rect::from_min_max(pos2(new_g.right(), rect.top()), rect.max);

                        if partial_w > 0.0 {
                            ui.painter().rect_filled(cb_col, 0.0, gutter_bg);
                        }
                        ui.painter().rect_filled(old_g, 0.0, gutter_bg);
                        ui.painter().rect_filled(new_g, 0.0, gutter_bg);
                        ui.painter().rect_filled(code_r, 0.0, row_bg);
                        ui.painter().line_segment(
                            [pos2(new_g.right(), rect.top()), pos2(new_g.right(), rect.bottom())],
                            Stroke::new(1.0_f32, p.diff_gutter_border),
                        );

                        if excluded_lines.is_some() && is_changeable {
                            let cb_rect = Rect::from_center_size(
                                pos2(rect.left() + 11.0, rect.center().y),
                                vec2(11.0, 11.0),
                            );
                            let resp = ui
                                .interact(
                                    Rect::from_min_max(rect.min, pos2(new_g.right(), rect.bottom())),
                                    ui.make_persistent_id(("line-cb", line.id)),
                                    Sense::click(),
                                )
                                .on_hover_text("Toggle line inclusion in commit");
                            paint_mini_checkbox(ui.painter(), p, cb_rect, !is_excluded);
                            if resp.clicked() {
                                action = Some(MainPaneAction::ToggleDiffLine(line.id));
                            }
                        }

                        if let Some(n) = line.old_lineno {
                            ui.painter().text(
                                pos2(old_g.right() - 6.0, rect.center().y),
                                Align2::RIGHT_CENTER,
                                n.to_string(),
                                font_mono.clone(),
                                p.diff_lineno,
                            );
                        }
                        if let Some(n) = line.new_lineno {
                            ui.painter().text(
                                pos2(new_g.right() - 6.0, rect.center().y),
                                Align2::RIGHT_CENTER,
                                n.to_string(),
                                font_mono.clone(),
                                p.diff_lineno,
                            );
                        }

                        let fg = if is_excluded {
                            p.text_secondary
                        } else {
                            p.diff_text
                        };
                        ui.painter().text(
                            pos2(code_r.left() + 6.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            sign,
                            font_mono.clone(),
                            fg,
                        );

                        let job = build_highlighted_line_job(
                            &line.text,
                            line.highlight.as_ref(),
                            lang,
                            p.is_dark,
                            font_mono.clone(),
                            fg,
                            if is_excluded {
                                Color32::TRANSPARENT
                            } else {
                                inner_bg
                            },
                        );
                        let galley = ui.painter().layout_job(job);
                        let ty = rect.center().y - galley.size().y * 0.5;
                        ui.painter()
                            .with_clip_rect(code_r)
                            .galley(pos2(code_r.left() + 18.0, ty), galley, fg);
                    }
                }
            }
        });

    action
}

fn paint_mini_checkbox(painter: &egui::Painter, p: &Palette, rect: Rect, checked: bool) {
    if checked {
        painter.rect_filled(rect, 2.0, p.button_bg);
        paint_icon(painter, Icon::Check, rect.shrink(1.5), Color32::WHITE);
    } else {
        painter.rect_stroke(
            rect,
            2.0,
            Stroke::new(1.0_f32, p.border_contrast),
            egui::StrokeKind::Inside,
        );
    }
}

fn render_split_diff(ui: &mut Ui, p: &Palette, diff: &ParsedDiff, lang: SyntaxLang) {
    let rows: Vec<SplitRow> = diff.to_split_rows();
    let row_h = 19.0;
    let gutter_w = 42.0;
    let font_mono = FontId::monospace(11.5);

    ScrollArea::vertical()
        .id_salt(("split-diff", &diff.path))
        .auto_shrink([false, false])
        .show_rows(ui, row_h, rows.len(), |ui, range| {
            let total_w = ui.available_width().max(500.0);
            let half_w = total_w * 0.5;

            for idx in range {
                let row = &rows[idx];
                let (rect, _) = ui.allocate_exact_size(vec2(total_w, row_h), Sense::hover());
                let painter = ui.painter();

                if row.is_hunk_header {
                    painter.rect_filled(rect, 0.0, p.diff_hunk_bg);
                    if let Some(ref h) = row.hunk_header {
                        painter.text(
                            pos2(rect.left() + 10.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            h,
                            font_mono.clone(),
                            p.diff_hunk_text,
                        );
                    }
                    continue;
                }

                let left_rect = Rect::from_min_size(rect.min, vec2(half_w, row_h));
                let right_rect = Rect::from_min_size(
                    pos2(rect.left() + half_w, rect.top()),
                    vec2(total_w - half_w, row_h),
                );

                paint_split_cell(painter, p, left_rect, gutter_w, row.left.as_ref(), true, lang, &font_mono);
                paint_split_cell(painter, p, right_rect, gutter_w, row.right.as_ref(), false, lang, &font_mono);
                painter.line_segment(
                    [pos2(left_rect.right(), rect.top()), pos2(left_rect.right(), rect.bottom())],
                    Stroke::new(1.0_f32, p.diff_gutter_border),
                );
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn paint_split_cell(
    painter: &egui::Painter,
    p: &Palette,
    cell: Rect,
    gutter_w: f32,
    line: Option<&DiffLine>,
    is_left: bool,
    lang: SyntaxLang,
    font_mono: &FontId,
) {
    let g_rect = Rect::from_min_size(cell.min, vec2(gutter_w, cell.height()));
    let code_rect = Rect::from_min_max(pos2(g_rect.right(), cell.top()), cell.max);

    let Some(line) = line else {
        painter.rect_filled(g_rect, 0.0, p.diff_empty_bg);
        painter.rect_filled(code_rect, 0.0, p.diff_empty_bg);
        painter.line_segment(
            [pos2(g_rect.right(), cell.top()), pos2(g_rect.right(), cell.bottom())],
            Stroke::new(1.0_f32, p.diff_gutter_border),
        );
        return;
    };

    let (row_bg, gutter_bg, inner_bg, sign) = line_colors(p, line.kind);
    painter.rect_filled(g_rect, 0.0, gutter_bg);
    painter.rect_filled(code_rect, 0.0, row_bg);
    painter.line_segment(
        [pos2(g_rect.right(), cell.top()), pos2(g_rect.right(), cell.bottom())],
        Stroke::new(1.0_f32, p.diff_gutter_border),
    );

    let lineno = if is_left { line.old_lineno } else { line.new_lineno };
    if let Some(n) = lineno {
        painter.text(
            pos2(g_rect.right() - 6.0, cell.center().y),
            Align2::RIGHT_CENTER,
            n.to_string(),
            font_mono.clone(),
            p.diff_lineno,
        );
    }

    painter.text(
        pos2(code_rect.left() + 4.0, cell.center().y),
        Align2::LEFT_CENTER,
        sign,
        font_mono.clone(),
        p.diff_text,
    );

    let job = build_highlighted_line_job(
        &line.text,
        line.highlight.as_ref(),
        lang,
        p.is_dark,
        font_mono.clone(),
        p.diff_text,
        inner_bg,
    );
    let galley = painter.layout_job(job);
    let ty = cell.center().y - galley.size().y * 0.5;
    painter
        .with_clip_rect(code_rect)
        .galley(pos2(code_rect.left() + 14.0, ty), galley, p.diff_text);
}

fn line_colors(p: &Palette, kind: DiffLineKind) -> (Color32, Color32, Color32, &'static str) {
    match kind {
        DiffLineKind::Add => (p.diff_add_bg, p.diff_add_gutter_bg, p.diff_add_inner_bg, "+"),
        DiffLineKind::Delete => (p.diff_del_bg, p.diff_del_gutter_bg, p.diff_del_inner_bg, "-"),
        DiffLineKind::Context => (p.background, p.diff_gutter_bg, Color32::TRANSPARENT, " "),
        DiffLineKind::NoNewline => (p.box_alt_bg, p.diff_gutter_bg, Color32::TRANSPARENT, "\\"),
    }
}

fn build_highlighted_line_job(
    text: &str,
    highlight: Option<&crate::git::diff::InlineRange>,
    lang: SyntaxLang,
    is_dark: bool,
    font_id: FontId,
    fg: Color32,
    inner_bg: Color32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let hl_range = highlight.filter(|hl| {
        hl.start < hl.end
            && hl.end <= text.len()
            && text.is_char_boundary(hl.start)
            && text.is_char_boundary(hl.end)
            && inner_bg != Color32::TRANSPARENT
    });

    for (start, end, tok_kind) in tokenize_line(text, lang) {
        let color = token_color(tok_kind, is_dark, fg);
        if let Some(hl) = hl_range {
            // Split syntax token around inline diff highlight boundary when overlapping.
            let segs = [
                (start, end.min(hl.start), Color32::TRANSPARENT),
                (start.max(hl.start), end.min(hl.end), inner_bg),
                (start.max(hl.end), end, Color32::TRANSPARENT),
            ];
            for (s, e, bg) in segs {
                if s < e && text.is_char_boundary(s) && text.is_char_boundary(e) {
                    job.append(
                        &text[s..e],
                        0.0,
                        TextFormat {
                            font_id: font_id.clone(),
                            color,
                            background: bg,
                            ..Default::default()
                        },
                    );
                }
            }
        } else if start < end {
            job.append(
                &text[start..end],
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color,
                    ..Default::default()
                },
            );
        }
    }
    job
}

fn primary_button(ui: &mut Ui, p: &Palette, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(label).color(p.button_text).strong())
            .fill(p.button_bg)
            .stroke(Stroke::NONE)
            .corner_radius(egui::CornerRadius::same(RADIUS)),
    )
}
