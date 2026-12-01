use std::io::Write;
use std::process::{Command, Stdio};

use serde::Deserialize;

const KEYCHAIN_SERVICE: &str = "github-desktop-rs";
const KEYCHAIN_ACCOUNT: &str = "github-token";

#[derive(Debug, Clone)]
pub struct GitHubAccount {
    pub login: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RemoteRepo {
    pub full_name: String,
    pub clone_url: String,
    pub description: Option<String>,
    pub private: bool,
}

#[derive(Debug, Clone)]
pub struct PullRequestInfo {
    pub number: u64,
    pub title: String,
    pub head_ref: String,
    pub base_ref: String,
    pub author: String,
    pub draft: bool,
    pub html_url: String,
}

#[derive(Debug, Clone, Default)]
pub struct CheckRunSummary {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub pending: usize,
    pub details_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct IssueRef {
    pub number: u64,
    pub title: String,
}

#[derive(Debug, Clone, Default)]
pub struct GitHubRepoMeta {
    pub pull_requests: Vec<PullRequestInfo>,
    pub check_runs: CheckRunSummary,
    pub issues: Vec<IssueRef>,
    pub branch_rules: Vec<String>,
}

pub fn store_token_keychain(token: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = delete_token_keychain();
        let output = Command::new("security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
                "-w",
                token.trim(),
            ])
            .output()
            .map_err(|e| format!("Failed to invoke macOS Keychain: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err("Could not save token in macOS Keychain.".into())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = token;
        Err("Keychain storage is currently implemented for macOS.".into())
    }
}

pub fn load_token_keychain() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("security")
            .args([
                "find-generic-password",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
                "-w",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let tok = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if tok.is_empty() { None } else { Some(tok) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

pub fn delete_token_keychain() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("security")
            .args([
                "delete-generic-password",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
            ])
            .output();
    }
    Ok(())
}

pub fn read_gh_cli_token() -> Result<String, String> {
    let out = Command::new("gh")
        .args(["auth", "token"])
        .output()
        .map_err(|e| format!("gh CLI unavailable: {e}"))?;
    if !out.status.success() {
        return Err("gh CLI is not logged in. Run `gh auth login` or paste a token.".into());
    }
    let tok = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if tok.is_empty() {
        Err("gh CLI returned an empty token.".into())
    } else {
        Ok(tok)
    }
}

pub fn resolve_active_token() -> Option<String> {
    load_token_keychain().or_else(|| read_gh_cli_token().ok())
}

// Pass Authorization header via curl config stdin so the token never appears in process argv.
fn curl_json(
    method: &str,
    url: &str,
    token: &str,
    body_json: Option<&str>,
) -> Result<serde_json::Value, String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "--fail-with-body",
        "--max-time",
        "15",
        "-X",
        method,
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "X-GitHub-Api-Version: 2022-11-28",
        "-H",
        "User-Agent: github-desktop-rs",
        "-K",
        "-",
    ]);
    if let Some(body) = body_json {
        cmd.args(["-H", "Content-Type: application/json", "--data-raw", body]);
    }
    cmd.arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to invoke curl: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let escaped = token.replace('\\', "\\\\").replace('"', "\\\"");
        let _ = writeln!(stdin, "header = \"Authorization: Bearer {escaped}\"");
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("GitHub API request failed: {e}"))?;
    if !out.status.success() {
        let body = String::from_utf8_lossy(&out.stdout);
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body)
            && let Some(msg) = v.get("message").and_then(|m| m.as_str())
        {
            return Err(format!("GitHub API: {msg}"));
        }
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "GitHub API request returned an error.".into()
        } else {
            err
        });
    }

    serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Invalid JSON from GitHub API: {e}"))
}

#[derive(Deserialize)]
struct ApiUser {
    login: String,
    name: Option<String>,
}

pub fn fetch_user(api_base: &str, token: &str) -> Result<GitHubAccount, String> {
    let url = format!("{}/user", api_base.trim_end_matches('/'));
    let val = curl_json("GET", &url, token, None)?;
    let u: ApiUser =
        serde_json::from_value(val).map_err(|e| format!("Failed to parse user profile: {e}"))?;
    Ok(GitHubAccount {
        login: u.login,
        name: u.name,
    })
}

#[derive(Deserialize)]
struct ApiRepo {
    full_name: String,
    clone_url: String,
    description: Option<String>,
    private: bool,
}

pub fn fetch_user_repos(api_base: &str, token: &str) -> Result<Vec<RemoteRepo>, String> {
    let url = format!(
        "{}/user/repos?sort=updated&per_page=100&affiliation=owner,collaborator,organization_member",
        api_base.trim_end_matches('/')
    );
    let val = curl_json("GET", &url, token, None)?;
    let list: Vec<ApiRepo> =
        serde_json::from_value(val).map_err(|e| format!("Failed to parse repositories: {e}"))?;
    Ok(list
        .into_iter()
        .map(|r| RemoteRepo {
            full_name: r.full_name,
            clone_url: r.clone_url,
            description: r.description,
            private: r.private,
        })
        .collect())
}

