pub mod diff;
pub mod highlight;
pub mod models;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::SystemTime;

use crate::github::{
    self, GitHubAccount, GitHubRepoMeta, RemoteRepo, parse_github_slug, resolve_active_token,
};
use diff::{ParsedDiff, is_image_path, scan_text_for_secrets};
use models::{
    AuthorInfo, BranchInfo, CommitDetail, CommitFileChange, CommitInfo, ConflictStrategy,
    FileChange, FileStatus, ImageDiffData, ImageFrame, MergeState, RepoGitConfig, RepoSnapshot,
    ResetMode, SecretHit, StashEntry, UndoCommitInfo, WorktreeInfo,
};

#[derive(Debug)]
pub enum GitCommand {
    RefreshRepo {
        repo: PathBuf,
    },
    LoadWorkingDiff {
        repo: PathBuf,
        change: FileChange,
        force_full: bool,
        hide_whitespace: bool,
        context_lines: u32,
    },
    LoadCommitDetail {
        repo: PathBuf,
        commit: CommitInfo,
    },
    LoadCommitFileDiff {
        repo: PathBuf,
        sha: String,
        path: String,
        force_full: bool,
        hide_whitespace: bool,
        context_lines: u32,
    },
    Commit {
        repo: PathBuf,
        selected_paths: Vec<String>,
        all_paths: Vec<String>,
        partial_patches: HashMap<String, String>,
        summary: String,
        description: String,
        amend: bool,
        co_authors: Vec<String>,
        bypass_secret_scan: bool,
    },
    UndoLastCommit {
        repo: PathBuf,
        summary: String,
        body: String,
    },
    DiscardFiles {
        repo: PathBuf,
        files: Vec<FileChange>,
    },
    StashAll {
        repo: PathBuf,
        message: Option<String>,
    },
    PopStash {
        repo: PathBuf,
        index: usize,
    },
    DropStash {
        repo: PathBuf,
        index: usize,
    },
    CheckoutBranch {
        repo: PathBuf,
        branch: String,
        is_remote: bool,
        stash_first: bool,
    },
    CheckoutPullRequest {
        repo: PathBuf,
        number: u64,
        head_ref: String,
    },
    CreateBranch {
        repo: PathBuf,
        name: String,
        start_point: Option<String>,
    },
    DeleteBranch {
        repo: PathBuf,
        name: String,
        force: bool,
    },
    RenameBranch {
        repo: PathBuf,
        old_name: String,
        new_name: String,
    },
    MergeBranch {
        repo: PathBuf,
        source_branch: String,
    },
    RebaseBranch {
        repo: PathBuf,
        onto_branch: String,
    },
    RevertCommit {
        repo: PathBuf,
        sha: String,
    },
    CherryPickCommit {
        repo: PathBuf,
        sha: String,
    },
    CreateTag {
        repo: PathBuf,
        name: String,
        sha: String,
    },
    DeleteTag {
        repo: PathBuf,
        name: String,
    },
    ResetToCommit {
        repo: PathBuf,
        sha: String,
        mode: ResetMode,
    },
    SquashWithParent {
        repo: PathBuf,
        summary: String,
    },
    ResolveConflict {
        repo: PathBuf,
        path: String,
        strategy: ConflictStrategy,
    },
    ContinueMergeOrRebase {
        repo: PathBuf,
        state: MergeState,
    },
    AbortMergeOrRebase {
        repo: PathBuf,
        state: MergeState,
    },
    CreateWorktree {
        repo: PathBuf,
        path: PathBuf,
        branch: String,
        create_new_branch: bool,
    },
    RemoveWorktree {
        repo: PathBuf,
        worktree_path: PathBuf,
    },
    SaveRepoSettings {
        repo: PathBuf,
        settings: RepoGitConfig,
    },
    TrackLfsPattern {
        repo: PathBuf,
        pattern: String,
    },
    Fetch {
        repo: PathBuf,
    },
    Pull {
        repo: PathBuf,
    },
    Push {
        repo: PathBuf,
        set_upstream: bool,
        branch: String,
        force_with_lease: bool,
    },
    CloneRepo {
        url: String,
        destination: PathBuf,
    },
    InitRepo {
        path: PathBuf,
        initial_branch: String,
        create_readme: bool,
    },
    GitHubSignIn {
        api_base: String,
        token: String,
    },
    GitHubSignInFromGhCli {
        api_base: String,
    },
    GitHubSignOut,
    GitHubLoadUserRepos {
        api_base: String,
    },
    GitHubLoadRepoMeta {
        api_base: String,
        repo: PathBuf,
        owner: String,
        repo_name: String,
        branch: String,
    },
    GitHubPublishRepo {
        api_base: String,
        repo: PathBuf,
        name: String,
        description: String,
        private: bool,
        branch: String,
    },
}

#[derive(Debug)]
pub enum GitEvent {
    Snapshot {
        repo: PathBuf,
        result: Result<RepoSnapshot, String>,
    },
    WorkingDiff {
        repo: PathBuf,
        path: String,
        result: Result<ParsedDiff, String>,
    },
    CommitDetail {
        repo: PathBuf,
        sha: String,
        result: Result<CommitDetail, String>,
    },
    CommitFileDiff {
        repo: PathBuf,
        sha: String,
        path: String,
        result: Result<ParsedDiff, String>,
    },
    SecretScanBlocked {
        repo: PathBuf,
        hits: Vec<SecretHit>,
    },
    PushRejectedNonFastForward {
        repo: PathBuf,
        branch: String,
        raw_error: String,
    },
    OperationFinished {
        action: String,
        repo: PathBuf,
        result: Result<String, String>,
        restored_commit: Option<(String, String)>,
        needs_refresh: bool,
        notify_user: bool,
    },
    RepoCreatedOrCloned {
        action: String,
        result: Result<PathBuf, String>,
    },
    GitHubSignedIn {
        result: Result<GitHubAccount, String>,
    },
    GitHubSignedOut,
    GitHubUserRepos {
        result: Result<Vec<RemoteRepo>, String>,
    },
    GitHubRepoMetaLoaded {
        repo: PathBuf,
        result: Result<GitHubRepoMeta, String>,
    },
}

pub struct GitWorker {
    tx: Sender<GitCommand>,
    rx: Receiver<GitEvent>,
}

impl GitWorker {
    pub fn spawn(repaint_ctx: egui::Context) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<GitCommand>();
        let (evt_tx, evt_rx) = mpsc::channel::<GitEvent>();

        thread::Builder::new()
            .name("git-worker".into())
            .spawn(move || {
                while let Ok(cmd) = cmd_rx.recv() {
                    let evt = execute_command(cmd);
                    if evt_tx.send(evt).is_err() {
                        break;
                    }
                    repaint_ctx.request_repaint();
                }
            })
            .expect("failed to spawn git-worker thread");

