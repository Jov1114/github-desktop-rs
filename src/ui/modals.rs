use std::path::PathBuf;
use std::process::Command;

use egui::{Align2, Area, Frame, Id, Order, Sense, Stroke, TextEdit, Ui, vec2};

use crate::config::{AppConfig, DiffDisplayMode, ThemeMode, is_git_repo};
use crate::git::models::{
    BranchInfo, ConflictStrategy, FileChange, MergeState, RepoGitConfig, RepoSnapshot, SecretHit,
};
use crate::github::RemoteRepo;
use crate::menu::SHORTCUT_GROUPS;
use crate::theme::{Palette, RADIUS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloneTab {
    #[default]
    GitHub,
    Url,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepoSettingsTab {
    #[default]
    Remote,
    GitIgnore,
    GitConfig,
    Lfs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrefsTab {
    #[default]
    Appearance,
    Accounts,
    Integrations,
}

#[derive(Debug, Clone)]
pub enum ActiveModal {
    None,
    AddLocalRepo {
        path: String,
        error: Option<String>,
    },
    CloneRepo {
        tab: CloneTab,
        repo_filter: String,
        url: String,
        parent_dir: String,
        folder_name: String,
        error: Option<String>,
    },
    CreateRepo {
        name: String,
        parent_dir: String,
        initial_branch: String,
        create_readme: bool,
        error: Option<String>,
    },
    PublishRepo {
        name: String,
        description: String,
        private: bool,
    },
    CreateBranch {
        name: String,
        start_point: Option<String>,
        error: Option<String>,
    },
    CreateTag {
        sha: String,
        name: String,
    },
    RenameBranch {
        old_name: String,
        new_name: String,
        error: Option<String>,
    },
    ConfirmDeleteBranch {
        name: String,
        force: bool,
    },
    BranchSwitchGuard {
        target_branch: String,
        is_remote: bool,
    },
    MergeBranch {
        filter: String,
        selected: Option<String>,
    },
    RebaseBranch {
        filter: String,
        selected: Option<String>,
    },
    MergeConflicts,
    PushRejected {
        branch: String,
        raw_error: String,
    },
    SecretScanWarning {
        hits: Vec<SecretHit>,
    },
    CreateWorktree {
        branch: String,
        path: String,
        create_new_branch: bool,
    },
    RepoSettings {
        tab: RepoSettingsTab,
        draft: RepoGitConfig,
        lfs_pattern_input: String,
    },
    ConfirmDiscard {
        files: Vec<FileChange>,
        is_all: bool,
    },
    Preferences {
        tab: PrefsTab,
        token_input: String,
        api_base_input: String,
        rss_mb: Option<f64>,
    },
    KeyboardShortcuts,
}

#[derive(Debug, Clone)]
pub enum ModalAction {
    Close,
    ConfirmAddLocal(PathBuf),
    ConfirmClone {
        url: String,
        destination: PathBuf,
    },
    ConfirmCreateRepo {
        path: PathBuf,
        initial_branch: String,
        create_readme: bool,
    },
    ConfirmPublishRepo {
        name: String,
        description: String,
        private: bool,
    },
    ConfirmCreateBranch {
        name: String,
        start_point: Option<String>,
    },
    ConfirmCreateTag {
        sha: String,
        name: String,
    },
    ConfirmRenameBranch {
        old_name: String,
        new_name: String,
    },
    ConfirmDeleteBranch {
        name: String,
        force: bool,
    },
    ConfirmBranchSwitch {
        branch: String,
        is_remote: bool,
        stash_first: bool,
    },
    ConfirmMergeBranch(String),
    ConfirmRebaseBranch(String),
    ResolveConflict {
        path: String,
        strategy: ConflictStrategy,
    },
    OpenFileInEditor,
    ContinueMergeOrRebase,
    AbortMergeOrRebase,
    PullBeforePush,
    ConfirmForcePush(String),
    ConfirmCommitBypassSecrets,
    ConfirmCreateWorktree {
        path: PathBuf,
        branch: String,
        create_new_branch: bool,
    },
    SaveRepoSettings(RepoGitConfig),
    TrackLfsPattern(String),
    ConfirmDiscard(Vec<FileChange>),
    GitHubSignIn {
        api_base: String,
        token: String,
    },
    GitHubSignInFromGhCli {
        api_base: String,
    },
    GitHubSignOut,
    RefreshGitHubRepos,
    InstallCliTool,
    UpdatePreferences {
        theme: ThemeMode,
        diff_mode: DiffDisplayMode,
        editor: String,
        syntax_highlight: bool,
        notifications_enabled: bool,
        auto_watch: bool,
    },
}

pub fn measure_process_rss_mb() -> Option<f64> {
    let pid = std::process::id().to_string();
    let out = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
        .ok()?;
    let kb: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    Some(kb / 1024.0)
}

#[allow(clippy::too_many_arguments)]
pub fn show_modal(
    ctx: &egui::Context,
    p: &Palette,
    modal: &mut ActiveModal,
    config: &AppConfig,
    snapshot: Option<&RepoSnapshot>,
    remote_repos: &[RemoteRepo],
    loading_remote_repos: bool,
) -> Option<ModalAction> {
    if matches!(modal, ActiveModal::None) {
        return None;
    }

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(ModalAction::Close);
    }

    let screen = ctx.screen_rect();
    let mut scrim_clicked = false;
    Area::new(Id::new("modal-scrim"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, 0.0, p.overlay_scrim);
            if resp.clicked() {
                scrim_clicked = true;
            }
        });
    if scrim_clicked {
        return Some(ModalAction::Close);
    }

    let mut action = None;
    let base_w: f32 = match modal {
        ActiveModal::KeyboardShortcuts
        | ActiveModal::RepoSettings { .. }
        | ActiveModal::CloneRepo { .. }
        | ActiveModal::MergeConflicts => 560.0,
        ActiveModal::Preferences { .. } => 520.0,
        _ => 460.0,
    };
    let modal_w = base_w.min((screen.width() - 40.0).max(280.0));
    let current_branch = snapshot.map(|s| s.branch.as_str());
    let branches = snapshot.map(|s| s.branches.as_slice()).unwrap_or(&[]);

    Area::new(Id::new("modal-dialog"))
        .order(Order::Tooltip)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
        .show(ctx, |ui| {
            Frame::new()
                .fill(p.box_bg)
                .stroke(Stroke::new(1.0_f32, p.border_contrast))
                .corner_radius(egui::CornerRadius::same(RADIUS))
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(modal_w);
                    match modal {
                        ActiveModal::None => {}
                        ActiveModal::AddLocalRepo { path, error } => {
                            action = show_add_local_modal(ui, p, path, error);
                        }
                        ActiveModal::CloneRepo {
                            tab,
                            repo_filter,
                            url,
                            parent_dir,
                            folder_name,
                            error,
                        } => {
                            action = show_clone_modal(
                                ui,
                                p,
                                config.github_login.is_some(),
                                remote_repos,
                                loading_remote_repos,
                                tab,
                                repo_filter,
                                url,
                                parent_dir,
                                folder_name,
                                error,
                            );
                        }
                        ActiveModal::CreateRepo {
                            name,
                            parent_dir,
                            initial_branch,
                            create_readme,
                            error,
                        } => {
                            action = show_create_repo_modal(
                                ui,
                                p,
                                name,
                                parent_dir,
                                initial_branch,
                                create_readme,
                                error,
                            );
                        }
                        ActiveModal::PublishRepo {
                            name,
                            description,
                            private,
                        } => {
                            action = show_publish_repo_modal(
                                ui,
                                p,
                                config.github_login.as_deref(),
                                name,
                                description,
                                private,
                            );
                        }
                        ActiveModal::CreateBranch {
                            name,
                            start_point,
                            error,
                        } => {
                            action = show_create_branch_modal(
                                ui,
                                p,
                                name,
                                start_point.as_deref(),
                                error,
                                current_branch,
                            );
                        }
                        ActiveModal::CreateTag { sha, name } => {
                            action = show_create_tag_modal(ui, p, sha, name);
                        }
                        ActiveModal::RenameBranch {
                            old_name,
                            new_name,
                            error,
                        } => {
                            action = show_rename_branch_modal(ui, p, old_name, new_name, error);
                        }
                        ActiveModal::ConfirmDeleteBranch { name, force } => {
                            action = show_delete_branch_modal(ui, p, name, force);
                        }
                        ActiveModal::BranchSwitchGuard {
                            target_branch,
                            is_remote,
                        } => {
                            action = show_branch_switch_guard_modal(
                                ui,
                                p,
                                current_branch.unwrap_or("current"),
                                target_branch,
                                *is_remote,
                                snapshot.map(|s| s.changes.len()).unwrap_or(0),
                            );
                        }
                        ActiveModal::MergeBranch { filter, selected } => {
                            action = show_branch_picker_modal(
                                ui,
                                p,
                                "Merge into current branch",
                                "Merge",
                                current_branch,
                                branches,
                                filter,
                                selected,
                                false,
                            );
                        }
                        ActiveModal::RebaseBranch { filter, selected } => {
                            action = show_branch_picker_modal(
                                ui,
                                p,
                                "Rebase current branch",
                                "Rebase",
                                current_branch,
                                branches,
                                filter,
                                selected,
                                true,
                            );
                        }
                        ActiveModal::MergeConflicts => {
                            action = show_merge_conflicts_modal(ui, p, snapshot);
                        }
                        ActiveModal::PushRejected { branch, raw_error } => {
                            action = show_push_rejected_modal(ui, p, branch, raw_error);
                        }
                        ActiveModal::SecretScanWarning { hits } => {
                            action = show_secret_scan_modal(ui, p, hits);
                        }
                        ActiveModal::CreateWorktree {
                            branch,
                            path,
                            create_new_branch,
                        } => {
                            action =
                                show_create_worktree_modal(ui, p, branch, path, create_new_branch);
                        }
                        ActiveModal::RepoSettings {
                            tab,
                            draft,
                            lfs_pattern_input,
                        } => {
                            action =
                                show_repo_settings_modal(ui, p, snapshot, tab, draft, lfs_pattern_input);
                        }
                        ActiveModal::ConfirmDiscard { files, is_all } => {
                            action = show_confirm_discard_modal(ui, p, files, *is_all);
                        }
                        ActiveModal::Preferences {
                            tab,
                            token_input,
                            api_base_input,
                            rss_mb,
                        } => {
                            action = show_preferences_modal(
                                ui,
                                p,
                                config,
                                tab,
                                token_input,
                                api_base_input,
                                *rss_mb,
                            );
                        }
                        ActiveModal::KeyboardShortcuts => {
                            action = show_keyboard_shortcuts_modal(ui, p);
                        }
                    }
                });
        });

    action
}