pub fn create_remote_repo(
    api_base: &str,
    token: &str,
    name: &str,
    description: &str,
    private: bool,
) -> Result<RemoteRepo, String> {
    let url = format!("{}/user/repos", api_base.trim_end_matches('/'));
    let payload = serde_json::json!({
        "name": name.trim(),
        "description": description.trim(),
        "private": private,
    })
    .to_string();
    let val = curl_json("POST", &url, token, Some(&payload))?;
    let r: ApiRepo =
        serde_json::from_value(val).map_err(|e| format!("Failed to parse created repo: {e}"))?;
    Ok(RemoteRepo {
        full_name: r.full_name,
        clone_url: r.clone_url,
        description: r.description,
        private: r.private,
    })
}

pub fn fetch_repo_meta(
    api_base: &str,
    token: &str,
    owner: &str,
    repo: &str,
    branch: &str,
) -> Result<GitHubRepoMeta, String> {
    let base = api_base.trim_end_matches('/');
    let mut meta = GitHubRepoMeta::default();

    // Open Pull Requests.
    let pr_url = format!("{base}/repos/{owner}/{repo}/pulls?state=open&per_page=40");
    if let Ok(val) = curl_json("GET", &pr_url, token, None)
        && let Some(arr) = val.as_array()
    {
        for item in arr {
            let number = item.get("number").and_then(|v| v.as_u64()).unwrap_or(0);
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let head_ref = item
                .pointer("/head/ref")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let base_ref = item
                .pointer("/base/ref")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let author = item
                .pointer("/user/login")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let draft = item.get("draft").and_then(|v| v.as_bool()).unwrap_or(false);
            let html_url = item
                .get("html_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if number > 0 {
                meta.pull_requests.push(PullRequestInfo {
                    number,
                    title,
                    head_ref,
                    base_ref,
                    author,
                    draft,
                    html_url,
                });
            }
        }
    }

    // CI Check Runs on active branch.
    let encoded_branch = percent_encode_segment(branch);
    let checks_url =
        format!("{base}/repos/{owner}/{repo}/commits/{encoded_branch}/check-runs?per_page=50");
    if let Ok(val) = curl_json("GET", &checks_url, token, None)
        && let Some(runs) = val.get("check_runs").and_then(|v| v.as_array())
    {
        meta.check_runs.total = runs.len();
        for run in runs {
            let status = run.get("status").and_then(|v| v.as_str()).unwrap_or("");
            let conclusion = run.get("conclusion").and_then(|v| v.as_str()).unwrap_or("");
            if meta.check_runs.details_url.is_none() {
                meta.check_runs.details_url = run
                    .get("html_url")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned);
            }
            if status != "completed" {
                meta.check_runs.pending += 1;
            } else if matches!(conclusion, "success" | "neutral" | "skipped") {
                meta.check_runs.passed += 1;
            } else {
                meta.check_runs.failed += 1;
            }
        }
    }

    // Open Issues (for # autocomplete in commit messages).
    let issues_url = format!("{base}/repos/{owner}/{repo}/issues?state=open&per_page=30");
    if let Ok(val) = curl_json("GET", &issues_url, token, None)
        && let Some(arr) = val.as_array()
    {
        for item in arr {
            let number = item.get("number").and_then(|v| v.as_u64()).unwrap_or(0);
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if number > 0 {
                meta.issues.push(IssueRef { number, title });
            }
        }
    }

    // Branch Rulesets (best-effort; some private repos return 403/404).
    let rules_url = format!("{base}/repos/{owner}/{repo}/rules/branches/{encoded_branch}");
    if let Ok(val) = curl_json("GET", &rules_url, token, None)
        && let Some(arr) = val.as_array()
    {
        for rule in arr {
            if let Some(kind) = rule.get("type").and_then(|v| v.as_str()) {
                meta.branch_rules.push(kind.replace('_', " "));
            }
        }
    }

    Ok(meta)
}

pub fn parse_github_slug(remote_url: &str) -> Option<(String, String)> {
    let raw = remote_url.trim().trim_end_matches('/').trim_end_matches(".git");
    let path = if let Some(rest) = raw.strip_prefix("git@github.com:") {
        rest
    } else if let Some(rest) = raw.strip_prefix("ssh://git@github.com/") {
        rest
    } else if let Some(rest) = raw.strip_prefix("https://github.com/") {
        rest
    } else if let Some(rest) = raw.strip_prefix("http://github.com/") {
        rest
    } else {
        return None;
    };
    let mut parts = path.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    if owner.is_empty() || repo.is_empty() {
        None
    } else {
        Some((owner.to_string(), repo.to_string()))
    }
}

fn percent_encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_https_and_ssh_github_slugs() {
        assert_eq!(
            parse_github_slug("https://github.com/owner/my-repo.git"),
            Some(("owner".into(), "my-repo".into()))
        );
        assert_eq!(
            parse_github_slug("git@github.com:org/project.git"),
            Some(("org".into(), "project".into()))
        );
    }
}