        Self {
            tx: cmd_tx,
            rx: evt_rx,
        }
    }

    pub fn send(&self, cmd: GitCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn poll_events(&self) -> Vec<GitEvent> {
        let mut out = Vec::new();
        while let Ok(evt) = self.rx.try_recv() {
            out.push(evt);
        }
        out
    }
}

fn execute_command(cmd: GitCommand) -> GitEvent {
    match cmd {
        GitCommand::RefreshRepo { repo } => {
            let result = load_repo_snapshot(&repo);
            GitEvent::Snapshot { repo, result }
        }
        GitCommand::LoadWorkingDiff {
            repo,
            change,
            force_full,
            hide_whitespace,
            context_lines,
        } => {
            let path = change.path.clone();
            let result =
                load_working_diff(&repo, &change, force_full, hide_whitespace, context_lines);
            GitEvent::WorkingDiff { repo, path, result }
        }
        GitCommand::LoadCommitDetail { repo, commit } => {
            let sha = commit.sha.clone();
            let result = load_commit_detail(&repo, commit);
            GitEvent::CommitDetail { repo, sha, result }
        }
        GitCommand::LoadCommitFileDiff {
            repo,
            sha,
            path,
            force_full,
            hide_whitespace,
            context_lines,
        } => {
            let result = load_commit_file_diff(
                &repo,
                &sha,
                &path,
                force_full,
                hide_whitespace,
                context_lines,
            );
            GitEvent::CommitFileDiff {
                repo,
                sha,
                path,
                result,
            }
        }
        GitCommand::Commit {
            repo,
            selected_paths,
            all_paths,
            partial_patches,
            summary,
            description,
            amend,
            co_authors,
            bypass_secret_scan,
        } => {
            match perform_commit(
                &repo,
                &selected_paths,
                &all_paths,
                &partial_patches,
                &summary,
                &description,
                amend,
                &co_authors,
                bypass_secret_scan,
            ) {
                Ok(CommitOutcome::Done(msg)) => GitEvent::OperationFinished {
                    action: "Commit".into(),
                    repo,
                    result: Ok(msg),
                    restored_commit: None,
                    needs_refresh: true,
                    notify_user: false,
                },
                Ok(CommitOutcome::SecretsFound(hits)) => GitEvent::SecretScanBlocked { repo, hits },
                Err(err) => GitEvent::OperationFinished {
                    action: "Commit".into(),
                    repo,
                    result: Err(err),
                    restored_commit: None,
                    needs_refresh: true,
                    notify_user: false,
                },
            }
        }
        GitCommand::UndoLastCommit {
            repo,
            summary,
            body,
        } => {
            let res = run_git(&repo, &["reset", "--soft", "HEAD~1"])
                .map(|_| "Undid last commit. Changes restored to working tree.".to_string());
            let restored = if res.is_ok() {
                Some((summary, body))
            } else {
                None
            };
            GitEvent::OperationFinished {
                action: "Undo commit".into(),
                repo,
                result: res,
                restored_commit: restored,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::DiscardFiles { repo, files } => {
            let res = discard_files(&repo, &files);
            GitEvent::OperationFinished {
                action: "Discard changes".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::StashAll { repo, message } => {
            let mut args = vec!["stash", "push", "--include-untracked"];
            let msg_owned;
            if let Some(m) = message.filter(|s| !s.trim().is_empty()) {
                msg_owned = m;
                args.push("-m");
                args.push(&msg_owned);
            }
            let res = run_git(&repo, &args).map(|_| "Stashed local changes.".to_string());
            GitEvent::OperationFinished {
                action: "Stash".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::PopStash { repo, index } => {
            let stash_ref = format!("stash@{{{index}}}");
            let res = run_git(&repo, &["stash", "pop", &stash_ref])
                .map(|_| format!("Restored {stash_ref}."));
            GitEvent::OperationFinished {
                action: "Restore stash".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::DropStash { repo, index } => {
            let stash_ref = format!("stash@{{{index}}}");
            let res = run_git(&repo, &["stash", "drop", &stash_ref])
                .map(|_| format!("Dropped {stash_ref}."));
            GitEvent::OperationFinished {
                action: "Drop stash".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::CheckoutBranch {
            repo,
            branch,
            is_remote,
            stash_first,
        } => {
            let res = (|| -> Result<String, String> {
                if stash_first {
                    run_git(
                        &repo,
                        &[
                            "stash",
                            "push",
                            "--include-untracked",
                            "-m",
                            &format!("Stashed before switching to {branch}"),
                        ],
                    )?;
                }
                if is_remote {
                    let local_name = branch
                        .split_once('/')
                        .map(|(_, rest)| rest)
                        .unwrap_or(&branch);
                    run_git(&repo, &["checkout", "--track", &branch])
                        .or_else(|_| run_git(&repo, &["checkout", local_name]))
                        .map(|_| format!("Switched to branch {local_name}."))
                } else {
                    run_git(&repo, &["checkout", &branch])
                        .map(|_| format!("Switched to branch {branch}."))
                }
            })();
            GitEvent::OperationFinished {
                action: "Switch branch".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::CheckoutPullRequest {
            repo,
            number,
            head_ref,
        } => {
            let local_branch = format!("pr-{number}-{head_ref}");
            let fetch_spec = format!("pull/{number}/head:{local_branch}");
            let res = run_git(&repo, &["fetch", "origin", &fetch_spec])
                .and_then(|_| run_git(&repo, &["checkout", &local_branch]))
                .or_else(|_| run_git(&repo, &["checkout", &head_ref]))
                .map(|_| format!("Checked out PR #{number} ({head_ref})."));
            GitEvent::OperationFinished {
                action: "Checkout PR".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::CreateBranch {
            repo,
            name,
            start_point,
        } => {
            let mut args = vec!["checkout", "-b", &name];
            if let Some(ref sp) = start_point {
                args.push(sp);
            }
            let res =
                run_git(&repo, &args).map(|_| format!("Created and switched to branch {name}."));
            GitEvent::OperationFinished {
                action: "Create branch".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::DeleteBranch { repo, name, force } => {
            let flag = if force { "-D" } else { "-d" };
            let res =
                run_git(&repo, &["branch", flag, &name]).map(|_| format!("Deleted branch {name}."));
            GitEvent::OperationFinished {
                action: "Delete branch".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::RenameBranch {
            repo,
            old_name,
            new_name,
        } => {
            let res = run_git(&repo, &["branch", "-m", &old_name, &new_name])
                .map(|_| format!("Renamed branch {old_name} to {new_name}."));
            GitEvent::OperationFinished {
                action: "Rename branch".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::MergeBranch {
            repo,
            source_branch,
        } => {
            let res = run_git(&repo, &["merge", &source_branch])
                .map(|_| format!("Merged {source_branch} into current branch."));
            GitEvent::OperationFinished {
                action: "Merge branch".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::RebaseBranch { repo, onto_branch } => {
            let res = run_git(&repo, &["rebase", &onto_branch])
                .map(|_| format!("Rebased current branch onto {onto_branch}."));
            GitEvent::OperationFinished {
                action: "Rebase branch".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::RevertCommit { repo, sha } => {
            let res = run_git(&repo, &["revert", "--no-edit", &sha])
                .map(|_| format!("Reverted commit {}.", &sha[..sha.len().min(7)]));
            GitEvent::OperationFinished {
                action: "Revert commit".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::CherryPickCommit { repo, sha } => {
            let res = run_git(&repo, &["cherry-pick", &sha])
                .map(|_| format!("Cherry-picked commit {}.", &sha[..sha.len().min(7)]));
            GitEvent::OperationFinished {
                action: "Cherry-pick".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::CreateTag { repo, name, sha } => {
            let res = run_git(&repo, &["tag", &name, &sha])
                .map(|_| format!("Created tag {name} at {}.", &sha[..sha.len().min(7)]));
            GitEvent::OperationFinished {
                action: "Create tag".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::DeleteTag { repo, name } => {
            let res =
                run_git(&repo, &["tag", "-d", &name]).map(|_| format!("Deleted tag {name}."));
            GitEvent::OperationFinished {
                action: "Delete tag".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::ResetToCommit { repo, sha, mode } => {
            let flag = match mode {
                ResetMode::Soft => "--soft",
                ResetMode::Mixed => "--mixed",
            };
            let res = run_git(&repo, &["reset", flag, &sha])
                .map(|_| format!("Reset ({flag}) to {}.", &sha[..sha.len().min(7)]));
            GitEvent::OperationFinished {
                action: "Reset commit".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::SquashWithParent { repo, summary } => {
            let res = run_git(&repo, &["reset", "--soft", "HEAD~2"])
                .and_then(|_| run_git(&repo, &["commit", "-m", summary.trim()]))
                .map(|_| format!("Squashed last two commits into \"{}\".", summary.trim()));
            GitEvent::OperationFinished {
                action: "Squash commits".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::ResolveConflict {
            repo,
            path,
            strategy,
        } => {
            let res = match strategy {
                ConflictStrategy::Ours => run_git(&repo, &["checkout", "--ours", "--", &path])
                    .and_then(|_| run_git(&repo, &["add", "--", &path]))
                    .map(|_| format!("Resolved {path} using current branch (ours).")),
                ConflictStrategy::Theirs => run_git(&repo, &["checkout", "--theirs", "--", &path])
                    .and_then(|_| run_git(&repo, &["add", "--", &path]))
                    .map(|_| format!("Resolved {path} using incoming changes (theirs).")),
                ConflictStrategy::MarkResolved => run_git(&repo, &["add", "--", &path])
                    .map(|_| format!("Marked {path} as resolved.")),
            };
            GitEvent::OperationFinished {
                action: "Resolve conflict".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::ContinueMergeOrRebase { repo, state } => {
            let res = match state {
                MergeState::Merging => run_git(&repo, &["commit", "--no-edit"])
                    .map(|_| "Completed merge commit.".into()),
                MergeState::Rebasing => run_git_env(
                    &repo,
                    &["rebase", "--continue"],
                    &[("GIT_EDITOR", "true")],
                )
                .map(|_| "Continued rebase.".into()),
                MergeState::CherryPicking => run_git_env(
                    &repo,
                    &["cherry-pick", "--continue"],
                    &[("GIT_EDITOR", "true")],
                )
                .map(|_| "Completed cherry-pick.".into()),
                MergeState::None => Err("No merge or rebase in progress.".into()),
            };
            GitEvent::OperationFinished {
                action: "Continue operation".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::AbortMergeOrRebase { repo, state } => {
            let res = match state {
                MergeState::Merging => {
                    run_git(&repo, &["merge", "--abort"]).map(|_| "Aborted merge.".into())
                }
                MergeState::Rebasing => {
                    run_git(&repo, &["rebase", "--abort"]).map(|_| "Aborted rebase.".into())
                }
                MergeState::CherryPicking => run_git(&repo, &["cherry-pick", "--abort"])
                    .map(|_| "Aborted cherry-pick.".into()),
                MergeState::None => Err("No merge or rebase in progress.".into()),
            };
            GitEvent::OperationFinished {
                action: "Abort operation".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::CreateWorktree {
            repo,
            path,
            branch,
            create_new_branch,
        } => {
            let path_str = path.to_string_lossy().to_string();
            let res = if create_new_branch {
                run_git(&repo, &["worktree", "add", "-b", &branch, &path_str])
            } else {
                run_git(&repo, &["worktree", "add", &path_str, &branch])
            }
            .map(|_| format!("Created worktree at {} ({branch}).", path.display()));
            GitEvent::OperationFinished {
                action: "Create worktree".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::RemoveWorktree {
            repo,
            worktree_path,
        } => {
            let path_str = worktree_path.to_string_lossy().to_string();
            let res = run_git(&repo, &["worktree", "remove", &path_str])
                .map(|_| format!("Removed worktree {}.", worktree_path.display()));
            GitEvent::OperationFinished {
                action: "Remove worktree".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::SaveRepoSettings { repo, settings } => {
            let res = save_repo_settings(&repo, &settings);
            GitEvent::OperationFinished {
                action: "Repository settings".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::TrackLfsPattern { repo, pattern } => {
            let res = run_git(&repo, &["lfs", "track", pattern.trim()])
                .map(|_| format!("Tracking \"{}\" with Git LFS.", pattern.trim()));
            GitEvent::OperationFinished {
                action: "Git LFS track".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::Fetch { repo } => {
            let res = run_git(&repo, &["fetch", "--prune"]).map(|_| "Fetched origin.".to_string());
            GitEvent::OperationFinished {
                action: "Fetch origin".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: false,
            }
        }
        GitCommand::Pull { repo } => {
            let res = run_git(&repo, &["pull"]).map(|_| "Pulled latest changes.".to_string());
            GitEvent::OperationFinished {
                action: "Pull origin".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: true,
            }
        }
        GitCommand::Push {
            repo,
            set_upstream,
            branch,
            force_with_lease,
        } => {
            let res = if force_with_lease {
                run_git(&repo, &["push", "--force-with-lease", "origin", &branch])
            } else if set_upstream {
                run_git(&repo, &["push", "-u", "origin", &branch])
            } else {
                run_git(&repo, &["push"])
            };
            match res {
                Ok(_) => GitEvent::OperationFinished {
                    action: "Push origin".into(),
                    repo,
                    result: Ok(format!("Pushed {branch} to origin.")),
                    restored_commit: None,
                    needs_refresh: true,
                    notify_user: true,
                },
                Err(err)
                    if !force_with_lease
                        && (err.contains("non-fast-forward")
                            || err.contains("fetch first")
                            || err.contains("[rejected]")) =>
                {
                    GitEvent::PushRejectedNonFastForward {
                        repo,
                        branch,
                        raw_error: err,
                    }
                }
                Err(err) => GitEvent::OperationFinished {
                    action: "Push origin".into(),
                    repo,
                    result: Err(err),
                    restored_commit: None,
                    needs_refresh: true,
                    notify_user: true,
                },
            }
        }
        GitCommand::CloneRepo { url, destination } => {
            let res = clone_repo(&url, &destination);
            GitEvent::RepoCreatedOrCloned {
                action: "Clone repository".into(),
                result: res,
            }
        }
        GitCommand::InitRepo {
            path,
            initial_branch,
            create_readme,
        } => {
            let res = init_repo(&path, &initial_branch, create_readme);
            GitEvent::RepoCreatedOrCloned {
                action: "Create repository".into(),
                result: res,
            }
        }
        GitCommand::GitHubSignIn { api_base, token } => {
            let res = github::fetch_user(&api_base, &token).and_then(|acc| {
                github::store_token_keychain(&token)?;
                Ok(acc)
            });
            GitEvent::GitHubSignedIn { result: res }
        }
        GitCommand::GitHubSignInFromGhCli { api_base } => {
            let res = github::read_gh_cli_token().and_then(|tok| {
                let acc = github::fetch_user(&api_base, &tok)?;
                github::store_token_keychain(&tok)?;
                Ok(acc)
            });
            GitEvent::GitHubSignedIn { result: res }
        }
        GitCommand::GitHubSignOut => {
            let _ = github::delete_token_keychain();
            GitEvent::GitHubSignedOut
        }
        GitCommand::GitHubLoadUserRepos { api_base } => {
            let res = resolve_active_token()
                .ok_or_else(|| "Not signed in to GitHub.".to_string())
                .and_then(|tok| github::fetch_user_repos(&api_base, &tok));
            GitEvent::GitHubUserRepos { result: res }
        }
        GitCommand::GitHubLoadRepoMeta {
            api_base,
            repo,
            owner,
            repo_name,
            branch,
        } => {
            let res = resolve_active_token()
                .ok_or_else(|| "Not signed in to GitHub.".to_string())
                .and_then(|tok| github::fetch_repo_meta(&api_base, &tok, &owner, &repo_name, &branch));
            GitEvent::GitHubRepoMetaLoaded { repo, result: res }
        }
        GitCommand::GitHubPublishRepo {
            api_base,
            repo,
            name,
            description,
            private,
            branch,
        } => {
            let res = (|| -> Result<String, String> {
                let tok = resolve_active_token()
                    .ok_or_else(|| "Sign in to GitHub in Preferences before publishing.".to_string())?;
                let created =
                    github::create_remote_repo(&api_base, &tok, &name, &description, private)?;
                let _ = run_git(&repo, &["remote", "remove", "origin"]);
                run_git(&repo, &["remote", "add", "origin", &created.clone_url])?;
                let _ = run_git(&repo, &["push", "-u", "origin", &branch]);
                Ok(format!("Published {} to GitHub.", created.full_name))
            })();
            GitEvent::OperationFinished {
                action: "Publish repository".into(),
                repo,
                result: res,
                restored_commit: None,
                needs_refresh: true,
                notify_user: true,
            }
        }
    }
}

fn run_git_bytes(repo: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    run_git_bytes_env(repo, args, &[])
}

fn run_git_bytes_env(repo: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .args(args);
    for &(k, v) in extra_env {
        cmd.env(k, v);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("Failed to invoke git: {e}"))?;

    if output.status.success() {
        Ok(output.stdout)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let msg = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("git {} exited with {}", args.join(" "), output.status)
        };
        Err(msg)
    }
}

fn run_git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let bytes = run_git_bytes(repo, args)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn run_git_env(repo: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Result<String, String> {
    let bytes = run_git_bytes_env(repo, args, extra_env)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn run_git_with_stdin(repo: &Path, args: &[&str], input: &str) -> Result<String, String> {
    let mut child = Command::new("git")
        .current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to invoke git: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(input.as_bytes())
            .map_err(|e| format!("Failed to write patch to git: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("git {} failed: {e}", args.join(" ")))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn load_repo_snapshot(repo: &Path) -> Result<RepoSnapshot, String> {
    let status_bytes = run_git_bytes(
        repo,
        &["status", "--porcelain=v2", "--branch", "-uall", "-z"],
    )?;
    let parsed_status = parse_status_porcelain_v2_z(&status_bytes);

    let remote_url = run_git(repo, &["remote", "get-url", "origin"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let upstream_url = run_git(repo, &["remote", "get-url", "upstream"])
        .ok()
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let github_slug = remote_url.as_deref().and_then(parse_github_slug);

    let merge_state = detect_merge_state(repo);
    let conflict_counts = count_conflict_markers(repo, &parsed_status.changes);
    let branches = load_branches(repo, &parsed_status.branch);
    let unpushed_shas = load_unpushed_shas(repo, parsed_status.upstream.as_deref());
    let commits = if parsed_status.is_unborn {
        Vec::new()
    } else {
        load_commits(repo, &unpushed_shas)
    };
    let stashes = load_stashes(repo);
    let worktrees = load_worktrees(repo);
    let authors = load_authors(repo);
    let lfs_patterns = load_lfs_patterns(repo);
    let lfs_installed = Command::new("git")
        .args(["lfs", "version"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    let repo_config = RepoGitConfig {
        origin_url: remote_url.clone().unwrap_or_default(),
        upstream_url,
        user_name: run_git(repo, &["config", "--get", "user.name"])
            .unwrap_or_default()
            .trim()
            .to_string(),
        user_email: run_git(repo, &["config", "--get", "user.email"])
            .unwrap_or_default()
            .trim()
            .to_string(),
        gitignore: fs::read_to_string(repo.join(".gitignore")).unwrap_or_default(),
    };

    let last_commit = commits.first().map(|c| {
        let has_parent = run_git(repo, &["rev-parse", "--verify", "HEAD~1"]).is_ok();
        UndoCommitInfo {
            sha: c.short_sha.clone(),
            summary: c.summary.clone(),
            body: c.body.clone(),
            can_undo: has_parent,
        }
    });

    Ok(RepoSnapshot {
        repo_path: repo.to_path_buf(),
        branch: parsed_status.branch,
        detached_head: parsed_status.detached_head,
        upstream: parsed_status.upstream,
        ahead: parsed_status.ahead,
        behind: parsed_status.behind,
        remote_url,
        github_slug,
        merge_state,
        conflict_counts,
        changes: parsed_status.changes,
        branches,
        commits,
        stashes,
        worktrees,
        authors,
        lfs_patterns,
        lfs_installed,
        repo_config,
        last_commit,
        refreshed_at: SystemTime::now(),
    })
}

fn detect_merge_state(repo: &Path) -> MergeState {
    let git_dir = run_git(repo, &["rev-parse", "--git-dir"])
        .ok()
        .map(|s| {
            let p = PathBuf::from(s.trim());
            if p.is_absolute() { p } else { repo.join(p) }
        })
        .unwrap_or_else(|| repo.join(".git"));

    if git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists() {
        MergeState::Rebasing
    } else if git_dir.join("MERGE_HEAD").exists() {
        MergeState::Merging
    } else if git_dir.join("CHERRY_PICK_HEAD").exists() {
        MergeState::CherryPicking
    } else {
        MergeState::None
    }
}

fn count_conflict_markers(repo: &Path, changes: &[FileChange]) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    for c in changes {
        if c.status == FileStatus::Conflicted
            && let Ok(txt) = fs::read_to_string(repo.join(&c.path))
        {
            let count = txt
                .lines()
                .filter(|l| l.starts_with("<<<<<<<"))
                .count()
                .max(1);
            map.insert(c.path.clone(), count);
        }
    }
    map
}

#[derive(Debug, Default)]
pub struct ParsedStatus {
    pub branch: String,
    pub detached_head: bool,
    pub is_unborn: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub changes: Vec<FileChange>,
}

pub fn parse_status_porcelain_v2_z(bytes: &[u8]) -> ParsedStatus {
    let mut out = ParsedStatus::default();
    let tokens: Vec<&[u8]> = bytes.split(|&b| b == 0).collect();
    let mut i = 0;

    while i < tokens.len() {
        let tok = tokens[i];
        if tok.is_empty() {
            i += 1;
            continue;
        }
        let line = String::from_utf8_lossy(tok);

        if let Some(rest) = line.strip_prefix("# branch.oid ") {
            if rest == "(initial)" {
                out.is_unborn = true;
            }
        } else if let Some(rest) = line.strip_prefix("# branch.head ") {
            if rest == "(detached)" {
                out.detached_head = true;
                out.branch = "HEAD (detached)".into();
            } else {
                out.branch = rest.to_string();
            }
        } else if let Some(rest) = line.strip_prefix("# branch.upstream ") {
            out.upstream = Some(rest.to_string());
        } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
            for part in rest.split_whitespace() {
                if let Some(a) = part.strip_prefix('+') {
                    out.ahead = a.parse().unwrap_or(0);
                } else if let Some(b) = part.strip_prefix('-') {
                    out.behind = b.parse().unwrap_or(0);
                }
            }
        } else if line.starts_with("1 ") {
            let parts: Vec<&str> = line.splitn(9, ' ').collect();
            if parts.len() == 9 {
                let xy = parts[1].as_bytes();
                let x = *xy.first().unwrap_or(&b'.') as char;
                let y = *xy.get(1).unwrap_or(&b'.') as char;
                out.changes.push(FileChange {
                    path: parts[8].to_string(),
                    old_path: None,
                    status: status_from_xy(x, y),
                    staged: x != '.',
                    unstaged: y != '.',
                });
            }
        } else if line.starts_with("2 ") {
            let parts: Vec<&str> = line.splitn(10, ' ').collect();
            let orig = tokens
                .get(i + 1)
                .map(|b| String::from_utf8_lossy(b).into_owned());
            i += 1;
            if parts.len() == 10 {
                let xy = parts[1].as_bytes();
                let x = *xy.first().unwrap_or(&b'.') as char;
                let y = *xy.get(1).unwrap_or(&b'.') as char;
                let status = if x == 'C' || y == 'C' {
                    FileStatus::Copied
                } else {
                    FileStatus::Renamed
                };
                out.changes.push(FileChange {
                    path: parts[9].to_string(),
                    old_path: orig,
                    status,
                    staged: x != '.',
                    unstaged: y != '.',
                });
            }
        } else if line.starts_with("u ") {
            let parts: Vec<&str> = line.splitn(11, ' ').collect();
            if parts.len() == 11 {
                out.changes.push(FileChange {
                    path: parts[10].to_string(),
                    old_path: None,
                    status: FileStatus::Conflicted,
                    staged: false,
                    unstaged: true,
                });
            }
        } else if let Some(path) = line.strip_prefix("? ") {
            out.changes.push(FileChange {
                path: path.to_string(),
                old_path: None,
                status: FileStatus::Untracked,
                staged: false,
                unstaged: true,
            });
        }
        i += 1;
    }

    if out.branch.is_empty() {
        out.branch = "HEAD".into();
    }
    out.changes
        .sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
    out
}

fn status_from_xy(x: char, y: char) -> FileStatus {
    if x == 'A' || y == 'A' {
        FileStatus::Added
    } else if x == 'D' || y == 'D' {
        FileStatus::Deleted
    } else if x == 'R' || y == 'R' {
        FileStatus::Renamed
    } else if x == 'C' || y == 'C' {
        FileStatus::Copied
    } else {
        FileStatus::Modified
    }
}

fn load_branches(repo: &Path, current_branch: &str) -> Vec<BranchInfo> {
    // git for-each-ref expands %1f (two-digit hex), unlike git log which uses %x1f.
    let fmt = "%(refname:short)%1f%(refname)%1f%(upstream:short)%1f%(committerdate:relative)%1f%(subject)";
    let Ok(raw) = run_git(
        repo,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            &format!("--format={fmt}"),
            "refs/heads",
            "refs/remotes",
        ],
    ) else {
        return Vec::new();
    };

    parse_for_each_ref_branches(&raw, current_branch)
}

pub fn parse_for_each_ref_branches(raw: &str, current_branch: &str) -> Vec<BranchInfo> {
    let mut branches = Vec::new();
    for line in raw.lines() {
        let parts: Vec<&str> = line.split('\x1f').collect();
        if parts.len() < 5 {
            continue;
        }
        let name = parts[0].to_string();
        let full_ref = parts[1];
        if full_ref.ends_with("/HEAD") {
            continue;
        }
        let is_remote = full_ref.starts_with("refs/remotes/");
        let is_current = !is_remote && name == current_branch;
        let upstream = if parts[2].is_empty() {
            None
        } else {
            Some(parts[2].to_string())
        };
        branches.push(BranchInfo {
            name,
            is_current,
            is_remote,
            upstream,
            last_commit_relative: parts[3].to_string(),
            last_commit_subject: parts[4].to_string(),
        });
    }
    if let Some(pos) = branches.iter().position(|b| b.is_current) {
        let cur = branches.remove(pos);
        branches.insert(0, cur);
    }
    branches
}

fn load_unpushed_shas(repo: &Path, upstream: Option<&str>) -> HashSet<String> {
    let Some(up) = upstream else {
        return HashSet::new();
    };
    let range = format!("{up}..HEAD");
    run_git(repo, &["rev-list", &range])
        .map(|s| s.lines().map(ToOwned::to_owned).collect())
        .unwrap_or_default()
}

fn load_commits(repo: &Path, unpushed: &HashSet<String>) -> Vec<CommitInfo> {
    let fmt = "%H%x1f%h%x1f%s%x1f%b%x1f%an%x1f%ae%x1f%cr%x1f%ci%x1f%D%x1e";
    let Ok(raw) = run_git(repo, &["log", "-n", "120", &format!("--format={fmt}")]) else {
        return Vec::new();
    };

    let mut commits = Vec::new();
    for rec in raw.split('\x1e') {
        let rec = rec.trim_start_matches('\n');
        if rec.is_empty() {
            continue;
        }
        let parts: Vec<&str> = rec.split('\x1f').collect();
        if parts.len() < 9 {
            continue;
        }
        let sha = parts[0].to_string();
        let tags = parts[8]
            .split(',')
            .filter_map(|d| d.trim().strip_prefix("tag: ").map(ToOwned::to_owned))
            .collect();
        commits.push(CommitInfo {
            is_unpushed: unpushed.contains(&sha),
            sha,
            short_sha: parts[1].to_string(),
            summary: parts[2].to_string(),
            body: parts[3].trim().to_string(),
            author_name: parts[4].to_string(),
            author_email: parts[5].to_string(),
            relative_date: parts[6].to_string(),
            iso_date: parts[7].to_string(),
            tags,
        });
    }
    commits
}

fn load_stashes(repo: &Path) -> Vec<StashEntry> {
    let Ok(raw) = run_git(repo, &["stash", "list", "--format=%gd%x1f%gs%x1f%cr"]) else {
        return Vec::new();
    };
    raw.lines()
        .enumerate()
        .filter_map(|(idx, line)| {
            let parts: Vec<&str> = line.split('\x1f').collect();
            if parts.len() < 3 {
                return None;
            }
            Some(StashEntry {
                index: idx,
                message: parts[1].to_string(),
                relative_date: parts[2].to_string(),
            })
        })
        .collect()
}

fn load_worktrees(repo: &Path) -> Vec<WorktreeInfo> {
    let Ok(raw) = run_git(repo, &["worktree", "list", "--porcelain"]) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut path: Option<PathBuf> = None;
    let mut head = String::new();
    let mut branch = String::new();

    for line in raw.lines().chain(std::iter::once("")) {
        if line.is_empty() {
            if let Some(p) = path.take() {
                let is_main = out.is_empty();
                out.push(WorktreeInfo {
                    path: p,
                    branch: if branch.is_empty() {
                        "HEAD (detached)".into()
                    } else {
                        branch.clone()
                    },
                    head_short: head.chars().take(7).collect(),
                    is_main,
                });
                head.clear();
                branch.clear();
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("worktree ") {
            path = Some(PathBuf::from(rest));
        } else if let Some(rest) = line.strip_prefix("HEAD ") {
            head = rest.to_string();
        } else if let Some(rest) = line.strip_prefix("branch ") {
            branch = rest.strip_prefix("refs/heads/").unwrap_or(rest).to_string();
        }
    }
    out
}

fn load_authors(repo: &Path) -> Vec<AuthorInfo> {
    let Ok(raw) = run_git(repo, &["log", "-n", "150", "--format=%an%x1f%ae"]) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in raw.lines() {
        if let Some((name, email)) = line.split_once('\x1f') {
            let key = email.to_ascii_lowercase();
            if !email.is_empty() && seen.insert(key) {
                out.push(AuthorInfo {
                    name: name.to_string(),
                    email: email.to_string(),
                });
            }
        }
    }
    out
}

fn load_lfs_patterns(repo: &Path) -> Vec<String> {
    let Ok(txt) = fs::read_to_string(repo.join(".gitattributes")) else {
        return Vec::new();
    };
    txt.lines()
        .filter(|l| l.contains("filter=lfs"))
        .filter_map(|l| l.split_whitespace().next().map(ToOwned::to_owned))
        .collect()
}

fn decode_image_frame(bytes: &[u8]) -> Option<ImageFrame> {
    // Cap decoded image memory by downscaling images wider than 1024px.
    let img = image::load_from_memory(bytes).ok()?;
    let resized = if img.width() > 1024 || img.height() > 1024 {
        img.thumbnail(1024, 1024)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    Some(ImageFrame {
        width: rgba.width() as usize,
        height: rgba.height() as usize,
        bytes: bytes.len(),
        rgba: rgba.into_raw(),
    })
}

fn load_working_diff(
    repo: &Path,
    change: &FileChange,
    force_full: bool,
    hide_whitespace: bool,
    context_lines: u32,
) -> Result<ParsedDiff, String> {
    if is_image_path(&change.path) {
        let old_image = if change.status != FileStatus::Untracked && change.status != FileStatus::Added {
            let spec = format!("HEAD:{}", change.old_path.as_deref().unwrap_or(&change.path));
            run_git_bytes(repo, &["show", &spec])
                .ok()
                .and_then(|b| decode_image_frame(&b))
        } else {
            None
        };
        let new_image = if change.status != FileStatus::Deleted {
            fs::read(repo.join(&change.path))
                .ok()
                .and_then(|b| decode_image_frame(&b))
        } else {
            None
        };
        if old_image.is_some() || new_image.is_some() {
            return Ok(ParsedDiff::image(
                change.path.clone(),
                ImageDiffData {
                    old_image,
                    new_image,
                },
            ));
        }
    }

    if change.status == FileStatus::Untracked {
        let full_path = repo.join(&change.path);
        let bytes = fs::read(&full_path)
            .map_err(|e| format!("Could not read {}: {e}", change.path))?;
        let probe_len = bytes.len().min(8192);
        if bytes[..probe_len].contains(&0) {
            return Ok(ParsedDiff::binary(change.path.clone(), bytes.len()));
        }
        let content = String::from_utf8_lossy(&bytes);
        return Ok(ParsedDiff::from_new_file_text(
            change.path.clone(),
            &content,
            force_full,
        ));
    }

    let has_head = run_git(repo, &["rev-parse", "--verify", "HEAD"]).is_ok();
    let unified_arg = format!("--unified={context_lines}");
    let mut args = vec!["diff"];
    if has_head {
        args.push("HEAD");
    } else {
        args.push("--cached");
    }
    args.push("--no-color");
    args.push(&unified_arg);
    if hide_whitespace {
        args.push("-w");
    }
    args.push("--");
    args.push(&change.path);

    let raw = run_git(repo, &args).unwrap_or_default();
    if raw.trim().is_empty() && change.staged {
        let mut cargs = vec!["diff", "--cached", "--no-color", &unified_arg];
        if hide_whitespace {
            cargs.push("-w");
        }
        cargs.push("--");
        cargs.push(&change.path);
        let cached = run_git(repo, &cargs).unwrap_or_default();
        return Ok(ParsedDiff::parse_unified(
            change.path.clone(),
            &cached,
            force_full,
        ));
    }

    Ok(ParsedDiff::parse_unified(
        change.path.clone(),
        &raw,
        force_full,
    ))
}

fn load_commit_detail(repo: &Path, commit: CommitInfo) -> Result<CommitDetail, String> {
    let status_out = run_git(
        repo,
        &[
            "diff-tree",
            "--no-commit-id",
            "--name-status",
            "-r",
            "--root",
            "-M",
            &commit.sha,
        ],
    )?;
    let numstat_out = run_git(
        repo,
        &[
            "diff-tree",
            "--no-commit-id",
            "--numstat",
            "-r",
            "--root",
            "-M",
            &commit.sha,
        ],
    )
    .unwrap_or_default();

    let mut stats_by_path = HashMap::<String, (Option<usize>, Option<usize>)>::new();
    let mut total_additions = 0usize;
    let mut total_deletions = 0usize;
    for line in numstat_out.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() >= 3 {
            let add = parts[0].parse::<usize>().ok();
            let del = parts[1].parse::<usize>().ok();
            total_additions += add.unwrap_or(0);
            total_deletions += del.unwrap_or(0);
            let path = parts.last().unwrap_or(&"").to_string();
            stats_by_path.insert(path, (add, del));
        }
    }

    let mut files = Vec::new();
    for line in status_out.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 2 {
            continue;
        }
        let code = parts[0].chars().next().unwrap_or('M');
        let (old_path, path) = if (code == 'R' || code == 'C') && parts.len() >= 3 {
            (Some(parts[1].to_string()), parts[2].to_string())
        } else {
            (None, parts[1].to_string())
        };
        let status = match code {
            'A' => FileStatus::Added,
            'D' => FileStatus::Deleted,
            'R' => FileStatus::Renamed,
            'C' => FileStatus::Copied,
            _ => FileStatus::Modified,
        };
        let (additions, deletions) = stats_by_path.get(&path).copied().unwrap_or((None, None));
        files.push(CommitFileChange {
            path,
            old_path,
            status,
            additions,
            deletions,
        });
    }

    Ok(CommitDetail {
        commit,
        files,
        total_additions,
        total_deletions,
    })
}

fn load_commit_file_diff(
    repo: &Path,
    sha: &str,
    path: &str,
    force_full: bool,
    hide_whitespace: bool,
    context_lines: u32,
) -> Result<ParsedDiff, String> {
    if is_image_path(path) {
        let old_spec = format!("{sha}~1:{path}");
        let new_spec = format!("{sha}:{path}");
        let old_image = run_git_bytes(repo, &["show", &old_spec])
            .ok()
            .and_then(|b| decode_image_frame(&b));
        let new_image = run_git_bytes(repo, &["show", &new_spec])
            .ok()
            .and_then(|b| decode_image_frame(&b));
        if old_image.is_some() || new_image.is_some() {
            return Ok(ParsedDiff::image(
                path.to_string(),
                ImageDiffData {
                    old_image,
                    new_image,
                },
            ));
        }
    }

    let unified_arg = format!("--unified={context_lines}");
    let mut args = vec!["show", "--format=", "--no-color", &unified_arg];
    if hide_whitespace {
        args.push("-w");
    }
    args.push(sha);
    args.push("--");
    args.push(path);
    let raw = run_git(repo, &args)?;
    Ok(ParsedDiff::parse_unified(path.to_string(), &raw, force_full))
}

enum CommitOutcome {
    Done(String),
    SecretsFound(Vec<SecretHit>),
}

#[allow(clippy::too_many_arguments)]
fn perform_commit(
    repo: &Path,
    selected_paths: &[String],
    all_paths: &[String],
    partial_patches: &HashMap<String, String>,
    summary: &str,
    description: &str,
    amend: bool,
    co_authors: &[String],
    bypass_secret_scan: bool,
) -> Result<CommitOutcome, String> {
    let summary = summary.trim();
    if summary.is_empty() {
        return Err("Commit summary is required.".into());
    }
    if !amend && selected_paths.is_empty() {
        return Err("Select at least one file to commit.".into());
    }

    // Reset all working-tree paths in index first so partial/full staging reflects exact checkboxes.
    if !all_paths.is_empty() {
        let mut reset_args = vec!["reset", "-q", "HEAD", "--"];
        reset_args.extend(all_paths.iter().map(String::as_str));
        let _ = run_git(repo, &reset_args);
    }

    let mut full_stage = Vec::new();
    for path in selected_paths {
        if let Some(patch) = partial_patches.get(path) {
            run_git_with_stdin(repo, &["apply", "--cached", "--unidiff-zero", "-"], patch)
                .map_err(|e| format!("Partial stage failed for {path}: {e}"))?;
        } else {
            full_stage.push(path.as_str());
        }
    }

    if !full_stage.is_empty() {
        let mut add_args = vec!["add", "-A", "--"];
        add_args.extend(full_stage.iter().copied());
        run_git(repo, &add_args)?;
    }

    if !bypass_secret_scan && !selected_paths.is_empty() {
        let staged_diff = run_git(repo, &["diff", "--cached", "--no-color", "--unified=0"])
            .unwrap_or_default();
        let mut hits = Vec::new();
        let mut current_file = String::new();
        for line in staged_diff.lines() {
            if let Some(p) = line.strip_prefix("+++ b/") {
                current_file = p.to_string();
            } else if line.starts_with('+') && !line.starts_with("+++ ") {
                hits.extend(scan_text_for_secrets(&current_file, line));
            }
        }
        if !hits.is_empty() {
            return Ok(CommitOutcome::SecretsFound(hits));
        }
    }

    let mut full_desc = description.trim().to_string();
    if !co_authors.is_empty() {
        if !full_desc.is_empty() {
            full_desc.push_str("\n\n");
        }
        full_desc.push_str(&co_authors.join("\n"));
    }

    let mut commit_args = vec!["commit"];
    if amend {
        commit_args.push("--amend");
    }
    commit_args.push("-m");
    commit_args.push(summary);
    if !full_desc.is_empty() {
        commit_args.push("-m");
        commit_args.push(&full_desc);
    }
    run_git(repo, &commit_args)?;
    let verb = if amend { "Amended" } else { "Committed" };
    Ok(CommitOutcome::Done(format!("{verb} \"{summary}\".")))
}

fn save_repo_settings(repo: &Path, s: &RepoGitConfig) -> Result<String, String> {
    let origin = s.origin_url.trim();
    if !origin.is_empty() {
        if run_git(repo, &["remote", "get-url", "origin"]).is_ok() {
            run_git(repo, &["remote", "set-url", "origin", origin])?;
        } else {
            run_git(repo, &["remote", "add", "origin", origin])?;
        }
    }
    let upstream = s.upstream_url.trim();
    if !upstream.is_empty() {
        if run_git(repo, &["remote", "get-url", "upstream"]).is_ok() {
            run_git(repo, &["remote", "set-url", "upstream", upstream])?;
        } else {
            run_git(repo, &["remote", "add", "upstream", upstream])?;
        }
    }
    if !s.user_name.trim().is_empty() {
        run_git(repo, &["config", "--local", "user.name", s.user_name.trim()])?;
    }
    if !s.user_email.trim().is_empty() {
        run_git(
            repo,
            &["config", "--local", "user.email", s.user_email.trim()],
        )?;
    }
    let gi_path = repo.join(".gitignore");
    if gi_path.exists() || !s.gitignore.trim().is_empty() {
        fs::write(&gi_path, &s.gitignore)
            .map_err(|e| format!("Failed to write .gitignore: {e}"))?;
    }
    Ok("Saved repository settings.".into())
}

fn discard_files(repo: &Path, files: &[FileChange]) -> Result<String, String> {
    let mut tracked = Vec::new();
    let mut untracked = Vec::new();
    for f in files {
        if f.status == FileStatus::Untracked {
            untracked.push(&f.path);
        } else {
            tracked.push(f.path.as_str());
        }
    }

    if !tracked.is_empty() {
        let mut reset_args = vec!["reset", "-q", "HEAD", "--"];
        reset_args.extend(tracked.iter().copied());
        let _ = run_git(repo, &reset_args);

        let mut checkout_args = vec!["checkout", "--"];
        checkout_args.extend(tracked.iter().copied());
        run_git(repo, &checkout_args)?;
    }

    for rel in &untracked {
        let full = repo.join(rel);
        if full.is_dir() {
            fs::remove_dir_all(&full)
                .map_err(|e| format!("Could not remove directory {rel}: {e}"))?;
        } else if full.exists() {
            fs::remove_file(&full).map_err(|e| format!("Could not remove {rel}: {e}"))?;
        }
    }

    Ok(format!("Discarded {} file(s).", files.len()))
}

fn clone_repo(url: &str, destination: &Path) -> Result<PathBuf, String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("Repository URL is required.".into());
    }
    let output = Command::new("git")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .args(["clone", url])
        .arg(destination)
        .output()
        .map_err(|e| format!("Failed to invoke git clone: {e}"))?;

    if output.status.success() {
        Ok(fs::canonicalize(destination).unwrap_or_else(|_| destination.to_path_buf()))
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn init_repo(path: &Path, initial_branch: &str, create_readme: bool) -> Result<PathBuf, String> {
    fs::create_dir_all(path).map_err(|e| format!("Could not create directory: {e}"))?;
    let branch = if initial_branch.trim().is_empty() {
        "main"
    } else {
        initial_branch.trim()
    };
    run_git(path, &["init", "-b", branch])?;
    if create_readme {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Repository");
        let readme = path.join("README.md");
        if !readme.exists() {
            fs::write(&readme, format!("# {name}\n"))
                .map_err(|e| format!("Failed to write README.md: {e}"))?;
        }
    }
    Ok(fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()))
}

pub fn install_cli_tool() -> Result<String, String> {
    let Some(home) = dirs::home_dir() else {
        return Err("Could not determine home directory.".into());
    };
    let bin_dir = home.join(".local").join("bin");
    fs::create_dir_all(&bin_dir).map_err(|e| format!("Failed to create ~/.local/bin: {e}"))?;
    let target = bin_dir.join("github");
    let script = "#!/bin/sh\nopen -a \"GitHub Desktop\" \"${1:-.}\"\n";
    fs::write(&target, script).map_err(|e| format!("Failed to write CLI launcher: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o755));
    }
    Ok(format!(
        "Installed CLI tool at {} (usage: github <repo-path>).",
        target.display()
    ))
}

pub fn send_macos_notification(title: &str, message: &str) {
    #[cfg(target_os = "macos")]
    {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(
            "display notification \"{}\" with title \"{}\"",
            esc(message),
            esc(title)
        );
        let _ = Command::new("osascript").args(["-e", &script]).spawn();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (title, message);
    }
}

pub fn open_in_finder(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open Finder: {e}"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open file manager: {e}"))
    }
}

pub fn open_in_terminal(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-a", "Terminal"])
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open Terminal: {e}"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Command::new("x-terminal-emulator")
            .current_dir(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open terminal: {e}"))
    }
}

pub fn open_in_editor(editor: &str, path: &Path) -> Result<(), String> {
    let editor = editor.trim();
    if editor.is_empty() {
        return Err("No external editor configured in Preferences.".into());
    }
    if Command::new(editor).arg(path).spawn().is_ok() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        if Command::new("open")
            .args(["-a", editor])
            .arg(path)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
    }
    Err(format!(
        "Failed to launch editor \"{editor}\". Update External editor in Preferences."
    ))
}

pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open URL: {e}"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open URL: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_porcelain_v2_branch_and_files() {
        let sample = b"# branch.oid 1234567890\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\01 .M N... 100644 100644 100644 aaaa bbbb src/my file.rs\02 R. N... 100644 100644 100644 aaaa bbbb R100 new_name.rs\0old_name.rs\0? untracked.txt\0u UU N... 100644 100644 100644 100644 a b c conflict.rs\0";
        let st = parse_status_porcelain_v2_z(sample);
        assert_eq!(st.branch, "main");
        assert_eq!(st.upstream.as_deref(), Some("origin/main"));
        assert_eq!(st.ahead, 2);
        assert_eq!(st.behind, 1);
        assert_eq!(st.changes.len(), 4);

        let renamed = st.changes.iter().find(|c| c.path == "new_name.rs").unwrap();
        assert_eq!(renamed.status, FileStatus::Renamed);
        assert_eq!(renamed.old_path.as_deref(), Some("old_name.rs"));

        let spaced = st
            .changes
            .iter()
            .find(|c| c.path == "src/my file.rs")
            .unwrap();
        assert_eq!(spaced.status, FileStatus::Modified);
        assert!(spaced.unstaged);

        let conflict = st.changes.iter().find(|c| c.path == "conflict.rs").unwrap();
        assert_eq!(conflict.status, FileStatus::Conflicted);
    }

    #[test]
    fn parses_for_each_ref_local_and_remote_branches() {
        let raw = "\
origin/project/909-06-26-E-PMO\x1frefs/remotes/origin/project/909-06-26-E-PMO\x1f\x1f20 hours ago\x1fFix auth
111-feature-2fa\x1frefs/heads/111-feature-2fa\x1forigin/111-feature-2fa\x1f5 days ago\x1fFeat: update package
origin\x1frefs/remotes/origin/HEAD\x1f\x1f5 days ago\x1fHEAD symref
origin/DEV\x1frefs/remotes/origin/DEV\x1f\x1f10 months ago\x1fMerge PR
";
        let branches = parse_for_each_ref_branches(raw, "111-feature-2fa");
        assert_eq!(branches.len(), 3);
        assert_eq!(branches[0].name, "111-feature-2fa");
        assert!(branches[0].is_current);
        assert!(!branches[0].is_remote);
        assert_eq!(branches[1].name, "origin/project/909-06-26-E-PMO");
        assert!(branches[1].is_remote);
        assert_eq!(branches[2].name, "origin/DEV");
        assert!(branches[2].is_remote);
    }
}
