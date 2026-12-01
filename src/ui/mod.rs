pub mod diff_view;
pub mod dropdowns;
pub mod modals;
pub mod sidebar;
pub mod toolbar;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use egui::{CentralPanel, Context, Key, SidePanel, TopBottomPanel};

use crate::config::{AppConfig, DiffDisplayMode, ThemeMode, discover_git_repos};
use crate::git::diff::{ParsedDiff, build_partial_patch};
use crate::git::models::{CommitDetail, RepoSnapshot};
use crate::git::{
    GitCommand, GitEvent, GitWorker, install_cli_tool, open_in_editor, open_in_finder,
    open_in_terminal, open_url, send_macos_notification,
};
use crate::github::{GitHubRepoMeta, RemoteRepo, resolve_active_token};
use crate::menu::{MenuCommand, NativeMenuBar};
use crate::theme::{Palette, TOOLBAR_HEIGHT};
use crate::watcher::RepoWatcher;

use diff_view::{
    BannerMessage, ImageTextureCache, MainPaneAction, MainPaneParams, show_main_pane,
};
use dropdowns::{
    BranchDropdownTab, DropdownAction, show_branch_dropdown, show_repo_dropdown,
    show_worktrees_dropdown,
};
use modals::{
    ActiveModal, CloneTab, ModalAction, PrefsTab, RepoSettingsTab, measure_process_rss_mb,
    show_modal,
};
use sidebar::{SidebarAction, SidebarParams, SidebarTab, show_sidebar};
use toolbar::{OpenDropdown, ToolbarAction, ToolbarParams, show_toolbar};

pub struct DesktopApp {
    config: AppConfig,
    palette: Palette,
    worker: GitWorker,
    menu_bar: NativeMenuBar,
    watcher: RepoWatcher,
    snapshot: Option<RepoSnapshot>,
    repo_meta: GitHubRepoMeta,
    remote_repos: Vec<RemoteRepo>,
    loading_remote_repos: bool,
    loading_repo: bool,
    loading_diff: bool,
    loading_commit_detail: bool,
    busy_label: Option<String>,
    tab: SidebarTab,
    branch_tab: BranchDropdownTab,
    open_dropdown: OpenDropdown,
    modal: ActiveModal,
    repo_filter: String,
    branch_filter: String,
    show_changes_filter: bool,
    changes_filter: String,
    history_filter: String,
    selected_change_path: Option<String>,
    excluded_paths: HashSet<String>,
    excluded_diff_lines: HashMap<String, HashSet<usize>>,
    working_diff: Option<ParsedDiff>,
    context_lines: u32,
    selected_commit_sha: Option<String>,
    commit_detail: Option<CommitDetail>,
    selected_commit_file: Option<String>,
    commit_file_diff: Option<ParsedDiff>,
    image_cache: ImageTextureCache,
    commit_summary: String,
    commit_description: String,
    amend_mode: bool,
    show_co_authors: bool,
    selected_co_authors: Vec<String>,
    stash_expanded: bool,
    focus_summary: bool,
    focus_history_filter: bool,
    zoom_factor: f32,
    banner: Option<BannerMessage>,
}

impl DesktopApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_cli_path: Option<PathBuf>) -> Self {
        let mut config = AppConfig::load();
        if let Some(cli_path) = initial_cli_path {
            let _ = config.add_or_select_repo(cli_path);
        }

        let palette = Palette::resolve(config.theme);
        palette.apply_to_ctx(&cc.egui_ctx);

        let worker = GitWorker::spawn(cc.egui_ctx.clone());
        let menu_bar = NativeMenuBar::install(cc.egui_ctx.clone());

        let initial_repo = config.active_repo.clone();
        let loading_repo = initial_repo.is_some();
        let watcher = if config.auto_watch
            && let Some(ref repo) = initial_repo
        {
            RepoWatcher::watch(repo.clone(), cc.egui_ctx.clone())
        } else {
            RepoWatcher::idle()
        };

        if let Some(repo) = initial_repo {
            worker.send(GitCommand::RefreshRepo { repo });
        }

        // Silently validate existing Keychain / gh CLI session on startup if login not cached.
        if config.github_login.is_none() && resolve_active_token().is_some() {
            worker.send(GitCommand::GitHubSignInFromGhCli {
                api_base: config.github_api_base.clone(),
            });
        }

