use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    Untracked,
    Conflicted,
}

impl FileStatus {
    pub fn short_badge(self) -> &'static str {
        match self {
            Self::Added | Self::Untracked => "+",
            Self::Modified => "M",
            Self::Deleted => "-",
            Self::Renamed => "R",
            Self::Copied => "C",
            Self::Conflicted => "!",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Added => "Added",
            Self::Modified => "Modified",
            Self::Deleted => "Deleted",
            Self::Renamed => "Renamed",
            Self::Copied => "Copied",
            Self::Untracked => "New",
            Self::Conflicted => "Conflicted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeState {
    None,
    Merging,
    Rebasing,
    CherryPicking,
}

impl MergeState {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Merging => "Merge in progress",
            Self::Rebasing => "Rebase in progress",
            Self::CherryPicking => "Cherry-pick in progress",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictStrategy {
    Ours,
    Theirs,
    MarkResolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetMode {
    Soft,
    Mixed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub staged: bool,
    pub unstaged: bool,
}

impl FileChange {
    pub fn file_name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn parent_dir(&self) -> Option<&str> {
        self.path.rsplit_once('/').map(|(dir, _)| dir)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchInfo {
    pub name: String,
    pub is_current: bool,
    pub is_remote: bool,
    pub upstream: Option<String>,
    pub last_commit_relative: String,
    pub last_commit_subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitInfo {
    pub sha: String,
    pub short_sha: String,
    pub summary: String,
    pub body: String,
    pub author_name: String,
    pub author_email: String,
    pub relative_date: String,
    pub iso_date: String,
    pub is_unpushed: bool,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitFileChange {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub additions: Option<usize>,
    pub deletions: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitDetail {
    pub commit: CommitInfo,
    pub files: Vec<CommitFileChange>,
    pub total_additions: usize,
    pub total_deletions: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashEntry {
    pub index: usize,
    pub message: String,
    pub relative_date: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoCommitInfo {
    pub sha: String,
    pub summary: String,
    pub body: String,
    pub can_undo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeInfo {
    pub path: PathBuf,
    pub branch: String,
    pub head_short: String,
    pub is_main: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorInfo {
    pub name: String,
    pub email: String,
}

impl AuthorInfo {
    pub fn co_author_trailer(&self) -> String {
        format!("Co-authored-by: {} <{}>", self.name, self.email)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepoGitConfig {
    pub origin_url: String,
    pub upstream_url: String,
    pub user_name: String,
    pub user_email: String,
    pub gitignore: String,
}

#[derive(Debug, Clone)]
pub struct ImageFrame {
    pub width: usize,
    pub height: usize,
    pub bytes: usize,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ImageDiffData {
    pub old_image: Option<ImageFrame>,
    pub new_image: Option<ImageFrame>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretHit {
    pub path: String,
    pub kind: String,
    pub preview: String,
}

#[derive(Debug, Clone)]
pub struct RepoSnapshot {
    pub repo_path: PathBuf,
    pub branch: String,
    pub detached_head: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub remote_url: Option<String>,
    pub github_slug: Option<(String, String)>,
    pub merge_state: MergeState,
    pub conflict_counts: HashMap<String, usize>,
    pub changes: Vec<FileChange>,
    pub branches: Vec<BranchInfo>,
    pub commits: Vec<CommitInfo>,
    pub stashes: Vec<StashEntry>,
    pub worktrees: Vec<WorktreeInfo>,
    pub authors: Vec<AuthorInfo>,
    pub lfs_patterns: Vec<String>,
    pub lfs_installed: bool,
    pub repo_config: RepoGitConfig,
    pub last_commit: Option<UndoCommitInfo>,
    pub refreshed_at: SystemTime,
}

impl RepoSnapshot {
    pub fn github_web_url(&self) -> Option<String> {
        let raw = self.remote_url.as_deref()?.trim();
        let cleaned = raw.strip_suffix(".git").unwrap_or(raw);
        if let Some(rest) = cleaned.strip_prefix("git@github.com:") {
            return Some(format!("https://github.com/{rest}"));
        }
        if let Some(rest) = cleaned.strip_prefix("ssh://git@github.com/") {
            return Some(format!("https://github.com/{rest}"));
        }
        if cleaned.starts_with("https://") || cleaned.starts_with("http://") {
            return Some(cleaned.to_string());
        }
        None
    }

    pub fn conflicted_files(&self) -> Vec<&FileChange> {
        self.changes
            .iter()
            .filter(|c| c.status == FileStatus::Conflicted)
            .collect()
    }
}
