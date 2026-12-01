use std::sync::mpsc::{self, Receiver};

use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    OpenPreferences,
    InstallCliTool,
    NewRepository,
    AddLocalRepository,
    CloneRepository,
    ScanGitHubDir,
    FocusFilter,
    ShowChanges,
    ShowHistory,
    ShowRepoList,
    ShowBranchList,
    ShowWorktreesList,
    GoToSummary,
    ToggleStashedChanges,
    ToggleChangesFilter,
    ToggleDiffMode,
    IncreaseSidebarWidth,
    DecreaseSidebarWidth,
    ResetZoom,
    ZoomIn,
    ZoomOut,
    RefreshRepo,
    Push,
    Pull,
    Fetch,
    PublishRepository,
    RemoveRepository,
    ViewOnGitHub,
    OpenInTerminal,
    ShowInFinder,
    OpenInEditor,
    CreateIssueOnGitHub,
    NewWorktree,
    RepositorySettings,
    NewBranch,
    RenameBranch,
    DeleteCurrentBranch,
    DiscardAllChanges,
    StashAllChanges,
    MergeIntoCurrentBranch,
    RebaseCurrentBranch,
    CompareOnGitHub,
    ViewBranchOnGitHub,
    CreatePullRequest,
    ShowKeyboardShortcuts,
    ShowDocs,
}