fn show_add_local_modal(
    ui: &mut Ui,
    p: &Palette,
    path: &mut String,
    error: &mut Option<String>,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Add local repository");

    ui.label(egui::RichText::new("Local path").size(12.0).color(p.text));
    ui.horizontal(|ui| {
        let edit_w = (ui.available_width() - 82.0).max(160.0);
        ui.add_sized(
            vec2(edit_w, 26.0),
            TextEdit::singleline(path).hint_text("/Users/you/Documents/GitHub/repo"),
        );
        if ui.button("Choose...").clicked()
            && let Some(picked) = rfd::FileDialog::new().pick_folder()
        {
            *path = picked.display().to_string();
            *error = None;
        }
    });

    let candidate = PathBuf::from(path.trim());
    if !path.trim().is_empty() && !is_git_repo(&candidate) {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("This directory does not contain a .git repository.")
                .size(11.5)
                .color(p.error_text),
        );
    }
    if let Some(err) = error {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(err.as_str()).size(11.5).color(p.error_text));
    }

    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let valid = is_git_repo(&candidate);
        if primary_modal_btn(ui, p, "Add repository", valid).clicked() {
            action = Some(ModalAction::ConfirmAddLocal(candidate));
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

#[allow(clippy::too_many_arguments)]
fn show_clone_modal(
    ui: &mut Ui,
    p: &Palette,
    is_signed_in: bool,
    remote_repos: &[RemoteRepo],
    loading_remote_repos: bool,
    tab: &mut CloneTab,
    repo_filter: &mut String,
    url: &mut String,
    parent_dir: &mut String,
    folder_name: &mut String,
    error: &mut Option<String>,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Clone a repository");

    ui.horizontal(|ui| {
        if ui
            .selectable_label(*tab == CloneTab::GitHub, "GitHub.com")
            .clicked()
        {
            *tab = CloneTab::GitHub;
        }
        if ui.selectable_label(*tab == CloneTab::Url, "URL").clicked() {
            *tab = CloneTab::Url;
        }
    });
    ui.add_space(8.0);

    match tab {
        CloneTab::GitHub => {
            if !is_signed_in {
                ui.label(
                    egui::RichText::new(
                        "Sign in to GitHub in Preferences (Accounts tab) to browse your repositories, or use the URL tab.",
                    )
                    .size(12.0)
                    .color(p.text_secondary),
                );
            } else {
                ui.horizontal(|ui| {
                    let edit_w = (ui.available_width() - 78.0).max(160.0);
                    ui.add_sized(
                        vec2(edit_w, 26.0),
                        TextEdit::singleline(repo_filter).hint_text("Filter your repositories"),
                    );
                    if ui.button("Refresh").clicked() {
                        action = Some(ModalAction::RefreshGitHubRepos);
                    }
                });
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(p.box_alt_bg)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(egui::CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("clone-gh-repos")
                            .max_height(180.0)
                            .show(ui, |ui| {
                                if loading_remote_repos {
                                    ui.spinner();
                                    ui.label("Loading GitHub repositories...");
                                } else if remote_repos.is_empty() {
                                    ui.label(
                                        egui::RichText::new("No repositories loaded. Click Refresh.")
                                            .size(12.0)
                                            .color(p.text_secondary),
                                    );
                                } else {
                                    let needle = repo_filter.trim().to_lowercase();
                                    for r in remote_repos.iter().filter(|r| {
                                        needle.is_empty()
                                            || r.full_name.to_lowercase().contains(&needle)
                                    }) {
                                        let is_sel = *url == r.clone_url;
                                        let vis = if r.private { "[private] " } else { "" };
                                        let resp = ui.selectable_label(
                                            is_sel,
                                            format!("{vis}{}", r.full_name),
                                        );
                                        let resp = if let Some(ref desc) = r.description {
                                            resp.on_hover_text(desc)
                                        } else {
                                            resp
                                        };
                                        if resp.clicked() {
                                            *url = r.clone_url.clone();
                                            if let Some(inferred) = infer_repo_name_from_url(url) {
                                                *folder_name = inferred;
                                            }
                                        }
                                    }
                                }
                            });
                    });
            }
        }
        CloneTab::Url => {
            ui.label(egui::RichText::new("Repository URL").size(12.0).color(p.text));
            if ui
                .add_sized(
                    vec2(ui.available_width(), 26.0),
                    TextEdit::singleline(url).hint_text("https://github.com/owner/repository.git"),
                )
                .changed()
                && let Some(inferred) = infer_repo_name_from_url(url)
            {
                *folder_name = inferred;
            }
        }
    }

    ui.add_space(8.0);
    ui.label(egui::RichText::new("Parent folder").size(12.0).color(p.text));
    ui.horizontal(|ui| {
        let edit_w = (ui.available_width() - 82.0).max(160.0);
        ui.add_sized(vec2(edit_w, 26.0), TextEdit::singleline(parent_dir));
        if ui.button("Choose...").clicked()
            && let Some(picked) = rfd::FileDialog::new().pick_folder()
        {
            *parent_dir = picked.display().to_string();
        }
    });

    ui.add_space(6.0);
    ui.label(egui::RichText::new("Directory name").size(12.0).color(p.text));
    ui.add_sized(
        vec2(ui.available_width(), 26.0),
        TextEdit::singleline(folder_name).hint_text("my-repo"),
    );

    let dest = PathBuf::from(parent_dir.trim()).join(folder_name.trim());
    if !folder_name.trim().is_empty() {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(format!("Destination: {}", dest.display()))
                .size(11.0)
                .color(p.text_secondary),
        );
    }
    if let Some(err) = error {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(err.as_str()).size(11.5).color(p.error_text));
    }

    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let valid = !url.trim().is_empty() && !parent_dir.trim().is_empty() && !folder_name.trim().is_empty();
        if primary_modal_btn(ui, p, "Clone", valid).clicked() {
            action = Some(ModalAction::ConfirmClone {
                url: url.trim().to_string(),
                destination: dest,
            });
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_create_repo_modal(
    ui: &mut Ui,
    p: &Palette,
    name: &mut String,
    parent_dir: &mut String,
    initial_branch: &mut String,
    create_readme: &mut bool,
    error: &mut Option<String>,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Create a new repository");

    ui.label(egui::RichText::new("Name").size(12.0).color(p.text));
    ui.add_sized(
        vec2(ui.available_width(), 26.0),
        TextEdit::singleline(name).hint_text("project-name"),
    );

    ui.add_space(8.0);
    ui.label(egui::RichText::new("Local path").size(12.0).color(p.text));
    ui.horizontal(|ui| {
        let edit_w = (ui.available_width() - 82.0).max(160.0);
        ui.add_sized(vec2(edit_w, 26.0), TextEdit::singleline(parent_dir));
        if ui.button("Choose...").clicked()
            && let Some(picked) = rfd::FileDialog::new().pick_folder()
        {
            *parent_dir = picked.display().to_string();
        }
    });

    ui.add_space(8.0);
    ui.label(egui::RichText::new("Default branch").size(12.0).color(p.text));
    ui.add_sized(vec2(ui.available_width(), 26.0), TextEdit::singleline(initial_branch));

    ui.add_space(8.0);
    ui.checkbox(create_readme, "Initialize this repository with a README.md");

    let target = PathBuf::from(parent_dir.trim()).join(name.trim());
    if !name.trim().is_empty() {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(format!("Will create: {}", target.display()))
                .size(11.0)
                .color(p.text_secondary),
        );
    }
    if let Some(err) = error {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(err.as_str()).size(11.5).color(p.error_text));
    }

    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let valid = !name.trim().is_empty() && !parent_dir.trim().is_empty();
        if primary_modal_btn(ui, p, "Create repository", valid).clicked() {
            action = Some(ModalAction::ConfirmCreateRepo {
                path: target,
                initial_branch: initial_branch.trim().to_string(),
                create_readme: *create_readme,
            });
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_publish_repo_modal(
    ui: &mut Ui,
    p: &Palette,
    login: Option<&str>,
    name: &mut String,
    description: &mut String,
    private: &mut bool,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Publish repository to GitHub");

    if let Some(acc) = login {
        ui.label(
            egui::RichText::new(format!("Account: @{acc}"))
                .size(11.5)
                .color(p.text_secondary),
        );
    } else {
        ui.label(
            egui::RichText::new("Sign in to GitHub in Preferences -> Accounts before publishing.")
                .size(11.5)
                .color(p.error_text),
        );
    }
    ui.add_space(8.0);
    ui.label(egui::RichText::new("Repository name").size(12.0).color(p.text));
    ui.add_sized(vec2(ui.available_width(), 26.0), TextEdit::singleline(name));
    ui.add_space(8.0);
    ui.label(egui::RichText::new("Description").size(12.0).color(p.text));
    ui.add_sized(
        vec2(ui.available_width(), 26.0),
        TextEdit::singleline(description).hint_text("Optional description"),
    );
    ui.add_space(8.0);
    ui.checkbox(private, "Keep this code private");

    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let valid = login.is_some() && !name.trim().is_empty();
        if primary_modal_btn(ui, p, "Publish repository", valid).clicked() {
            action = Some(ModalAction::ConfirmPublishRepo {
                name: name.trim().to_string(),
                description: description.trim().to_string(),
                private: *private,
            });
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_create_branch_modal(
    ui: &mut Ui,
    p: &Palette,
    name: &mut String,
    start_point: Option<&str>,
    error: &mut Option<String>,
    current_branch: Option<&str>,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Create a branch");

    ui.label(egui::RichText::new("Name").size(12.0).color(p.text));
    let edit_resp = ui.add_sized(
        vec2(ui.available_width(), 26.0),
        TextEdit::singleline(name).hint_text("feature/branch-name"),
    );

    let sanitized = sanitize_branch_name(name);
    if !name.trim().is_empty() && sanitized != name.trim() {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(format!("Will be created as: {sanitized}"))
                .size(11.0)
                .color(p.text_secondary),
        );
    }
    let base_text = match start_point {
        Some(sha) => format!("Based on commit: {}", &sha[..sha.len().min(7)]),
        None => format!("Based on current branch: {}", current_branch.unwrap_or("HEAD")),
    };
    ui.add_space(4.0);
    ui.label(egui::RichText::new(base_text).size(11.5).color(p.text_secondary));
    if let Some(err) = error {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(err.as_str()).size(11.5).color(p.error_text));
    }

    ui.add_space(14.0);
    let valid = !sanitized.is_empty();
    let enter_submit =
        edit_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && valid;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if primary_modal_btn(ui, p, "Create branch", valid).clicked() || enter_submit {
            action = Some(ModalAction::ConfirmCreateBranch {
                name: sanitized.clone(),
                start_point: start_point.map(ToOwned::to_owned),
            });
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_create_tag_modal(
    ui: &mut Ui,
    p: &Palette,
    sha: &str,
    name: &mut String,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Create a tag");
    ui.label(
        egui::RichText::new(format!("Target commit: {}", &sha[..sha.len().min(7)]))
            .size(11.5)
            .color(p.text_secondary),
    );
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Tag name").size(12.0).color(p.text));
    let edit_resp = ui.add_sized(
        vec2(ui.available_width(), 26.0),
        TextEdit::singleline(name).hint_text("v1.0.0"),
    );
    let sanitized = sanitize_branch_name(name);
    let valid = !sanitized.is_empty();
    let enter = edit_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && valid;
    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if primary_modal_btn(ui, p, "Create tag", valid).clicked() || enter {
            action = Some(ModalAction::ConfirmCreateTag {
                sha: sha.to_string(),
                name: sanitized,
            });
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_rename_branch_modal(
    ui: &mut Ui,
    p: &Palette,
    old_name: &str,
    new_name: &mut String,
    error: &mut Option<String>,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Rename branch");

    ui.label(
        egui::RichText::new(format!("Current branch: {old_name}"))
            .size(11.5)
            .color(p.text_secondary),
    );
    ui.add_space(6.0);
    ui.label(egui::RichText::new("New name").size(12.0).color(p.text));
    let edit_resp = ui.add_sized(
        vec2(ui.available_width(), 26.0),
        TextEdit::singleline(new_name).hint_text("new-branch-name"),
    );

    let sanitized = sanitize_branch_name(new_name);
    if !new_name.trim().is_empty() && sanitized != new_name.trim() {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(format!("Will be renamed to: {sanitized}"))
                .size(11.0)
                .color(p.text_secondary),
        );
    }
    if let Some(err) = error {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(err.as_str()).size(11.5).color(p.error_text));
    }

    let valid = !sanitized.is_empty() && sanitized != old_name;
    let enter_submit =
        edit_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && valid;
    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if primary_modal_btn(ui, p, "Rename branch", valid).clicked() || enter_submit {
            action = Some(ModalAction::ConfirmRenameBranch {
                old_name: old_name.to_string(),
                new_name: sanitized.clone(),
            });
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_delete_branch_modal(
    ui: &mut Ui,
    p: &Palette,
    name: &str,
    force: &mut bool,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Delete branch");
    ui.label(
        egui::RichText::new(format!(
            "Delete local branch \"{name}\"? This does not delete the remote branch on origin."
        ))
        .size(12.0)
        .color(p.text),
    );
    ui.add_space(8.0);
    ui.checkbox(force, "Force delete even if unmerged (git branch -D)");
    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let danger = egui::Button::new(
            egui::RichText::new("Delete branch")
                .color(egui::Color32::WHITE)
                .strong(),
        )
        .fill(p.color_deleted)
        .stroke(Stroke::NONE)
        .corner_radius(egui::CornerRadius::same(RADIUS));
        if ui.add(danger).clicked() {
            action = Some(ModalAction::ConfirmDeleteBranch {
                name: name.to_string(),
                force: *force,
            });
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_branch_switch_guard_modal(
    ui: &mut Ui,
    p: &Palette,
    current_branch: &str,
    target_branch: &str,
    is_remote: bool,
    change_count: usize,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Switch branch");
    ui.label(
        egui::RichText::new(format!(
            "You have {change_count} uncommitted file(s) on \"{current_branch}\". What do you want to do before switching to \"{target_branch}\"?"
        ))
        .size(12.0)
        .color(p.text),
    );
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if primary_modal_btn(
            ui,
            p,
            &format!("Leave changes on {current_branch} (Stash)"),
            true,
        )
        .clicked()
        {
            action = Some(ModalAction::ConfirmBranchSwitch {
                branch: target_branch.to_string(),
                is_remote,
                stash_first: true,
            });
        }
        if ui
            .button(format!("Bring changes to {target_branch}"))
            .clicked()
        {
            action = Some(ModalAction::ConfirmBranchSwitch {
                branch: target_branch.to_string(),
                is_remote,
                stash_first: false,
            });
        }
    });
    ui.add_space(10.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

#[allow(clippy::too_many_arguments)]
fn show_branch_picker_modal(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    verb: &str,
    current_branch: Option<&str>,
    branches: &[BranchInfo],
    filter: &mut String,
    selected: &mut Option<String>,
    is_rebase: bool,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, title);

    let cur = current_branch.unwrap_or("HEAD");
    ui.label(
        egui::RichText::new(if is_rebase {
            format!("Choose a branch to rebase \"{cur}\" onto:")
        } else {
            format!("Choose a branch to merge into \"{cur}\":")
        })
        .size(12.0)
        .color(p.text_secondary),
    );
    ui.add_space(6.0);
    ui.add_sized(
        vec2(ui.available_width(), 26.0),
        TextEdit::singleline(filter).hint_text("Filter branches"),
    );
    ui.add_space(6.0);

    let needle = filter.trim().to_lowercase();
    let candidates: Vec<&BranchInfo> = branches
        .iter()
        .filter(|b| !b.is_current && (needle.is_empty() || b.name.to_lowercase().contains(&needle)))
        .collect();

    egui::Frame::new()
        .fill(p.box_alt_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(egui::CornerRadius::same(4))
        .inner_margin(egui::Margin::same(6))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("branch-picker", title))
                .max_height(210.0)
                .show(ui, |ui| {
                    if candidates.is_empty() {
                        ui.label(
                            egui::RichText::new("No other branches available.")
                                .size(12.0)
                                .color(p.text_secondary),
                        );
                    } else {
                        for b in candidates {
                            let is_sel = selected.as_deref() == Some(b.name.as_str());
                            if ui
                                .selectable_label(
                                    is_sel,
                                    format!("{}  ({})", b.name, b.last_commit_relative),
                                )
                                .clicked()
                            {
                                *selected = Some(b.name.clone());
                            }
                        }
                    }
                });
        });

    ui.add_space(12.0);
    let valid = selected.is_some();
    let btn_label = match selected {
        Some(target) if is_rebase => format!("Rebase onto {target}"),
        Some(target) => format!("Merge {target} into {cur}"),
        None => format!("{verb} branch"),
    };
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if primary_modal_btn(ui, p, &btn_label, valid).clicked()
            && let Some(target) = selected.clone()
        {
            action = Some(if is_rebase {
                ModalAction::ConfirmRebaseBranch(target)
            } else {
                ModalAction::ConfirmMergeBranch(target)
            });
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_merge_conflicts_modal(
    ui: &mut Ui,
    p: &Palette,
    snapshot: Option<&RepoSnapshot>,
) -> Option<ModalAction> {
    let mut action = None;
    let state = snapshot.map(|s| s.merge_state).unwrap_or(MergeState::None);
    modal_title(
        ui,
        p,
        if state == MergeState::None {
            "Resolve conflicts"
        } else {
            state.label()
        },
    );

    let Some(snap) = snapshot else {
        return Some(ModalAction::Close);
    };
    let conflicts = snap.conflicted_files();
    if conflicts.is_empty() {
        ui.label(
            egui::RichText::new("All conflicts are resolved. You can now continue.")
                .size(12.0)
                .color(p.success_text),
        );
    } else {
        ui.label(
            egui::RichText::new(format!(
                "{} conflicted file(s) remaining. Resolve each file in your editor or choose Ours / Theirs.",
                conflicts.len()
            ))
            .size(12.0)
            .color(p.text_secondary),
        );
        ui.add_space(8.0);
        egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
            for f in &conflicts {
                let cnt = snap.conflict_counts.get(&f.path).copied().unwrap_or(1);
                egui::Frame::new()
                    .fill(p.box_alt_bg)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(egui::CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_max_width(240.0);
                                ui.label(egui::RichText::new(&f.path).size(11.5).strong().color(p.text));
                                ui.label(
                                    egui::RichText::new(format!("{cnt} conflict marker(s)"))
                                        .size(10.5)
                                        .color(p.error_text),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Resolved").clicked() {
                                    action = Some(ModalAction::ResolveConflict {
                                        path: f.path.clone(),
                                        strategy: ConflictStrategy::MarkResolved,
                                    });
                                }
                                if ui.small_button("Theirs").clicked() {
                                    action = Some(ModalAction::ResolveConflict {
                                        path: f.path.clone(),
                                        strategy: ConflictStrategy::Theirs,
                                    });
                                }
                                if ui.small_button("Ours").clicked() {
                                    action = Some(ModalAction::ResolveConflict {
                                        path: f.path.clone(),
                                        strategy: ConflictStrategy::Ours,
                                    });
                                }
                                if ui.small_button("Editor").clicked() {
                                    action = Some(ModalAction::OpenFileInEditor);
                                }
                            });
                        });
                    });
                ui.add_space(4.0);
            }
        });
    }

    ui.add_space(12.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let can_continue = conflicts.is_empty() && state != MergeState::None;
        if primary_modal_btn(ui, p, "Continue", can_continue).clicked() {
            action = Some(ModalAction::ContinueMergeOrRebase);
        }
        if state != MergeState::None
            && ui
                .button(egui::RichText::new("Abort").color(p.error_text))
                .clicked()
        {
            action = Some(ModalAction::AbortMergeOrRebase);
        }
        if ui.button("Close").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_push_rejected_modal(
    ui: &mut Ui,
    p: &Palette,
    branch: &str,
    raw_error: &str,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Push rejected (remote has newer commits)");
    ui.label(
        egui::RichText::new(format!(
            "Origin has commits on \"{branch}\" that are not in your local branch. Pull first, or force-push with lease if you intentionally rewrote history (e.g. amend/rebase)."
        ))
        .size(12.0)
        .color(p.text),
    );
    ui.add_space(6.0);
    egui::Frame::new()
        .fill(p.box_alt_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(raw_error)
                    .monospace()
                    .size(10.5)
                    .color(p.text_secondary),
            );
        });
    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if primary_modal_btn(ui, p, "Pull origin", true).clicked() {
            action = Some(ModalAction::PullBeforePush);
        }
        let force_btn = egui::Button::new(
            egui::RichText::new("Force push (--force-with-lease)")
                .color(egui::Color32::WHITE)
                .strong(),
        )
        .fill(p.color_deleted)
        .stroke(Stroke::NONE)
        .corner_radius(egui::CornerRadius::same(RADIUS));
        if ui.add(force_btn).clicked() {
            action = Some(ModalAction::ConfirmForcePush(branch.to_string()));
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_secret_scan_modal(
    ui: &mut Ui,
    p: &Palette,
    hits: &[SecretHit],
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Potential secret detected in staged diff");
    ui.label(
        egui::RichText::new(
            "Commit paused because the staged diff matches sensitive key/token patterns. Remove credentials before committing, or proceed if this is a test fixture.",
        )
        .size(12.0)
        .color(p.text),
    );
    ui.add_space(8.0);
    egui::Frame::new()
        .fill(p.error_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            for h in hits.iter().take(15) {
                ui.label(
                    egui::RichText::new(format!("{} - {} ({})", h.path, h.kind, h.preview))
                        .monospace()
                        .size(11.0)
                        .color(p.error_text),
                );
            }
        });
    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if primary_modal_btn(ui, p, "Cancel commit", true).clicked() {
            action = Some(ModalAction::Close);
        }
        if ui
            .button(egui::RichText::new("Commit anyway").color(p.error_text))
            .clicked()
        {
            action = Some(ModalAction::ConfirmCommitBypassSecrets);
        }
    });
    action
}