        Self {
            config,
            palette,
            worker,
            menu_bar,
            watcher,
            snapshot: None,
            repo_meta: GitHubRepoMeta::default(),
            remote_repos: Vec::new(),
            loading_remote_repos: false,
            loading_repo,
            loading_diff: false,
            loading_commit_detail: false,
            busy_label: None,
            tab: SidebarTab::Changes,
            branch_tab: BranchDropdownTab::Branches,
            open_dropdown: OpenDropdown::None,
            modal: ActiveModal::None,
            repo_filter: String::new(),
            branch_filter: String::new(),
            show_changes_filter: false,
            changes_filter: String::new(),
            history_filter: String::new(),
            selected_change_path: None,
            excluded_paths: HashSet::new(),
            excluded_diff_lines: HashMap::new(),
            working_diff: None,
            context_lines: 3,
            selected_commit_sha: None,
            commit_detail: None,
            selected_commit_file: None,
            commit_file_diff: None,
            image_cache: ImageTextureCache::default(),
            commit_summary: String::new(),
            commit_description: String::new(),
            amend_mode: false,
            show_co_authors: false,
            selected_co_authors: Vec::new(),
            stash_expanded: false,
            focus_summary: false,
            focus_history_filter: false,
            zoom_factor: 1.0,
            banner: None,
        }
    }

    fn sync_watcher(&mut self, ctx: &Context) {
        if !self.config.auto_watch {
            if self.watcher.watched_path().is_some() {
                self.watcher = RepoWatcher::idle();
            }
            return;
        }
        let target = self.config.active_repo.as_deref();
        if self.watcher.watched_path() != target {
            self.watcher = match target {
                Some(p) => RepoWatcher::watch(p.to_path_buf(), ctx.clone()),
                None => RepoWatcher::idle(),
            };
        }
        if let Some(changed_repo) = self.watcher.poll_changed()
            && self.config.active_repo.as_ref() == Some(&changed_repo)
            && !self.loading_repo
            && self.busy_label.is_none()
        {
            self.trigger_refresh();
        }
    }

    fn drain_worker_events(&mut self) {
        let events = self.worker.poll_events();
        for evt in events {
            match evt {
                GitEvent::Snapshot { repo, result } => {
                    if self.config.active_repo.as_ref() != Some(&repo) {
                        continue;
                    }
                    self.loading_repo = false;
                    match result {
                        Ok(snap) => {
                            let valid_paths: HashSet<&str> =
                                snap.changes.iter().map(|c| c.path.as_str()).collect();
                            self.excluded_paths
                                .retain(|p| valid_paths.contains(p.as_str()));
                            self.excluded_diff_lines
                                .retain(|p, _| valid_paths.contains(p.as_str()));

                            if let Some(ref sel) = self.selected_change_path
                                && !valid_paths.contains(sel.as_str())
                            {
                                self.selected_change_path = None;
                                self.working_diff = None;
                                self.image_cache.clear();
                            }
                            if self.selected_change_path.is_none()
                                && let Some(first) = snap.changes.first()
                            {
                                self.selected_change_path = Some(first.path.clone());
                            }

                            if self.selected_commit_sha.is_none()
                                && let Some(first_c) = snap.commits.first()
                            {
                                self.selected_commit_sha = Some(first_c.sha.clone());
                            }

                            let selected_change = self.selected_change_path.as_ref().and_then(|p| {
                                snap.changes.iter().find(|c| &c.path == p).cloned()
                            });
                            let selected_commit = self.selected_commit_sha.as_ref().and_then(|sha| {
                                snap.commits.iter().find(|c| &c.sha == sha).cloned()
                            });
                            let slug_and_branch = snap
                                .github_slug
                                .clone()
                                .map(|(o, r)| (o, r, snap.branch.clone()));

                            self.snapshot = Some(snap);

                            if let Some(change) = selected_change {
                                self.request_working_diff(repo.clone(), change, false);
                            }
                            if self.tab == SidebarTab::History
                                && let Some(commit) = selected_commit
                                && self.commit_detail.as_ref().map(|d| &d.commit.sha)
                                    != Some(&commit.sha)
                            {
                                self.loading_commit_detail = true;
                                self.worker
                                    .send(GitCommand::LoadCommitDetail { repo: repo.clone(), commit });
                            }
                            if self.config.github_login.is_some()
                                && let Some((owner, repo_name, branch)) = slug_and_branch
                            {
                                self.worker.send(GitCommand::GitHubLoadRepoMeta {
                                    api_base: self.config.github_api_base.clone(),
                                    repo,
                                    owner,
                                    repo_name,
                                    branch,
                                });
                            }
                        }
                        Err(err) => {
                            self.banner = Some(BannerMessage {
                                is_error: true,
                                text: format!("Repository load failed: {err}"),
                            });
                        }
                    }
                }
                GitEvent::WorkingDiff { repo, path, result } => {
                    if self.config.active_repo.as_ref() != Some(&repo)
                        || self.selected_change_path.as_deref() != Some(path.as_str())
                    {
                        continue;
                    }
                    self.loading_diff = false;
                    match result {
                        Ok(diff) => {
                            self.image_cache.clear();
                            self.working_diff = Some(diff);
                        }
                        Err(err) => {
                            self.working_diff = Some(ParsedDiff::empty(
                                path,
                                Some(format!("Failed to load diff: {err}")),
                            ));
                        }
                    }
                }
                GitEvent::CommitDetail { repo, sha, result } => {
                    if self.config.active_repo.as_ref() != Some(&repo)
                        || self.selected_commit_sha.as_deref() != Some(sha.as_str())
                    {
                        continue;
                    }
                    self.loading_commit_detail = false;
                    match result {
                        Ok(detail) => {
                            let first_file = detail.files.first().map(|f| f.path.clone());
                            self.commit_detail = Some(detail);
                            self.selected_commit_file = first_file.clone();
                            self.commit_file_diff = None;
                            if let Some(path) = first_file {
                                self.request_commit_file_diff(repo, sha, path, false);
                            }
                        }
                        Err(err) => {
                            self.banner = Some(BannerMessage {
                                is_error: true,
                                text: format!("Failed to load commit detail: {err}"),
                            });
                        }
                    }
                }
                GitEvent::CommitFileDiff {
                    repo,
                    sha,
                    path,
                    result,
                } => {
                    if self.config.active_repo.as_ref() != Some(&repo)
                        || self.selected_commit_sha.as_deref() != Some(sha.as_str())
                        || self.selected_commit_file.as_deref() != Some(path.as_str())
                    {
                        continue;
                    }
                    self.loading_diff = false;
                    match result {
                        Ok(diff) => {
                            self.image_cache.clear();
                            self.commit_file_diff = Some(diff);
                        }
                        Err(err) => {
                            self.commit_file_diff = Some(ParsedDiff::empty(
                                path,
                                Some(format!("Failed to load commit diff: {err}")),
                            ));
                        }
                    }
                }
                GitEvent::SecretScanBlocked { repo, hits } => {
                    if self.config.active_repo.as_ref() == Some(&repo) {
                        self.busy_label = None;
                        self.modal = ActiveModal::SecretScanWarning { hits };
                    }
                }
                GitEvent::PushRejectedNonFastForward {
                    repo,
                    branch,
                    raw_error,
                } => {
                    if self.config.active_repo.as_ref() == Some(&repo) {
                        self.busy_label = None;
                        self.modal = ActiveModal::PushRejected { branch, raw_error };
                    }
                }
                GitEvent::OperationFinished {
                    action,
                    repo,
                    result,
                    restored_commit,
                    needs_refresh,
                    notify_user,
                } => {
                    self.busy_label = None;
                    match result {
                        Ok(msg) => {
                            if action == "Commit" {
                                self.commit_summary.clear();
                                self.commit_description.clear();
                                self.amend_mode = false;
                                self.selected_co_authors.clear();
                                self.excluded_diff_lines.clear();
                            }
                            if let Some((sum, body)) = restored_commit {
                                self.commit_summary = sum;
                                self.commit_description = body;
                            }
                            if notify_user && self.config.notifications_enabled {
                                send_macos_notification("GitHub Desktop", &msg);
                            }
                            self.banner = Some(BannerMessage {
                                is_error: false,
                                text: msg,
                            });
                        }
                        Err(err) => {
                            if notify_user && self.config.notifications_enabled {
                                send_macos_notification("GitHub Desktop", &format!("{action} failed"));
                            }
                            self.banner = Some(BannerMessage {
                                is_error: true,
                                text: format!("{action} failed: {err}"),
                            });
                        }
                    }
                    if needs_refresh && self.config.active_repo.as_ref() == Some(&repo) {
                        self.trigger_refresh();
                    }
                }
                GitEvent::RepoCreatedOrCloned { action, result } => {
                    self.busy_label = None;
                    match result {
                        Ok(path) => {
                            self.select_or_add_repo(path);
                            self.banner = Some(BannerMessage {
                                is_error: false,
                                text: format!("{action} completed."),
                            });
                        }
                        Err(err) => {
                            self.banner = Some(BannerMessage {
                                is_error: true,
                                text: format!("{action} failed: {err}"),
                            });
                        }
                    }
                }
                GitEvent::GitHubSignedIn { result } => match result {
                    Ok(acc) => {
                        let display = acc.name.unwrap_or_else(|| acc.login.clone());
                        self.config.github_login = Some(acc.login.clone());
                        let _ = self.config.save();
                        self.banner = Some(BannerMessage {
                            is_error: false,
                            text: format!("Signed in to GitHub as {display} (@{}).", acc.login),
                        });
                        self.trigger_refresh();
                    }
                    Err(err) => {
                        if matches!(self.modal, ActiveModal::Preferences { .. }) {
                            self.banner = Some(BannerMessage {
                                is_error: true,
                                text: format!("GitHub sign-in failed: {err}"),
                            });
                        }
                    }
                },
                GitEvent::GitHubSignedOut => {
                    self.config.github_login = None;
                    self.remote_repos.clear();
                    self.repo_meta = GitHubRepoMeta::default();
                    let _ = self.config.save();
                    self.banner = Some(BannerMessage {
                        is_error: false,
                        text: "Signed out of GitHub.".into(),
                    });
                }
                GitEvent::GitHubUserRepos { result } => {
                    self.loading_remote_repos = false;
                    match result {
                        Ok(repos) => self.remote_repos = repos,
                        Err(err) => {
                            self.banner = Some(BannerMessage {
                                is_error: true,
                                text: format!("Failed to load GitHub repositories: {err}"),
                            });
                        }
                    }
                }
                GitEvent::GitHubRepoMetaLoaded { repo, result } => {
                    if self.config.active_repo.as_ref() == Some(&repo)
                        && let Ok(meta) = result
                    {
                        self.repo_meta = meta;
                    }
                }
            }
        }
    }

    fn request_working_diff(
        &mut self,
        repo: PathBuf,
        change: crate::git::models::FileChange,
        force_full: bool,
    ) {
        self.loading_diff = true;
        self.worker.send(GitCommand::LoadWorkingDiff {
            repo,
            change,
            force_full,
            hide_whitespace: self.config.hide_whitespace,
            context_lines: self.context_lines,
        });
    }

    fn request_commit_file_diff(
        &mut self,
        repo: PathBuf,
        sha: String,
        path: String,
        force_full: bool,
    ) {
        self.loading_diff = true;
        self.worker.send(GitCommand::LoadCommitFileDiff {
            repo,
            sha,
            path,
            force_full,
            hide_whitespace: self.config.hide_whitespace,
            context_lines: self.context_lines,
        });
    }

    fn reload_active_diff(&mut self) {
        match self.tab {
            SidebarTab::Changes => {
                if let (Some(repo), Some(snap), Some(sel)) = (
                    self.config.active_repo.clone(),
                    self.snapshot.as_ref(),
                    self.selected_change_path.as_ref(),
                ) && let Some(change) = snap.changes.iter().find(|c| &c.path == sel).cloned()
                {
                    self.request_working_diff(repo, change, false);
                }
            }
            SidebarTab::History => {
                if let (Some(repo), Some(sha), Some(path)) = (
                    self.config.active_repo.clone(),
                    self.selected_commit_sha.clone(),
                    self.selected_commit_file.clone(),
                ) {
                    self.request_commit_file_diff(repo, sha, path, false);
                }
            }
        }
    }

    fn submit_commit(&mut self, bypass_secret_scan: bool) {
        if let (Some(repo), Some(snap)) =
            (self.config.active_repo.clone(), self.snapshot.as_ref())
        {
            let all_paths: Vec<String> = snap.changes.iter().map(|c| c.path.clone()).collect();
            let mut selected_paths = Vec::new();
            let mut partial_patches = HashMap::new();

            for c in &snap.changes {
                if self.excluded_paths.contains(&c.path) {
                    continue;
                }
                if let Some(excl) = self.excluded_diff_lines.get(&c.path)
                    && !excl.is_empty()
                    && let Some(ref wd) = self.working_diff
                    && wd.path == c.path
                {
                    if let Some(patch) = build_partial_patch(wd, excl) {
                        partial_patches.insert(c.path.clone(), patch);
                        selected_paths.push(c.path.clone());
                    }
                    continue;
                }
                selected_paths.push(c.path.clone());
            }

            self.busy_label = Some("Committing...".into());
            self.worker.send(GitCommand::Commit {
                repo,
                selected_paths,
                all_paths,
                partial_patches,
                summary: self.commit_summary.clone(),
                description: self.commit_description.clone(),
                amend: self.amend_mode,
                co_authors: self.selected_co_authors.clone(),
                bypass_secret_scan,
            });
        }
    }

    fn drain_menu_commands(&mut self, ctx: &Context) {
        for cmd in self.menu_bar.poll_commands() {
            self.execute_menu_command(ctx, cmd);
        }
    }

    fn execute_menu_command(&mut self, ctx: &Context, cmd: MenuCommand) {
        match cmd {
            MenuCommand::OpenPreferences => self.open_preferences(PrefsTab::Appearance),
            MenuCommand::InstallCliTool => match install_cli_tool() {
                Ok(msg) => {
                    self.banner = Some(BannerMessage {
                        is_error: false,
                        text: msg,
                    });
                }
                Err(err) => {
                    self.banner = Some(BannerMessage {
                        is_error: true,
                        text: err,
                    });
                }
            },
            MenuCommand::NewRepository => {
                self.open_dropdown = OpenDropdown::None;
                self.modal = ActiveModal::CreateRepo {
                    name: String::new(),
                    parent_dir: self.default_parent_dir(),
                    initial_branch: "main".into(),
                    create_readme: true,
                    error: None,
                };
            }
            MenuCommand::AddLocalRepository => {
                self.open_dropdown = OpenDropdown::None;
                self.modal = ActiveModal::AddLocalRepo {
                    path: String::new(),
                    error: None,
                };
            }
            MenuCommand::CloneRepository => self.open_clone_modal(),
            MenuCommand::ScanGitHubDir => {
                self.open_dropdown = OpenDropdown::None;
                self.scan_github_dir();
            }
            MenuCommand::FocusFilter => {
                self.open_dropdown = OpenDropdown::None;
                self.switch_tab(SidebarTab::History);
                self.focus_history_filter = true;
            }
            MenuCommand::ShowChanges => {
                self.open_dropdown = OpenDropdown::None;
                self.switch_tab(SidebarTab::Changes);
            }
            MenuCommand::ShowHistory => {
                self.open_dropdown = OpenDropdown::None;
                self.switch_tab(SidebarTab::History);
            }
            MenuCommand::ShowRepoList => {
                self.modal = ActiveModal::None;
                self.open_dropdown = if self.open_dropdown == OpenDropdown::Repository {
                    OpenDropdown::None
                } else {
                    self.repo_filter.clear();
                    OpenDropdown::Repository
                };
            }
            MenuCommand::ShowBranchList => {
                if self.snapshot.is_some() {
                    self.modal = ActiveModal::None;
                    self.open_dropdown = if self.open_dropdown == OpenDropdown::Branch {
                        OpenDropdown::None
                    } else {
                        self.branch_filter.clear();
                        OpenDropdown::Branch
                    };
                }
            }
            MenuCommand::ShowWorktreesList => {
                if self.snapshot.is_some() {
                    self.modal = ActiveModal::None;
                    self.open_dropdown = if self.open_dropdown == OpenDropdown::Worktrees {
                        OpenDropdown::None
                    } else {
                        OpenDropdown::Worktrees
                    };
                }
            }
            MenuCommand::GoToSummary => {
                self.open_dropdown = OpenDropdown::None;
                self.modal = ActiveModal::None;
                self.switch_tab(SidebarTab::Changes);
                self.focus_summary = true;
            }
            MenuCommand::ToggleStashedChanges => {
                self.switch_tab(SidebarTab::Changes);
                self.stash_expanded = !self.stash_expanded;
            }
            MenuCommand::ToggleChangesFilter => {
                self.switch_tab(SidebarTab::Changes);
                self.show_changes_filter = !self.show_changes_filter;
                if !self.show_changes_filter {
                    self.changes_filter.clear();
                }
            }
            MenuCommand::ToggleDiffMode => {
                self.config.diff_mode = match self.config.diff_mode {
                    DiffDisplayMode::Unified => DiffDisplayMode::Split,
                    DiffDisplayMode::Split => DiffDisplayMode::Unified,
                };
                let _ = self.config.save();
            }
            MenuCommand::IncreaseSidebarWidth => {
                self.config.sidebar_width = (self.config.sidebar_width + 30.0).clamp(220.0, 480.0);
                let _ = self.config.save();
            }
            MenuCommand::DecreaseSidebarWidth => {
                self.config.sidebar_width = (self.config.sidebar_width - 30.0).clamp(220.0, 480.0);
                let _ = self.config.save();
            }
            MenuCommand::ResetZoom => {
                self.zoom_factor = 1.0;
                ctx.set_zoom_factor(self.zoom_factor);
            }
            MenuCommand::ZoomIn => {
                self.zoom_factor = (self.zoom_factor + 0.1).clamp(0.75, 1.8);
                ctx.set_zoom_factor(self.zoom_factor);
            }
            MenuCommand::ZoomOut => {
                self.zoom_factor = (self.zoom_factor - 0.1).clamp(0.75, 1.8);
                ctx.set_zoom_factor(self.zoom_factor);
            }
            MenuCommand::RefreshRepo => self.trigger_refresh(),
            MenuCommand::Push => {
                if self.busy_label.is_none()
                    && let (Some(repo), Some(snap)) =
                        (self.config.active_repo.clone(), self.snapshot.as_ref())
                {
                    let set_upstream = snap.upstream.is_none() && !snap.detached_head;
                    self.busy_label = Some("Pushing...".into());
                    self.worker.send(GitCommand::Push {
                        repo,
                        set_upstream,
                        branch: snap.branch.clone(),
                        force_with_lease: false,
                    });
                }
            }
            MenuCommand::Pull => {
                if self.busy_label.is_none()
                    && let Some(repo) = self.config.active_repo.clone()
                {
                    self.busy_label = Some("Pulling...".into());
                    self.worker.send(GitCommand::Pull { repo });
                }
            }
            MenuCommand::Fetch => {
                if self.busy_label.is_none()
                    && let Some(repo) = self.config.active_repo.clone()
                {
                    self.busy_label = Some("Fetching...".into());
                    self.worker.send(GitCommand::Fetch { repo });
                }
            }
            MenuCommand::PublishRepository => self.open_publish_modal(),
            MenuCommand::RemoveRepository => {
                if let Some(active) = self.config.active_repo.clone() {
                    self.config.remove_repo(&active);
                    self.snapshot = None;
                    self.working_diff = None;
                    self.commit_detail = None;
                    self.trigger_refresh();
                }
            }
            MenuCommand::ViewOnGitHub => self.open_github_subpath(None),
            MenuCommand::OpenInTerminal => {
                if let Some(ref repo) = self.config.active_repo
                    && let Err(err) = open_in_terminal(repo)
                {
                    self.banner = Some(BannerMessage {
                        is_error: true,
                        text: err,
                    });
                }
            }
            MenuCommand::ShowInFinder => {
                if let Some(ref repo) = self.config.active_repo
                    && let Err(err) = open_in_finder(repo)
                {
                    self.banner = Some(BannerMessage {
                        is_error: true,
                        text: err,
                    });
                }
            }
            MenuCommand::OpenInEditor => {
                if let Some(ref repo) = self.config.active_repo
                    && let Err(err) = open_in_editor(&self.config.external_editor, repo)
                {
                    self.banner = Some(BannerMessage {
                        is_error: true,
                        text: err,
                    });
                }
            }
            MenuCommand::CreateIssueOnGitHub => self.open_github_subpath(Some("issues/new")),
            MenuCommand::NewWorktree => {
                if let Some(ref repo) = self.config.active_repo {
                    let default_path = repo
                        .parent()
                        .unwrap_or(repo)
                        .join(format!(
                            "{}-wt",
                            repo.file_name().and_then(|s| s.to_str()).unwrap_or("repo")
                        ))
                        .display()
                        .to_string();
                    self.open_dropdown = OpenDropdown::None;
                    self.modal = ActiveModal::CreateWorktree {
                        branch: String::new(),
                        path: default_path,
                        create_new_branch: true,
                    };
                }
            }
            MenuCommand::RepositorySettings => {
                if let Some(ref snap) = self.snapshot {
                    self.open_dropdown = OpenDropdown::None;
                    self.modal = ActiveModal::RepoSettings {
                        tab: RepoSettingsTab::Remote,
                        draft: snap.repo_config.clone(),
                        lfs_pattern_input: String::new(),
                    };
                }
            }
            MenuCommand::NewBranch => {
                if self.snapshot.is_some() {
                    self.open_dropdown = OpenDropdown::None;
                    self.modal = ActiveModal::CreateBranch {
                        name: String::new(),
                        start_point: None,
                        error: None,
                    };
                }
            }
            MenuCommand::RenameBranch => {
                if let Some(ref snap) = self.snapshot
                    && !snap.detached_head
                {
                    self.open_dropdown = OpenDropdown::None;
                    self.modal = ActiveModal::RenameBranch {
                        old_name: snap.branch.clone(),
                        new_name: snap.branch.clone(),
                        error: None,
                    };
                }
            }
            MenuCommand::DeleteCurrentBranch => {
                if let Some(ref snap) = self.snapshot
                    && !snap.detached_head
                {
                    self.open_dropdown = OpenDropdown::None;
                    self.modal = ActiveModal::ConfirmDeleteBranch {
                        name: snap.branch.clone(),
                        force: false,
                    };
                }
            }
            MenuCommand::DiscardAllChanges => {
                if let Some(ref snap) = self.snapshot
                    && !snap.changes.is_empty()
                {
                    self.open_dropdown = OpenDropdown::None;
                    self.modal = ActiveModal::ConfirmDiscard {
                        files: snap.changes.clone(),
                        is_all: true,
                    };
                }
            }
            MenuCommand::StashAllChanges => {
                if self.busy_label.is_none()
                    && let (Some(repo), Some(snap)) =
                        (self.config.active_repo.clone(), self.snapshot.as_ref())
                    && !snap.changes.is_empty()
                {
                    self.busy_label = Some("Stashing...".into());
                    self.worker.send(GitCommand::StashAll {
                        repo,
                        message: None,
                    });
                }
            }
            MenuCommand::MergeIntoCurrentBranch => {
                if self.snapshot.is_some() {
                    self.open_dropdown = OpenDropdown::None;
                    self.modal = ActiveModal::MergeBranch {
                        filter: String::new(),
                        selected: None,
                    };
                }
            }
            MenuCommand::RebaseCurrentBranch => {
                if self.snapshot.is_some() {
                    self.open_dropdown = OpenDropdown::None;
                    self.modal = ActiveModal::RebaseBranch {
                        filter: String::new(),
                        selected: None,
                    };
                }
            }
            MenuCommand::CompareOnGitHub => {
                if let Some(ref snap) = self.snapshot {
                    let sub = format!("compare/{}", snap.branch);
                    self.open_github_subpath(Some(&sub));
                }
            }
            MenuCommand::ViewBranchOnGitHub => {
                if let Some(ref snap) = self.snapshot {
                    let sub = format!("tree/{}", snap.branch);
                    self.open_github_subpath(Some(&sub));
                }
            }
            MenuCommand::CreatePullRequest => {
                if let Some(ref snap) = self.snapshot {
                    let sub = format!("pull/new/{}", snap.branch);
                    self.open_github_subpath(Some(&sub));
                }
            }
            MenuCommand::ShowKeyboardShortcuts => {
                self.open_dropdown = OpenDropdown::None;
                self.modal = ActiveModal::KeyboardShortcuts;
            }
            MenuCommand::ShowDocs => {
                let _ = open_url("https://docs.github.com/en/desktop");
            }
        }
    }

    fn open_clone_modal(&mut self) {
        self.open_dropdown = OpenDropdown::None;
        let is_signed_in = self.config.github_login.is_some();
        if is_signed_in && self.remote_repos.is_empty() && !self.loading_remote_repos {
            self.loading_remote_repos = true;
            self.worker.send(GitCommand::GitHubLoadUserRepos {
                api_base: self.config.github_api_base.clone(),
            });
        }
        self.modal = ActiveModal::CloneRepo {
            tab: if is_signed_in {
                CloneTab::GitHub
            } else {
                CloneTab::Url
            },
            repo_filter: String::new(),
            url: String::new(),
            parent_dir: self.default_parent_dir(),
            folder_name: String::new(),
            error: None,
        };
    }

    fn open_publish_modal(&mut self) {
        self.open_dropdown = OpenDropdown::None;
        let name = self
            .config
            .active_repo_entry()
            .map(|r| r.name.clone())
            .unwrap_or_default();
        self.modal = ActiveModal::PublishRepo {
            name,
            description: String::new(),
            private: true,
        };
    }

    fn open_github_subpath(&mut self, subpath: Option<&str>) {
        let Some(base) = self.snapshot.as_ref().and_then(|s| s.github_web_url()) else {
            self.banner = Some(BannerMessage {
                is_error: true,
                text: "No remote GitHub URL configured for this repository.".into(),
            });
            return;
        };
        let url = match subpath {
            Some(sub) => format!("{}/{sub}", base.trim_end_matches('/')),
            None => base,
        };
        if let Err(err) = open_url(&url) {
            self.banner = Some(BannerMessage {
                is_error: true,
                text: err,
            });
        }
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &Context) {
        if !matches!(self.modal, ActiveModal::None) {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.open_dropdown = OpenDropdown::None;
        }
    }

    fn trigger_refresh(&mut self) {
        if let Some(repo) = self.config.active_repo.clone() {
            self.loading_repo = true;
            self.worker.send(GitCommand::RefreshRepo { repo });
        }
    }

    fn select_or_add_repo(&mut self, path: PathBuf) {
        if !self.config.add_or_select_repo(path.clone()) {
            self.banner = Some(BannerMessage {
                is_error: true,
                text: format!("{} is not a valid Git repository.", path.display()),
            });
            return;
        }
        self.open_dropdown = OpenDropdown::None;
        self.snapshot = None;
        self.repo_meta = GitHubRepoMeta::default();
        self.working_diff = None;
        self.image_cache.clear();
        self.selected_change_path = None;
        self.excluded_paths.clear();
        self.excluded_diff_lines.clear();
        self.selected_commit_sha = None;
        self.commit_detail = None;
        self.selected_commit_file = None;
        self.commit_file_diff = None;
        self.amend_mode = false;
        self.banner = None;
        self.trigger_refresh();
    }

    fn switch_tab(&mut self, tab: SidebarTab) {
        self.tab = tab;
        if tab == SidebarTab::History
            && let (Some(repo), Some(snap)) =
                (self.config.active_repo.clone(), self.snapshot.as_ref())
        {
            let target = self
                .selected_commit_sha
                .as_ref()
                .and_then(|sha| snap.commits.iter().find(|c| &c.sha == sha))
                .or_else(|| snap.commits.first())
                .cloned();
            if let Some(commit) = target {
                self.selected_commit_sha = Some(commit.sha.clone());
                if self.commit_detail.as_ref().map(|d| &d.commit.sha) != Some(&commit.sha) {
                    self.loading_commit_detail = true;
                    self.worker.send(GitCommand::LoadCommitDetail { repo, commit });
                }
            }
        }
    }

    fn trigger_fetch_or_sync(&mut self) {
        if self.busy_label.is_some() {
            return;
        }
        let (Some(repo), Some(snap)) = (self.config.active_repo.clone(), self.snapshot.as_ref())
        else {
            return;
        };
        if snap.remote_url.is_none() {
            self.open_publish_modal();
            return;
        }
        if snap.upstream.is_none() && !snap.detached_head {
            self.busy_label = Some("Publishing...".into());
            self.worker.send(GitCommand::Push {
                repo,
                set_upstream: true,
                branch: snap.branch.clone(),
                force_with_lease: false,
            });
        } else if snap.behind > 0 {
            self.busy_label = Some("Pulling...".into());
            self.worker.send(GitCommand::Pull { repo });
        } else if snap.ahead > 0 {
            self.busy_label = Some("Pushing...".into());
            self.worker.send(GitCommand::Push {
                repo,
                set_upstream: false,
                branch: snap.branch.clone(),
                force_with_lease: false,
            });
        } else {
            self.busy_label = Some("Fetching...".into());
            self.worker.send(GitCommand::Fetch { repo });
        }
    }

    fn set_theme(&mut self, ctx: &Context, mode: ThemeMode) {
        self.config.theme = mode;
        self.palette = Palette::resolve(mode);
        self.palette.apply_to_ctx(ctx);
        let _ = self.config.save();
    }

    fn open_preferences(&mut self, tab: PrefsTab) {
        self.open_dropdown = OpenDropdown::None;
        self.modal = ActiveModal::Preferences {
            tab,
            token_input: String::new(),
            api_base_input: self.config.github_api_base.clone(),
            rss_mb: measure_process_rss_mb(),
        };
    }

    fn default_parent_dir(&self) -> String {
        dirs::home_dir()
            .map(|h| h.join("Documents").join("GitHub").display().to_string())
            .unwrap_or_else(|| ".".into())
    }

    fn scan_github_dir(&mut self) {
        let Some(home) = dirs::home_dir() else {
            return;
        };
        let root = home.join("Documents").join("GitHub");
        let found = discover_git_repos(&root);
        let mut added = 0usize;
        for entry in found {
            if !self.config.repositories.iter().any(|r| r.path == entry.path) {
                self.config.repositories.push(entry);
                added += 1;
            }
        }
        self.config.repositories.sort_by(|a, b| {
            a.display_name()
                .to_lowercase()
                .cmp(&b.display_name().to_lowercase())
        });
        if self.config.active_repo.is_none()
            && let Some(first) = self.config.repositories.first()
        {
            self.config.active_repo = Some(first.path.clone());
            self.trigger_refresh();
        }
        let _ = self.config.save();
        self.banner = Some(BannerMessage {
            is_error: false,
            text: format!(
                "Scanned ~/Documents/GitHub: {} total repositories ({added} newly added).",
                self.config.repositories.len()
            ),
        });
    }

    fn handle_toolbar_action(&mut self, ctx: &Context, action: ToolbarAction) {
        match action {
            ToolbarAction::ToggleRepoDropdown => {
                self.open_dropdown = if self.open_dropdown == OpenDropdown::Repository {
                    OpenDropdown::None
                } else {
                    self.repo_filter.clear();
                    OpenDropdown::Repository
                };
            }
            ToolbarAction::ToggleBranchDropdown => {
                self.open_dropdown = if self.open_dropdown == OpenDropdown::Branch {
                    OpenDropdown::None
                } else {
                    self.branch_filter.clear();
                    OpenDropdown::Branch
                };
            }
            ToolbarAction::ToggleWorktreesDropdown => {
                self.open_dropdown = if self.open_dropdown == OpenDropdown::Worktrees {
                    OpenDropdown::None
                } else {
                    OpenDropdown::Worktrees
                };
            }
            ToolbarAction::FetchOrSync => self.trigger_fetch_or_sync(),
            ToolbarAction::PublishRepo => self.open_publish_modal(),
            ToolbarAction::OpenCiChecks => {
                if let Some(ref url) = self.repo_meta.check_runs.details_url {
                    let _ = open_url(url);
                } else {
                    self.open_github_subpath(Some("actions"));
                }
            }
            ToolbarAction::Refresh => self.trigger_refresh(),
            ToolbarAction::CycleTheme => {
                let next = match self.config.theme {
                    ThemeMode::Dark => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::System,
                    ThemeMode::System => ThemeMode::Dark,
                };
                self.set_theme(ctx, next);
            }
            ToolbarAction::OpenPreferences => self.open_preferences(PrefsTab::Appearance),
        }
    }

    fn handle_dropdown_action(&mut self, action: DropdownAction) {
        match action {
            DropdownAction::Close => self.open_dropdown = OpenDropdown::None,
            DropdownAction::SelectRepo(path) => self.select_or_add_repo(path),
            DropdownAction::RemoveRepo(path) => {
                let was_active = self.config.active_repo.as_ref() == Some(&path);
                self.config.remove_repo(&path);
                if was_active {
                    self.snapshot = None;
                    self.working_diff = None;
                    self.commit_detail = None;
                    self.trigger_refresh();
                }
            }
            DropdownAction::OpenAddLocalModal => {
                self.open_dropdown = OpenDropdown::None;
                self.modal = ActiveModal::AddLocalRepo {
                    path: String::new(),
                    error: None,
                };
            }
            DropdownAction::OpenCloneModal => self.open_clone_modal(),
            DropdownAction::OpenCreateRepoModal => {
                self.open_dropdown = OpenDropdown::None;
                self.modal = ActiveModal::CreateRepo {
                    name: String::new(),
                    parent_dir: self.default_parent_dir(),
                    initial_branch: "main".into(),
                    create_readme: true,
                    error: None,
                };
            }
            DropdownAction::ScanGitHubFolder => {
                self.open_dropdown = OpenDropdown::None;
                self.scan_github_dir();
            }
            DropdownAction::CheckoutBranch { name, is_remote } => {
                self.open_dropdown = OpenDropdown::None;
                let has_changes = self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| !s.changes.is_empty());
                if has_changes {
                    self.modal = ActiveModal::BranchSwitchGuard {
                        target_branch: name,
                        is_remote,
                    };
                } else if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Switching...".into());
                    self.worker.send(GitCommand::CheckoutBranch {
                        repo,
                        branch: name,
                        is_remote,
                        stash_first: false,
                    });
                }
            }
            DropdownAction::CheckoutPullRequest { number, head_ref } => {
                self.open_dropdown = OpenDropdown::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some(format!("Checking out PR #{number}..."));
                    self.worker.send(GitCommand::CheckoutPullRequest {
                        repo,
                        number,
                        head_ref,
                    });
                }
            }
            DropdownAction::OpenExternalUrl(url) => {
                let _ = open_url(&url);
            }
            DropdownAction::OpenCreateBranchModal => {
                self.open_dropdown = OpenDropdown::None;
                self.modal = ActiveModal::CreateBranch {
                    name: String::new(),
                    start_point: None,
                    error: None,
                };
            }
            DropdownAction::MergeBranch(source_branch) => {
                self.open_dropdown = OpenDropdown::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Merging...".into());
                    self.worker.send(GitCommand::MergeBranch {
                        repo,
                        source_branch,
                    });
                }
            }
            DropdownAction::DeleteBranch(name) => {
                self.open_dropdown = OpenDropdown::None;
                self.modal = ActiveModal::ConfirmDeleteBranch { name, force: false };
            }
            DropdownAction::OpenSignInPreferences => self.open_preferences(PrefsTab::Accounts),
            DropdownAction::OpenCreateWorktreeModal => {
                self.execute_menu_command_no_ctx(MenuCommand::NewWorktree);
            }
            DropdownAction::RemoveWorktree(worktree_path) => {
                self.open_dropdown = OpenDropdown::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Removing worktree...".into());
                    self.worker.send(GitCommand::RemoveWorktree {
                        repo,
                        worktree_path,
                    });
                }
            }
        }
    }

    fn execute_menu_command_no_ctx(&mut self, cmd: MenuCommand) {
        if cmd == MenuCommand::NewWorktree
            && let Some(ref repo) = self.config.active_repo
        {
            let default_path = repo
                .parent()
                .unwrap_or(repo)
                .join(format!(
                    "{}-wt",
                    repo.file_name().and_then(|s| s.to_str()).unwrap_or("repo")
                ))
                .display()
                .to_string();
            self.open_dropdown = OpenDropdown::None;
            self.modal = ActiveModal::CreateWorktree {
                branch: String::new(),
                path: default_path,
                create_new_branch: true,
            };
        }
    }

    fn handle_sidebar_action(&mut self, ctx: &Context, action: SidebarAction) {
        match action {
            SidebarAction::SelectTab(tab) => self.switch_tab(tab),
            SidebarAction::SelectChange(path) => {
                self.selected_change_path = Some(path.clone());
                self.working_diff = None;
                self.image_cache.clear();
                if let (Some(repo), Some(snap)) =
                    (self.config.active_repo.clone(), self.snapshot.as_ref())
                    && let Some(change) = snap.changes.iter().find(|c| c.path == path).cloned()
                {
                    self.request_working_diff(repo, change, false);
                }
            }
            SidebarAction::ToggleIncludeFile(path) => {
                if !self.excluded_paths.remove(&path) {
                    self.excluded_paths.insert(path);
                }
            }
            SidebarAction::ToggleIncludeAll(include_all) => {
                if include_all {
                    self.excluded_paths.clear();
                } else if let Some(ref snap) = self.snapshot {
                    self.excluded_paths = snap.changes.iter().map(|c| c.path.clone()).collect();
                }
            }
            SidebarAction::Commit => self.submit_commit(false),
            SidebarAction::ToggleAmend(enabled) => {
                if enabled
                    && self.commit_summary.trim().is_empty()
                    && let Some(ref last) = self.snapshot.as_ref().and_then(|s| s.last_commit.clone())
                {
                    self.commit_summary = last.summary.clone();
                    self.commit_description = last.body.clone();
                }
            }
            SidebarAction::UndoLastCommit => {
                if let (Some(repo), Some(snap)) =
                    (self.config.active_repo.clone(), self.snapshot.as_ref())
                    && let Some(ref last) = snap.last_commit
                {
                    self.busy_label = Some("Undoing...".into());
                    self.worker.send(GitCommand::UndoLastCommit {
                        repo,
                        summary: last.summary.clone(),
                        body: last.body.clone(),
                    });
                }
            }
            SidebarAction::RequestDiscardFile(file) => {
                self.modal = ActiveModal::ConfirmDiscard {
                    files: vec![file],
                    is_all: false,
                };
            }
            SidebarAction::RequestDiscardAll => {
                if let Some(ref snap) = self.snapshot {
                    self.modal = ActiveModal::ConfirmDiscard {
                        files: snap.changes.clone(),
                        is_all: true,
                    };
                }
            }
            SidebarAction::StashAll => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Stashing...".into());
                    self.worker.send(GitCommand::StashAll {
                        repo,
                        message: None,
                    });
                }
            }
            SidebarAction::PopStash(index) => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Restoring...".into());
                    self.worker.send(GitCommand::PopStash { repo, index });
                }
            }
            SidebarAction::DropStash(index) => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Dropping...".into());
                    self.worker.send(GitCommand::DropStash { repo, index });
                }
            }
            SidebarAction::SelectCommit(sha) => {
                self.selected_commit_sha = Some(sha.clone());
                self.commit_detail = None;
                self.selected_commit_file = None;
                self.commit_file_diff = None;
                self.image_cache.clear();
                if let (Some(repo), Some(snap)) =
                    (self.config.active_repo.clone(), self.snapshot.as_ref())
                    && let Some(commit) = snap.commits.iter().find(|c| c.sha == sha).cloned()
                {
                    self.loading_commit_detail = true;
                    self.worker.send(GitCommand::LoadCommitDetail { repo, commit });
                }
            }
            SidebarAction::RevertCommit(sha) => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Reverting...".into());
                    self.worker.send(GitCommand::RevertCommit { repo, sha });
                }
            }
            SidebarAction::CherryPickCommit(sha) => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Cherry-picking...".into());
                    self.worker.send(GitCommand::CherryPickCommit { repo, sha });
                }
            }
            SidebarAction::OpenCreateBranchFromCommit(sha) => {
                self.modal = ActiveModal::CreateBranch {
                    name: String::new(),
                    start_point: Some(sha),
                    error: None,
                };
            }
            SidebarAction::OpenCreateTagModal(sha) => {
                self.modal = ActiveModal::CreateTag {
                    sha,
                    name: String::new(),
                };
            }
            SidebarAction::DeleteTag(name) => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Deleting tag...".into());
                    self.worker.send(GitCommand::DeleteTag { repo, name });
                }
            }
            SidebarAction::ResetToCommit { sha, mode } => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Resetting...".into());
                    self.worker.send(GitCommand::ResetToCommit { repo, sha, mode });
                }
            }
            SidebarAction::SquashLastTwo(summary) => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Squashing...".into());
                    self.worker.send(GitCommand::SquashWithParent { repo, summary });
                }
            }
            SidebarAction::OpenCommitOnGitHub(sha) => {
                let sub = format!("commit/{sha}");
                self.open_github_subpath(Some(&sub));
            }
            SidebarAction::OpenConflictsModal => {
                self.modal = ActiveModal::MergeConflicts;
            }
            SidebarAction::ContinueMergeOrRebase => {
                if let (Some(repo), Some(snap)) =
                    (self.config.active_repo.clone(), self.snapshot.as_ref())
                {
                    self.busy_label = Some("Continuing...".into());
                    self.worker.send(GitCommand::ContinueMergeOrRebase {
                        repo,
                        state: snap.merge_state,
                    });
                }
            }
            SidebarAction::AbortMergeOrRebase => {
                if let (Some(repo), Some(snap)) =
                    (self.config.active_repo.clone(), self.snapshot.as_ref())
                {
                    self.busy_label = Some("Aborting...".into());
                    self.worker.send(GitCommand::AbortMergeOrRebase {
                        repo,
                        state: snap.merge_state,
                    });
                }
            }
            SidebarAction::CopyPath(path) => {
                ctx.copy_text(path);
                self.banner = Some(BannerMessage {
                    is_error: false,
                    text: "Copied file path to clipboard.".into(),
                });
            }
            SidebarAction::CopySha(sha) => {
                ctx.copy_text(sha.clone());
                self.banner = Some(BannerMessage {
                    is_error: false,
                    text: format!("Copied SHA {} to clipboard.", &sha[..sha.len().min(7)]),
                });
            }
            SidebarAction::RevealInFinder(rel_path) => {
                if let Some(ref repo) = self.config.active_repo {
                    let target = repo.join(&rel_path);
                    let dir = target.parent().unwrap_or(repo);
                    if let Err(err) = open_in_finder(dir) {
                        self.banner = Some(BannerMessage {
                            is_error: true,
                            text: err,
                        });
                    }
                }
            }
        }
    }

    fn handle_main_action(&mut self, ctx: &Context, action: MainPaneAction) {
        match action {
            MainPaneAction::OpenAddLocalModal => {
                self.modal = ActiveModal::AddLocalRepo {
                    path: String::new(),
                    error: None,
                };
            }
            MainPaneAction::OpenCloneModal => self.open_clone_modal(),
            MainPaneAction::OpenCreateRepoModal => {
                self.modal = ActiveModal::CreateRepo {
                    name: String::new(),
                    parent_dir: self.default_parent_dir(),
                    initial_branch: "main".into(),
                    create_readme: true,
                    error: None,
                };
            }
            MainPaneAction::ScanGitHubFolder => self.scan_github_dir(),
            MainPaneAction::OpenPublishModal => self.open_publish_modal(),
            MainPaneAction::OpenInEditor => {
                if let Some(ref repo) = self.config.active_repo
                    && let Err(err) = open_in_editor(&self.config.external_editor, repo)
                {
                    self.banner = Some(BannerMessage {
                        is_error: true,
                        text: err,
                    });
                }
            }
            MainPaneAction::OpenInFinder => {
                if let Some(ref repo) = self.config.active_repo
                    && let Err(err) = open_in_finder(repo)
                {
                    self.banner = Some(BannerMessage {
                        is_error: true,
                        text: err,
                    });
                }
            }
            MainPaneAction::OpenInTerminal => {
                if let Some(ref repo) = self.config.active_repo
                    && let Err(err) = open_in_terminal(repo)
                {
                    self.banner = Some(BannerMessage {
                        is_error: true,
                        text: err,
                    });
                }
            }
            MainPaneAction::OpenOnGitHub(url) => {
                if let Err(err) = open_url(&url) {
                    self.banner = Some(BannerMessage {
                        is_error: true,
                        text: err,
                    });
                }
            }
            MainPaneAction::SetDiffMode(mode) => {
                self.config.diff_mode = mode;
                let _ = self.config.save();
            }
            MainPaneAction::ToggleHideWhitespace => {
                self.config.hide_whitespace = !self.config.hide_whitespace;
                let _ = self.config.save();
                self.reload_active_diff();
            }
            MainPaneAction::CycleContextLines => {
                self.context_lines = match self.context_lines {
                    3 => 15,
                    15 => 1000,
                    _ => 3,
                };
                self.reload_active_diff();
            }
            MainPaneAction::LoadFullWorkingDiff => {
                if let (Some(repo), Some(snap), Some(sel)) = (
                    self.config.active_repo.clone(),
                    self.snapshot.as_ref(),
                    self.selected_change_path.as_ref(),
                ) && let Some(change) = snap.changes.iter().find(|c| &c.path == sel).cloned()
                {
                    self.request_working_diff(repo, change, true);
                }
            }
            MainPaneAction::LoadFullCommitDiff(sha, path) => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.request_commit_file_diff(repo, sha, path, true);
                }
            }
            MainPaneAction::ToggleDiffLine(line_id) => {
                if let Some(path) = self.selected_change_path.clone() {
                    let set = self.excluded_diff_lines.entry(path.clone()).or_default();
                    if !set.remove(&line_id) {
                        set.insert(line_id);
                    }
                    if let Some(ref wd) = self.working_diff
                        && wd.path == path
                    {
                        let total_ids = wd.changeable_line_ids();
                        if !total_ids.is_empty() && total_ids.iter().all(|id| set.contains(id)) {
                            self.excluded_paths.insert(path);
                        } else {
                            self.excluded_paths.remove(&path);
                        }
                    }
                }
            }
            MainPaneAction::ToggleDiffHunk(line_ids, include) => {
                if let Some(path) = self.selected_change_path.clone() {
                    let set = self.excluded_diff_lines.entry(path.clone()).or_default();
                    for id in line_ids {
                        if include {
                            set.remove(&id);
                        } else {
                            set.insert(id);
                        }
                    }
                    if include {
                        self.excluded_paths.remove(&path);
                    }
                }
            }
            MainPaneAction::RequestDiscardChange(change) => {
                self.modal = ActiveModal::ConfirmDiscard {
                    files: vec![change],
                    is_all: false,
                };
            }
            MainPaneAction::ResolveConflict { path, strategy } => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Resolving...".into());
                    self.worker.send(GitCommand::ResolveConflict {
                        repo,
                        path,
                        strategy,
                    });
                }
            }
            MainPaneAction::SelectCommitFile(path) => {
                self.selected_commit_file = Some(path.clone());
                self.commit_file_diff = None;
                self.image_cache.clear();
                if let (Some(repo), Some(sha)) = (
                    self.config.active_repo.clone(),
                    self.selected_commit_sha.clone(),
                ) {
                    self.request_commit_file_diff(repo, sha, path, false);
                }
            }
            MainPaneAction::CopySha(sha) => {
                ctx.copy_text(sha.clone());
                self.banner = Some(BannerMessage {
                    is_error: false,
                    text: format!("Copied commit SHA {} to clipboard.", &sha[..sha.len().min(7)]),
                });
            }
            MainPaneAction::DismissBanner => self.banner = None,
            MainPaneAction::RetryRefresh => self.trigger_refresh(),
        }
    }

    fn handle_modal_action(&mut self, ctx: &Context, action: ModalAction) {
        match action {
            ModalAction::Close => self.modal = ActiveModal::None,
            ModalAction::ConfirmAddLocal(path) => {
                self.modal = ActiveModal::None;
                self.select_or_add_repo(path);
            }
            ModalAction::ConfirmClone { url, destination } => {
                self.modal = ActiveModal::None;
                self.busy_label = Some("Cloning...".into());
                self.worker.send(GitCommand::CloneRepo { url, destination });
            }
            ModalAction::ConfirmCreateRepo {
                path,
                initial_branch,
                create_readme,
            } => {
                self.modal = ActiveModal::None;
                self.busy_label = Some("Creating...".into());
                self.worker.send(GitCommand::InitRepo {
                    path,
                    initial_branch,
                    create_readme,
                });
            }
            ModalAction::ConfirmPublishRepo {
                name,
                description,
                private,
            } => {
                self.modal = ActiveModal::None;
                if let (Some(repo), Some(snap)) =
                    (self.config.active_repo.clone(), self.snapshot.as_ref())
                {
                    self.busy_label = Some("Publishing...".into());
                    self.worker.send(GitCommand::GitHubPublishRepo {
                        api_base: self.config.github_api_base.clone(),
                        repo,
                        name,
                        description,
                        private,
                        branch: snap.branch.clone(),
                    });
                }
            }
            ModalAction::ConfirmCreateBranch { name, start_point } => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Creating branch...".into());
                    self.worker.send(GitCommand::CreateBranch {
                        repo,
                        name,
                        start_point,
                    });
                }
            }
            ModalAction::ConfirmCreateTag { sha, name } => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Creating tag...".into());
                    self.worker.send(GitCommand::CreateTag { repo, name, sha });
                }
            }
            ModalAction::ConfirmRenameBranch { old_name, new_name } => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Renaming branch...".into());
                    self.worker.send(GitCommand::RenameBranch {
                        repo,
                        old_name,
                        new_name,
                    });
                }
            }
            ModalAction::ConfirmDeleteBranch { name, force } => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Deleting branch...".into());
                    self.worker
                        .send(GitCommand::DeleteBranch { repo, name, force });
                }
            }
            ModalAction::ConfirmBranchSwitch {
                branch,
                is_remote,
                stash_first,
            } => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Switching...".into());
                    self.worker.send(GitCommand::CheckoutBranch {
                        repo,
                        branch,
                        is_remote,
                        stash_first,
                    });
                }
            }
            ModalAction::ConfirmMergeBranch(source_branch) => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Merging...".into());
                    self.worker.send(GitCommand::MergeBranch {
                        repo,
                        source_branch,
                    });
                }
            }
            ModalAction::ConfirmRebaseBranch(onto_branch) => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Rebasing...".into());
                    self.worker
                        .send(GitCommand::RebaseBranch { repo, onto_branch });
                }
            }
            ModalAction::ResolveConflict { path, strategy } => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Resolving...".into());
                    self.worker.send(GitCommand::ResolveConflict {
                        repo,
                        path,
                        strategy,
                    });
                }
            }
            ModalAction::OpenFileInEditor => {
                if let Some(ref repo) = self.config.active_repo {
                    let _ = open_in_editor(&self.config.external_editor, repo);
                }
            }
            ModalAction::ContinueMergeOrRebase => {
                self.modal = ActiveModal::None;
                if let (Some(repo), Some(snap)) =
                    (self.config.active_repo.clone(), self.snapshot.as_ref())
                {
                    self.busy_label = Some("Continuing...".into());
                    self.worker.send(GitCommand::ContinueMergeOrRebase {
                        repo,
                        state: snap.merge_state,
                    });
                }
            }
            ModalAction::AbortMergeOrRebase => {
                self.modal = ActiveModal::None;
                if let (Some(repo), Some(snap)) =
                    (self.config.active_repo.clone(), self.snapshot.as_ref())
                {
                    self.busy_label = Some("Aborting...".into());
                    self.worker.send(GitCommand::AbortMergeOrRebase {
                        repo,
                        state: snap.merge_state,
                    });
                }
            }
            ModalAction::PullBeforePush => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Pulling...".into());
                    self.worker.send(GitCommand::Pull { repo });
                }
            }
            ModalAction::ConfirmForcePush(branch) => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Force pushing...".into());
                    self.worker.send(GitCommand::Push {
                        repo,
                        set_upstream: false,
                        branch,
                        force_with_lease: true,
                    });
                }
            }
            ModalAction::ConfirmCommitBypassSecrets => {
                self.modal = ActiveModal::None;
                self.submit_commit(true);
            }
            ModalAction::ConfirmCreateWorktree {
                path,
                branch,
                create_new_branch,
            } => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Creating worktree...".into());
                    self.worker.send(GitCommand::CreateWorktree {
                        repo,
                        path,
                        branch,
                        create_new_branch,
                    });
                }
            }
            ModalAction::SaveRepoSettings(settings) => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Saving settings...".into());
                    self.worker.send(GitCommand::SaveRepoSettings { repo, settings });
                }
            }
            ModalAction::TrackLfsPattern(pattern) => {
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Tracking LFS...".into());
                    self.worker.send(GitCommand::TrackLfsPattern { repo, pattern });
                }
            }
            ModalAction::ConfirmDiscard(files) => {
                self.modal = ActiveModal::None;
                if let Some(repo) = self.config.active_repo.clone() {
                    self.busy_label = Some("Discarding...".into());
                    self.worker.send(GitCommand::DiscardFiles { repo, files });
                }
            }
            ModalAction::GitHubSignIn { api_base, token } => {
                let base = if api_base.is_empty() {
                    "https://api.github.com".to_string()
                } else {
                    api_base
                };
                self.config.github_api_base = base.clone();
                let _ = self.config.save();
                self.worker
                    .send(GitCommand::GitHubSignIn { api_base: base, token });
            }
            ModalAction::GitHubSignInFromGhCli { api_base } => {
                let base = if api_base.is_empty() {
                    "https://api.github.com".to_string()
                } else {
                    api_base
                };
                self.config.github_api_base = base.clone();
                let _ = self.config.save();
                self.worker
                    .send(GitCommand::GitHubSignInFromGhCli { api_base: base });
            }
            ModalAction::GitHubSignOut => {
                self.worker.send(GitCommand::GitHubSignOut);
            }
            ModalAction::RefreshGitHubRepos => {
                self.loading_remote_repos = true;
                self.worker.send(GitCommand::GitHubLoadUserRepos {
                    api_base: self.config.github_api_base.clone(),
                });
            }
            ModalAction::InstallCliTool => {
                self.execute_menu_command(ctx, MenuCommand::InstallCliTool);
            }
            ModalAction::UpdatePreferences {
                theme,
                diff_mode,
                editor,
                syntax_highlight,
                notifications_enabled,
                auto_watch,
            } => {
                self.config.diff_mode = diff_mode;
                self.config.external_editor = editor;
                self.config.syntax_highlight = syntax_highlight;
                self.config.notifications_enabled = notifications_enabled;
                self.config.auto_watch = auto_watch;
                if self.config.theme != theme {
                    self.set_theme(ctx, theme);
                } else {
                    let _ = self.config.save();
                }
            }
        }
    }
}