impl MenuCommand {
    pub fn id(self) -> &'static str {
        match self {
            Self::OpenPreferences => "preferences",
            Self::InstallCliTool => "install-cli",
            Self::NewRepository => "new-repository",
            Self::AddLocalRepository => "add-local-repository",
            Self::CloneRepository => "clone-repository",
            Self::ScanGitHubDir => "scan-github-dir",
            Self::FocusFilter => "find",
            Self::ShowChanges => "show-changes",
            Self::ShowHistory => "show-history",
            Self::ShowRepoList => "show-repository-list",
            Self::ShowBranchList => "show-branches-list",
            Self::ShowWorktreesList => "show-worktrees-list",
            Self::GoToSummary => "go-to-commit-message",
            Self::ToggleStashedChanges => "toggle-stashed-changes",
            Self::ToggleChangesFilter => "toggle-changes-filter",
            Self::ToggleDiffMode => "toggle-diff-mode",
            Self::IncreaseSidebarWidth => "increase-sidebar-width",
            Self::DecreaseSidebarWidth => "decrease-sidebar-width",
            Self::ResetZoom => "reset-zoom",
            Self::ZoomIn => "zoom-in",
            Self::ZoomOut => "zoom-out",
            Self::RefreshRepo => "refresh-repo",
            Self::Push => "push",
            Self::Pull => "pull",
            Self::Fetch => "fetch",
            Self::PublishRepository => "publish-repository",
            Self::RemoveRepository => "remove-repository",
            Self::ViewOnGitHub => "view-repository-on-github",
            Self::OpenInTerminal => "open-in-shell",
            Self::ShowInFinder => "open-working-directory",
            Self::OpenInEditor => "open-external-editor",
            Self::CreateIssueOnGitHub => "create-issue-on-github",
            Self::NewWorktree => "create-worktree",
            Self::RepositorySettings => "show-repository-settings",
            Self::NewBranch => "create-branch",
            Self::RenameBranch => "rename-branch",
            Self::DeleteCurrentBranch => "delete-branch",
            Self::DiscardAllChanges => "discard-all-changes",
            Self::StashAllChanges => "stash-all-changes",
            Self::MergeIntoCurrentBranch => "merge-branch",
            Self::RebaseCurrentBranch => "rebase-branch",
            Self::CompareOnGitHub => "compare-on-github",
            Self::ViewBranchOnGitHub => "branch-on-github",
            Self::CreatePullRequest => "create-pull-request",
            Self::ShowKeyboardShortcuts => "show-keyboard-shortcuts",
            Self::ShowDocs => "show-docs",
        }
    }

    pub fn from_id(id: &MenuId) -> Option<Self> {
        match id.as_ref() {
            "preferences" => Some(Self::OpenPreferences),
            "install-cli" => Some(Self::InstallCliTool),
            "new-repository" => Some(Self::NewRepository),
            "add-local-repository" => Some(Self::AddLocalRepository),
            "clone-repository" => Some(Self::CloneRepository),
            "scan-github-dir" => Some(Self::ScanGitHubDir),
            "find" => Some(Self::FocusFilter),
            "show-changes" => Some(Self::ShowChanges),
            "show-history" => Some(Self::ShowHistory),
            "show-repository-list" => Some(Self::ShowRepoList),
            "show-branches-list" => Some(Self::ShowBranchList),
            "show-worktrees-list" => Some(Self::ShowWorktreesList),
            "go-to-commit-message" => Some(Self::GoToSummary),
            "toggle-stashed-changes" => Some(Self::ToggleStashedChanges),
            "toggle-changes-filter" => Some(Self::ToggleChangesFilter),
            "toggle-diff-mode" => Some(Self::ToggleDiffMode),
            "increase-sidebar-width" => Some(Self::IncreaseSidebarWidth),
            "decrease-sidebar-width" => Some(Self::DecreaseSidebarWidth),
            "reset-zoom" => Some(Self::ResetZoom),
            "zoom-in" => Some(Self::ZoomIn),
            "zoom-out" => Some(Self::ZoomOut),
            "refresh-repo" => Some(Self::RefreshRepo),
            "push" => Some(Self::Push),
            "pull" => Some(Self::Pull),
            "fetch" => Some(Self::Fetch),
            "publish-repository" => Some(Self::PublishRepository),
            "remove-repository" => Some(Self::RemoveRepository),
            "view-repository-on-github" => Some(Self::ViewOnGitHub),
            "open-in-shell" => Some(Self::OpenInTerminal),
            "open-working-directory" => Some(Self::ShowInFinder),
            "open-external-editor" => Some(Self::OpenInEditor),
            "create-issue-on-github" => Some(Self::CreateIssueOnGitHub),
            "create-worktree" => Some(Self::NewWorktree),
            "show-repository-settings" => Some(Self::RepositorySettings),
            "create-branch" => Some(Self::NewBranch),
            "rename-branch" => Some(Self::RenameBranch),
            "delete-branch" => Some(Self::DeleteCurrentBranch),
            "discard-all-changes" => Some(Self::DiscardAllChanges),
            "stash-all-changes" => Some(Self::StashAllChanges),
            "merge-branch" => Some(Self::MergeIntoCurrentBranch),
            "rebase-branch" => Some(Self::RebaseCurrentBranch),
            "compare-on-github" => Some(Self::CompareOnGitHub),
            "branch-on-github" => Some(Self::ViewBranchOnGitHub),
            "create-pull-request" => Some(Self::CreatePullRequest),
            "show-keyboard-shortcuts" => Some(Self::ShowKeyboardShortcuts),
            "show-docs" => Some(Self::ShowDocs),
            _ => None,
        }
    }
}

pub struct NativeMenuBar {
    _menu: Menu,
    rx: Receiver<MenuCommand>,
}

impl NativeMenuBar {
    pub fn install(repaint_ctx: egui::Context) -> Self {
        let menu = build_github_desktop_menu();

        #[cfg(target_os = "macos")]
        {
            menu.init_for_nsapp();
        }

        let (tx, rx) = mpsc::channel();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if let Some(cmd) = MenuCommand::from_id(event.id()) {
                let _ = tx.send(cmd);
                repaint_ctx.request_repaint();
            }
        }));

        Self { _menu: menu, rx }
    }

    pub fn poll_commands(&self) -> Vec<MenuCommand> {
        let mut out = Vec::new();
        while let Ok(cmd) = self.rx.try_recv() {
            out.push(cmd);
        }
        out
    }
}