fn show_create_worktree_modal(
    ui: &mut Ui,
    p: &Palette,
    branch: &mut String,
    path: &mut String,
    create_new_branch: &mut bool,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Create a new worktree");

    ui.label(egui::RichText::new("Branch name").size(12.0).color(p.text));
    ui.add_sized(
        vec2(ui.available_width(), 26.0),
        TextEdit::singleline(branch).hint_text("feature/worktree-branch"),
    );
    ui.add_space(6.0);
    ui.checkbox(create_new_branch, "Create as a new branch (-b)");
    ui.add_space(8.0);

    ui.label(egui::RichText::new("Worktree directory").size(12.0).color(p.text));
    ui.horizontal(|ui| {
        let edit_w = (ui.available_width() - 82.0).max(160.0);
        ui.add_sized(vec2(edit_w, 26.0), TextEdit::singleline(path));
        if ui.button("Choose...").clicked()
            && let Some(picked) = rfd::FileDialog::new().pick_folder()
        {
            *path = picked.display().to_string();
        }
    });

    ui.add_space(14.0);
    let valid = !branch.trim().is_empty() && !path.trim().is_empty();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if primary_modal_btn(ui, p, "Create worktree", valid).clicked() {
            action = Some(ModalAction::ConfirmCreateWorktree {
                path: PathBuf::from(path.trim()),
                branch: sanitize_branch_name(branch),
                create_new_branch: *create_new_branch,
            });
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_repo_settings_modal(
    ui: &mut Ui,
    p: &Palette,
    snapshot: Option<&RepoSnapshot>,
    tab: &mut RepoSettingsTab,
    draft: &mut RepoGitConfig,
    lfs_input: &mut String,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Repository settings");

    ui.horizontal(|ui| {
        if ui
            .selectable_label(*tab == RepoSettingsTab::Remote, "Remote & Fork")
            .clicked()
        {
            *tab = RepoSettingsTab::Remote;
        }
        if ui
            .selectable_label(*tab == RepoSettingsTab::GitIgnore, "Ignored Files")
            .clicked()
        {
            *tab = RepoSettingsTab::GitIgnore;
        }
        if ui
            .selectable_label(*tab == RepoSettingsTab::GitConfig, "Git Config")
            .clicked()
        {
            *tab = RepoSettingsTab::GitConfig;
        }
        if ui
            .selectable_label(*tab == RepoSettingsTab::Lfs, "Git LFS")
            .clicked()
        {
            *tab = RepoSettingsTab::Lfs;
        }
    });
    ui.add_space(10.0);

    match tab {
        RepoSettingsTab::Remote => {
            ui.label(egui::RichText::new("Primary remote (origin)").size(12.0).color(p.text));
            ui.add_sized(
                vec2(ui.available_width(), 26.0),
                TextEdit::singleline(&mut draft.origin_url).hint_text("https://github.com/owner/repo.git"),
            );
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Upstream fork remote (optional)")
                    .size(12.0)
                    .color(p.text),
            );
            ui.add_sized(
                vec2(ui.available_width(), 26.0),
                TextEdit::singleline(&mut draft.upstream_url).hint_text("https://github.com/parent/repo.git"),
            );
        }
        RepoSettingsTab::GitIgnore => {
            ui.label(egui::RichText::new(".gitignore").size(12.0).color(p.text));
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                ui.add_sized(
                    vec2(ui.available_width(), 210.0),
                    TextEdit::multiline(&mut draft.gitignore).code_editor(),
                );
            });
        }
        RepoSettingsTab::GitConfig => {
            ui.label(egui::RichText::new("Local Git user.name").size(12.0).color(p.text));
            ui.add_sized(
                vec2(ui.available_width(), 26.0),
                TextEdit::singleline(&mut draft.user_name),
            );
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Local Git user.email").size(12.0).color(p.text));
            ui.add_sized(
                vec2(ui.available_width(), 26.0),
                TextEdit::singleline(&mut draft.user_email),
            );
        }
        RepoSettingsTab::Lfs => {
            let lfs_installed = snapshot.is_some_and(|s| s.lfs_installed);
            ui.label(
                egui::RichText::new(if lfs_installed {
                    "Git LFS is installed."
                } else {
                    "Git LFS is not installed on this Mac (install with `brew install git-lfs`)."
                })
                .size(12.0)
                .color(if lfs_installed {
                    p.success_text
                } else {
                    p.color_modified
                }),
            );
            ui.add_space(8.0);
            if let Some(snap) = snapshot {
                ui.label(
                    egui::RichText::new(format!(
                        "Tracked LFS patterns in .gitattributes ({}):",
                        snap.lfs_patterns.len()
                    ))
                    .size(11.5)
                    .color(p.text_secondary),
                );
                for pat in &snap.lfs_patterns {
                    ui.label(egui::RichText::new(pat).monospace().size(11.0).color(p.text));
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 90.0).max(160.0);
                ui.add_sized(
                    vec2(w, 26.0),
                    TextEdit::singleline(lfs_input).hint_text("*.psd or *.mp4"),
                );
                if ui
                    .add_enabled(
                        lfs_installed && !lfs_input.trim().is_empty(),
                        egui::Button::new("Track LFS"),
                    )
                    .clicked()
                {
                    action = Some(ModalAction::TrackLfsPattern(lfs_input.trim().to_string()));
                }
            });
        }
    }

    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if *tab != RepoSettingsTab::Lfs
            && primary_modal_btn(ui, p, "Save settings", true).clicked()
        {
            action = Some(ModalAction::SaveRepoSettings(draft.clone()));
        }
        if ui.button("Close").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_confirm_discard_modal(
    ui: &mut Ui,
    p: &Palette,
    files: &[FileChange],
    is_all: bool,
) -> Option<ModalAction> {
    let mut action = None;
    modal_title(
        ui,
        p,
        if is_all {
            "Confirm discard all changes"
        } else {
            "Confirm discard changes"
        },
    );

    ui.label(
        egui::RichText::new(format!(
            "Are you sure you want to discard local changes in {} file(s)? Untracked files will be removed from disk and cannot be undone.",
            files.len()
        ))
        .size(12.0)
        .color(p.text),
    );

    ui.add_space(8.0);
    egui::Frame::new()
        .fill(p.box_alt_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(egui::CornerRadius::same(4))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(130.0).show(ui, |ui| {
                for f in files.iter().take(40) {
                    ui.label(
                        egui::RichText::new(format!("[{}] {}", f.status.short_badge(), f.path))
                            .monospace()
                            .size(11.0)
                            .color(p.text),
                    );
                }
                if files.len() > 40 {
                    ui.label(
                        egui::RichText::new(format!("... and {} more", files.len() - 40))
                            .size(11.0)
                            .color(p.text_secondary),
                    );
                }
            });
        });

    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let danger = egui::Button::new(
            egui::RichText::new("Discard changes")
                .color(egui::Color32::WHITE)
                .strong(),
        )
        .fill(p.color_deleted)
        .stroke(Stroke::NONE)
        .corner_radius(egui::CornerRadius::same(RADIUS));
        if ui.add(danger).clicked() {
            action = Some(ModalAction::ConfirmDiscard(files.to_vec()));
        }
        if ui.button("Cancel").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_preferences_modal(
    ui: &mut Ui,
    p: &Palette,
    config: &AppConfig,
    tab: &mut PrefsTab,
    token_input: &mut String,
    api_base_input: &mut String,
    rss_mb: Option<f64>,
) -> Option<ModalAction> {
    let mut action = None;
    let mut theme = config.theme;
    let mut diff_mode = config.diff_mode;
    let mut editor = config.external_editor.clone();
    let mut syntax_highlight = config.syntax_highlight;
    let mut notifications_enabled = config.notifications_enabled;
    let mut auto_watch = config.auto_watch;
    let mut changed = false;

    modal_title(ui, p, "Preferences");

    ui.horizontal(|ui| {
        if ui
            .selectable_label(*tab == PrefsTab::Appearance, "Appearance & Diff")
            .clicked()
        {
            *tab = PrefsTab::Appearance;
        }
        if ui
            .selectable_label(*tab == PrefsTab::Accounts, "Accounts (GitHub)")
            .clicked()
        {
            *tab = PrefsTab::Accounts;
        }
        if ui
            .selectable_label(*tab == PrefsTab::Integrations, "Integrations & System")
            .clicked()
        {
            *tab = PrefsTab::Integrations;
        }
    });
    ui.add_space(10.0);

    match tab {
        PrefsTab::Appearance => {
            ui.label(egui::RichText::new("Theme").size(12.0).strong().color(p.text));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (mode, label) in [
                    (ThemeMode::System, "System"),
                    (ThemeMode::Light, "Light"),
                    (ThemeMode::Dark, "Dark"),
                ] {
                    if ui.selectable_label(theme == mode, label).clicked() {
                        theme = mode;
                        changed = true;
                    }
                }
            });
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Default diff view").size(12.0).strong().color(p.text));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(diff_mode == DiffDisplayMode::Unified, "Unified")
                    .clicked()
                {
                    diff_mode = DiffDisplayMode::Unified;
                    changed = true;
                }
                if ui
                    .selectable_label(diff_mode == DiffDisplayMode::Split, "Split")
                    .clicked()
                {
                    diff_mode = DiffDisplayMode::Split;
                    changed = true;
                }
            });
            ui.add_space(8.0);
            if ui
                .checkbox(&mut syntax_highlight, "Enable diff syntax highlighting")
                .changed()
            {
                changed = true;
            }
        }
        PrefsTab::Accounts => {
            if let Some(ref login) = config.github_login {
                ui.label(
                    egui::RichText::new(format!("Signed in as @{login}"))
                        .size(13.0)
                        .strong()
                        .color(p.success_text),
                );
                ui.label(
                    egui::RichText::new(format!("API endpoint: {}", config.github_api_base))
                        .size(11.0)
                        .color(p.text_secondary),
                );
                ui.add_space(8.0);
                if ui
                    .button(egui::RichText::new("Sign out (removes token from Keychain)").color(p.error_text))
                    .clicked()
                {
                    action = Some(ModalAction::GitHubSignOut);
                }
            } else {
                ui.label(
                    egui::RichText::new(
                        "Connect your GitHub account for Pull Requests, CI Checks, Issue autocomplete, Clone list, and Publish Repository. Tokens are stored in macOS Keychain.",
                    )
                    .size(11.5)
                    .color(p.text_secondary),
                );
                ui.add_space(8.0);
                if primary_modal_btn(ui, p, "Sign in with GitHub CLI (gh)", true).clicked() {
                    action = Some(ModalAction::GitHubSignInFromGhCli {
                        api_base: api_base_input.trim().to_string(),
                    });
                }
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Or sign in with Personal Access Token (GitHub.com / Enterprise):")
                        .size(11.5)
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.add_sized(
                    vec2(ui.available_width(), 24.0),
                    TextEdit::singleline(api_base_input).hint_text("https://api.github.com"),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 80.0).max(160.0);
                    ui.add_sized(
                        vec2(w, 24.0),
                        TextEdit::singleline(token_input)
                            .password(true)
                            .hint_text("Personal access token"),
                    );
                    if ui
                        .add_enabled(!token_input.trim().is_empty(), egui::Button::new("Sign in"))
                        .clicked()
                    {
                        action = Some(ModalAction::GitHubSignIn {
                            api_base: api_base_input.trim().to_string(),
                            token: token_input.trim().to_string(),
                        });
                    }
                });
            }
        }
        PrefsTab::Integrations => {
            ui.label(
                egui::RichText::new("External editor (CLI command or macOS App name)")
                    .size(12.0)
                    .strong()
                    .color(p.text),
            );
            ui.add_space(4.0);
            if ui
                .add_sized(
                    vec2(ui.available_width(), 26.0),
                    TextEdit::singleline(&mut editor)
                        .hint_text("code, cursor, zed, or Antigravity IDE"),
                )
                .changed()
            {
                changed = true;
            }
            ui.add_space(8.0);
            if ui
                .checkbox(&mut auto_watch, "Auto-refresh repository when files change on disk")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(
                    &mut notifications_enabled,
                    "Show macOS notifications on Push, Pull, and Publish",
                )
                .changed()
            {
                changed = true;
            }
            ui.add_space(8.0);
            if ui.button("Install `github` CLI launcher (~/.local/bin/github)").clicked() {
                action = Some(ModalAction::InstallCliTool);
            }
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(4.0);
            let rss_text = match rss_mb {
                Some(mb) => format!(
                    "Process RSS: {mb:.1} MB (1 native process, PID {}, zero Chromium)",
                    std::process::id()
                ),
                None => format!("Single native process (PID {}, zero Chromium)", std::process::id()),
            };
            ui.label(egui::RichText::new(rss_text).size(11.0).color(p.text_secondary));
        }
    }

    if changed {
        action = Some(ModalAction::UpdatePreferences {
            theme,
            diff_mode,
            editor,
            syntax_highlight,
            notifications_enabled,
            auto_watch,
        });
    }

    ui.add_space(12.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button("Close").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn show_keyboard_shortcuts_modal(ui: &mut Ui, p: &Palette) -> Option<ModalAction> {
    let mut action = None;
    modal_title(ui, p, "Keyboard shortcuts");

    egui::ScrollArea::vertical()
        .id_salt("shortcuts-scroll")
        .max_height(420.0)
        .show(ui, |ui| {
            for (group_idx, (group_name, entries)) in SHORTCUT_GROUPS.iter().enumerate() {
                if group_idx > 0 {
                    ui.add_space(10.0);
                }
                ui.label(
                    egui::RichText::new(*group_name)
                        .size(12.5)
                        .strong()
                        .color(p.text),
                );
                ui.add_space(4.0);
                for (label, keys) in *entries {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(*label).size(12.0).color(p.text_secondary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::Frame::new()
                                .fill(p.box_alt_bg)
                                .stroke(Stroke::new(1.0_f32, p.border))
                                .corner_radius(egui::CornerRadius::same(4))
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(*keys)
                                            .monospace()
                                            .size(11.0)
                                            .color(p.text),
                                    );
                                });
                        });
                    });
                }
            }
        });

    ui.add_space(12.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button("Close").clicked() {
            action = Some(ModalAction::Close);
        }
    });
    action
}

fn modal_title(ui: &mut Ui, p: &Palette, title: &str) {
    ui.label(egui::RichText::new(title).size(15.0).strong().color(p.text));
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);
}

fn primary_modal_btn(ui: &mut Ui, p: &Palette, label: &str, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(p.button_text).strong())
        .fill(if enabled {
            p.button_bg
        } else {
            p.button_bg.gamma_multiply(0.45)
        })
        .stroke(Stroke::NONE)
        .corner_radius(egui::CornerRadius::same(RADIUS));
    ui.add_enabled(enabled, btn)
}

fn infer_repo_name_from_url(url: &str) -> Option<String> {
    let trimmed = url.trim().trim_end_matches('/');
    let last = trimmed.rsplit(['/', ':']).next()?;
    let cleaned = last.strip_suffix(".git").unwrap_or(last);
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_string())
    }
}

pub fn sanitize_branch_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_whitespace() {
            if !out.ends_with('-') {
                out.push('-');
            }
        } else if !matches!(ch, '~' | '^' | ':' | '?' | '*' | '[' | '\\') {
            out.push(ch);
        }
    }
    out.trim_matches(['-', '.', '/']).to_string()
}