impl eframe::App for DesktopApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.sync_watcher(ctx);
        self.drain_worker_events();
        self.drain_menu_commands(ctx);
        self.handle_keyboard_shortcuts(ctx);

        let mut toolbar_action = None;
        let mut sidebar_action = None;
        let mut main_action = None;

        TopBottomPanel::top("desktop-app-toolbar")
            .exact_height(TOOLBAR_HEIGHT)
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let active_name = self.config.active_repo_entry().map(|r| r.display_name());
                toolbar_action = show_toolbar(
                    ui,
                    ToolbarParams {
                        palette: &self.palette,
                        sidebar_width: self.config.sidebar_width,
                        active_repo_name: active_name,
                        snapshot: self.snapshot.as_ref(),
                        check_runs: Some(&self.repo_meta.check_runs),
                        open_pr_count: self.repo_meta.pull_requests.len(),
                        open_dropdown: self.open_dropdown,
                        busy_label: self.busy_label.as_deref(),
                        theme_mode: self.config.theme,
                        github_login: self.config.github_login.as_deref(),
                    },
                );
            });

        if !self.config.repositories.is_empty() {
            let panel_resp = SidePanel::left("repository-sidebar")
                .resizable(true)
                .default_width(self.config.sidebar_width)
                .min_width(220.0)
                .max_width(480.0)
                .frame(
                    egui::Frame::new()
                        .fill(self.palette.box_bg)
                        .stroke(egui::Stroke::NONE),
                )
                .show(ctx, |ui| {
                    sidebar_action = show_sidebar(
                        ui,
                        SidebarParams {
                            palette: &self.palette,
                            tab: self.tab,
                            snapshot: self.snapshot.as_ref(),
                            issues: &self.repo_meta.issues,
                            loading_repo: self.loading_repo,
                            busy_label: self.busy_label.as_deref(),
                            selected_change_path: self.selected_change_path.as_deref(),
                            excluded_paths: &self.excluded_paths,
                            show_changes_filter: self.show_changes_filter,
                            changes_filter: &mut self.changes_filter,
                            commit_summary: &mut self.commit_summary,
                            commit_description: &mut self.commit_description,
                            amend_mode: &mut self.amend_mode,
                            show_co_authors: &mut self.show_co_authors,
                            selected_co_authors: &mut self.selected_co_authors,
                            history_filter: &mut self.history_filter,
                            selected_commit_sha: self.selected_commit_sha.as_deref(),
                            stash_expanded: &mut self.stash_expanded,
                            focus_summary: &mut self.focus_summary,
                            focus_history_filter: &mut self.focus_history_filter,
                        },
                    );
                });
            let new_w = panel_resp.response.rect.width();
            if (new_w - self.config.sidebar_width).abs() > 1.0 {
                self.config.sidebar_width = new_w;
            }
        }

        let empty_set = HashSet::new();
        CentralPanel::default()
            .frame(egui::Frame::new().fill(self.palette.background))
            .show(ctx, |ui| {
                let selected_change = self.snapshot.as_ref().and_then(|snap| {
                    self.selected_change_path
                        .as_deref()
                        .and_then(|p| snap.changes.iter().find(|c| c.path == p))
                });
                let excl_lines = self
                    .selected_change_path
                    .as_ref()
                    .and_then(|p| self.excluded_diff_lines.get(p))
                    .unwrap_or(&empty_set);
                main_action = show_main_pane(
                    ui,
                    MainPaneParams {
                        palette: &self.palette,
                        tab: self.tab,
                        has_any_repos: !self.config.repositories.is_empty(),
                        snapshot: self.snapshot.as_ref(),
                        branch_rules: &self.repo_meta.branch_rules,
                        loading_repo: self.loading_repo,
                        loading_diff: self.loading_diff,
                        diff_mode: self.config.diff_mode,
                        hide_whitespace: self.config.hide_whitespace,
                        context_lines: self.context_lines,
                        syntax_highlight: self.config.syntax_highlight,
                        selected_change,
                        working_diff: self.working_diff.as_ref(),
                        excluded_diff_lines: excl_lines,
                        commit_detail: self.commit_detail.as_ref(),
                        loading_commit_detail: self.loading_commit_detail,
                        selected_commit_file: self.selected_commit_file.as_deref(),
                        commit_file_diff: self.commit_file_diff.as_ref(),
                        history_files_width: &mut self.config.history_files_width,
                        image_cache: &mut self.image_cache,
                        external_editor: &self.config.external_editor,
                        banner: self.banner.as_ref(),
                    },
                );
            });

        let dropdown_action = match self.open_dropdown {
            OpenDropdown::None => None,
            OpenDropdown::Repository => show_repo_dropdown(
                ctx,
                &self.palette,
                &self.config.repositories,
                self.config.active_repo.as_ref(),
                &mut self.repo_filter,
            ),
            OpenDropdown::Branch => {
                let branches = self
                    .snapshot
                    .as_ref()
                    .map(|s| s.branches.as_slice())
                    .unwrap_or(&[]);
                let cur = self
                    .snapshot
                    .as_ref()
                    .map(|s| s.branch.as_str())
                    .unwrap_or("");
                show_branch_dropdown(
                    ctx,
                    &self.palette,
                    self.config.sidebar_width.clamp(220.0, 360.0),
                    branches,
                    &self.repo_meta.pull_requests,
                    self.config.github_login.is_some(),
                    cur,
                    &mut self.branch_tab,
                    &mut self.branch_filter,
                )
            }
            OpenDropdown::Worktrees => {
                let worktrees = self
                    .snapshot
                    .as_ref()
                    .map(|s| s.worktrees.as_slice())
                    .unwrap_or(&[]);
                show_worktrees_dropdown(
                    ctx,
                    &self.palette,
                    worktrees,
                    self.config.active_repo.as_ref(),
                )
            }
        };

        let modal_action = show_modal(
            ctx,
            &self.palette,
            &mut self.modal,
            &self.config,
            self.snapshot.as_ref(),
            &self.remote_repos,
            self.loading_remote_repos,
        );

        if let Some(a) = toolbar_action {
            self.handle_toolbar_action(ctx, a);
        }
        if let Some(a) = dropdown_action {
            self.handle_dropdown_action(a);
        }
        if let Some(a) = sidebar_action {
            self.handle_sidebar_action(ctx, a);
        }
        if let Some(a) = main_action {
            self.handle_main_action(ctx, a);
        }
        if let Some(a) = modal_action {
            self.handle_modal_action(ctx, a);
        }
    }
}

impl Drop for DesktopApp {
    fn drop(&mut self) {
        let _ = self.config.save();
    }
}