fn item(cmd: MenuCommand, label: &str, accel: Option<Accelerator>) -> MenuItem {
    MenuItem::with_id(cmd.id(), label, true, accel)
}

fn cmd_key(code: Code) -> Option<Accelerator> {
    Some(Accelerator::new(Some(Modifiers::SUPER), code))
}

fn cmd_shift(code: Code) -> Option<Accelerator> {
    Some(Accelerator::new(
        Some(Modifiers::SUPER | Modifiers::SHIFT),
        code,
    ))
}

fn cmd_alt(code: Code) -> Option<Accelerator> {
    Some(Accelerator::new(
        Some(Modifiers::SUPER | Modifiers::ALT),
        code,
    ))
}

fn ctrl_key(code: Code) -> Option<Accelerator> {
    Some(Accelerator::new(Some(Modifiers::CONTROL), code))
}

fn build_github_desktop_menu() -> Menu {
    let menu = Menu::new();

    let app_menu = Submenu::new("GitHub Desktop", true);
    let _ = app_menu.append_items(&[
        &PredefinedMenuItem::about(Some("About GitHub Desktop"), None),
        &PredefinedMenuItem::separator(),
        &item(
            MenuCommand::OpenPreferences,
            "Settings...",
            cmd_key(Code::Comma),
        ),
        &item(
            MenuCommand::InstallCliTool,
            "Install Command Line Tool...",
            None,
        ),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::hide(Some("Hide GitHub Desktop")),
        &PredefinedMenuItem::hide_others(Some("Hide Others")),
        &PredefinedMenuItem::show_all(Some("Show All")),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::quit(Some("Quit GitHub Desktop")),
    ]);

    let file_menu = Submenu::new("File", true);
    let _ = file_menu.append_items(&[
        &item(
            MenuCommand::NewRepository,
            "New Repository...",
            cmd_key(Code::KeyN),
        ),
        &PredefinedMenuItem::separator(),
        &item(
            MenuCommand::AddLocalRepository,
            "Add Local Repository...",
            cmd_key(Code::KeyO),
        ),
        &item(
            MenuCommand::CloneRepository,
            "Clone Repository...",
            cmd_shift(Code::KeyO),
        ),
        &PredefinedMenuItem::separator(),
        &item(
            MenuCommand::ScanGitHubDir,
            "Scan ~/Documents/GitHub",
            None,
        ),
    ]);

    let edit_menu = Submenu::new("Edit", true);
    let _ = edit_menu.append_items(&[
        &PredefinedMenuItem::undo(None),
        &PredefinedMenuItem::redo(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::cut(None),
        &PredefinedMenuItem::copy(None),
        &PredefinedMenuItem::paste(None),
        &PredefinedMenuItem::select_all(None),
        &PredefinedMenuItem::separator(),
        &item(MenuCommand::FocusFilter, "Find", cmd_key(Code::KeyF)),
    ]);

    let view_menu = Submenu::new("View", true);
    let _ = view_menu.append_items(&[
        &item(
            MenuCommand::ShowChanges,
            "Show Changes",
            cmd_key(Code::Digit1),
        ),
        &item(
            MenuCommand::ShowHistory,
            "Show History",
            cmd_key(Code::Digit2),
        ),
        &item(
            MenuCommand::ShowRepoList,
            "Show Repository List",
            cmd_key(Code::KeyT),
        ),
        &item(
            MenuCommand::ShowBranchList,
            "Show Branches List",
            cmd_key(Code::KeyB),
        ),
        &item(
            MenuCommand::ShowWorktreesList,
            "Show Worktrees List",
            cmd_alt(Code::KeyW),
        ),
        &PredefinedMenuItem::separator(),
        &item(
            MenuCommand::GoToSummary,
            "Go to Summary",
            cmd_key(Code::KeyG),
        ),
        &item(
            MenuCommand::ToggleStashedChanges,
            "Toggle Stashed Changes",
            ctrl_key(Code::KeyH),
        ),
        &item(
            MenuCommand::ToggleChangesFilter,
            "Toggle Changes Filter",
            cmd_key(Code::KeyL),
        ),
        &item(
            MenuCommand::ToggleDiffMode,
            "Toggle Unified / Split Diff",
            cmd_alt(Code::KeyD),
        ),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::fullscreen(Some("Toggle Full Screen")),
        &PredefinedMenuItem::separator(),
        &item(MenuCommand::ResetZoom, "Reset Zoom", cmd_key(Code::Digit0)),
        &item(MenuCommand::ZoomIn, "Zoom In", cmd_key(Code::Equal)),
        &item(MenuCommand::ZoomOut, "Zoom Out", cmd_key(Code::Minus)),
        &item(
            MenuCommand::IncreaseSidebarWidth,
            "Expand Active Sidebar",
            cmd_key(Code::Digit9),
        ),
        &item(
            MenuCommand::DecreaseSidebarWidth,
            "Contract Active Sidebar",
            cmd_key(Code::Digit8),
        ),
        &PredefinedMenuItem::separator(),
        &item(
            MenuCommand::RefreshRepo,
            "Reload Repository",
            cmd_alt(Code::KeyR),
        ),
    ]);

    let repo_menu = Submenu::new("Repository", true);
    let _ = repo_menu.append_items(&[
        &item(MenuCommand::Push, "Push", cmd_key(Code::KeyP)),
        &item(MenuCommand::Pull, "Pull", cmd_shift(Code::KeyP)),
        &item(MenuCommand::Fetch, "Fetch", cmd_shift(Code::KeyT)),
        &item(
            MenuCommand::PublishRepository,
            "Publish to GitHub...",
            None,
        ),
        &item(
            MenuCommand::RemoveRepository,
            "Remove...",
            cmd_key(Code::Backspace),
        ),
        &PredefinedMenuItem::separator(),
        &item(
            MenuCommand::ViewOnGitHub,
            "View on GitHub",
            cmd_shift(Code::KeyG),
        ),
        &item(
            MenuCommand::OpenInTerminal,
            "Open in Terminal",
            ctrl_key(Code::Backquote),
        ),
        &item(
            MenuCommand::ShowInFinder,
            "Show in Finder",
            cmd_shift(Code::KeyF),
        ),
        &item(
            MenuCommand::OpenInEditor,
            "Open in External Editor",
            cmd_shift(Code::KeyA),
        ),
        &PredefinedMenuItem::separator(),
        &item(
            MenuCommand::CreateIssueOnGitHub,
            "Create Issue on GitHub",
            cmd_key(Code::KeyI),
        ),
        &item(
            MenuCommand::NewWorktree,
            "New Worktree...",
            cmd_shift(Code::KeyW),
        ),
        &PredefinedMenuItem::separator(),
        &item(
            MenuCommand::RepositorySettings,
            "Repository Settings...",
            None,
        ),
    ]);

    let branch_menu = Submenu::new("Branch", true);
    let _ = branch_menu.append_items(&[
        &item(
            MenuCommand::NewBranch,
            "New Branch...",
            cmd_shift(Code::KeyN),
        ),
        &item(
            MenuCommand::RenameBranch,
            "Rename...",
            cmd_shift(Code::KeyR),
        ),
        &item(
            MenuCommand::DeleteCurrentBranch,
            "Delete...",
            cmd_shift(Code::KeyD),
        ),
        &PredefinedMenuItem::separator(),
        &item(
            MenuCommand::DiscardAllChanges,
            "Discard All Changes...",
            cmd_shift(Code::Backspace),
        ),
        &item(
            MenuCommand::StashAllChanges,
            "Stash All Changes",
            cmd_shift(Code::KeyS),
        ),
        &PredefinedMenuItem::separator(),
        &item(
            MenuCommand::MergeIntoCurrentBranch,
            "Merge into Current Branch...",
            cmd_shift(Code::KeyM),
        ),
        &item(
            MenuCommand::RebaseCurrentBranch,
            "Rebase Current Branch...",
            cmd_shift(Code::KeyE),
        ),
        &PredefinedMenuItem::separator(),
        &item(
            MenuCommand::CompareOnGitHub,
            "Compare on GitHub",
            cmd_shift(Code::KeyC),
        ),
        &item(
            MenuCommand::ViewBranchOnGitHub,
            "View Branch on GitHub",
            cmd_alt(Code::KeyB),
        ),
        &item(
            MenuCommand::CreatePullRequest,
            "Create Pull Request",
            cmd_key(Code::KeyR),
        ),
    ]);

    let help_menu = Submenu::new("Help", true);
    let _ = help_menu.append_items(&[
        &item(
            MenuCommand::ShowKeyboardShortcuts,
            "Show Keyboard Shortcuts",
            cmd_key(Code::Slash),
        ),
        &item(MenuCommand::ShowDocs, "Show User Guides", None),
    ]);

    let _ = menu.append_items(&[
        &app_menu,
        &file_menu,
        &edit_menu,
        &view_menu,
        &repo_menu,
        &branch_menu,
        &help_menu,
    ]);

    menu
}

pub const SHORTCUT_GROUPS: &[(&str, &[(&str, &str)])] = &[
    (
        "File",
        &[
            ("New Repository", "Cmd+N"),
            ("Add Local Repository", "Cmd+O"),
            ("Clone Repository", "Cmd+Shift+O"),
            ("Settings / Preferences", "Cmd+,"),
        ],
    ),
    (
        "View",
        &[
            ("Show Changes", "Cmd+1"),
            ("Show History", "Cmd+2"),
            ("Show Repository List", "Cmd+T"),
            ("Show Branches List", "Cmd+B"),
            ("Show Worktrees List", "Cmd+Opt+W"),
            ("Go to Commit Summary", "Cmd+G"),
            ("Commit Changes", "Cmd+Enter"),
            ("Toggle Changes Filter", "Cmd+L"),
            ("Toggle Stashed Changes", "Ctrl+H"),
            ("Toggle Unified / Split Diff", "Cmd+Opt+D"),
            ("Expand / Contract Sidebar", "Cmd+9 / Cmd+8"),
            ("Zoom In / Out / Reset", "Cmd+= / Cmd+- / Cmd+0"),
            ("Reload Repository", "Cmd+Opt+R"),
        ],
    ),
    (
        "Repository",
        &[
            ("Push", "Cmd+P"),
            ("Pull", "Cmd+Shift+P"),
            ("Fetch", "Cmd+Shift+T"),
            ("Remove Repository", "Cmd+Backspace"),
            ("View on GitHub", "Cmd+Shift+G"),
            ("Open in Terminal", "Ctrl+`"),
            ("Show in Finder", "Cmd+Shift+F"),
            ("Open in External Editor", "Cmd+Shift+A"),
            ("Create Issue on GitHub", "Cmd+I"),
            ("New Worktree", "Cmd+Shift+W"),
        ],
    ),
    (
        "Branch",
        &[
            ("New Branch", "Cmd+Shift+N"),
            ("Rename Branch", "Cmd+Shift+R"),
            ("Delete Branch", "Cmd+Shift+D"),
            ("Discard All Changes", "Cmd+Shift+Backspace"),
            ("Stash All Changes", "Cmd+Shift+S"),
            ("Merge into Current Branch", "Cmd+Shift+M"),
            ("Rebase Current Branch", "Cmd+Shift+E"),
            ("Compare on GitHub", "Cmd+Shift+C"),
            ("View Branch on GitHub", "Cmd+Opt+B"),
            ("Create Pull Request", "Cmd+R"),
            ("Show Keyboard Shortcuts", "Cmd+/"),
        ],
    ),
];
