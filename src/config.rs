use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DiffDisplayMode {
    #[default]
    Unified,
    Split,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoEntry {
    pub path: PathBuf,
    pub name: String,
    #[serde(default)]
    pub alias: Option<String>,
}

impl RepoEntry {
    pub fn from_path(path: PathBuf) -> Self {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| path.display().to_string());
        Self {
            path,
            name,
            alias: None,
        }
    }

    pub fn display_name(&self) -> &str {
        self.alias
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.name)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub repositories: Vec<RepoEntry>,
    pub active_repo: Option<PathBuf>,
    pub theme: ThemeMode,
    pub diff_mode: DiffDisplayMode,
    pub hide_whitespace: bool,
    pub syntax_highlight: bool,
    pub notifications_enabled: bool,
    pub auto_watch: bool,
    pub github_api_base: String,
    pub github_login: Option<String>,
    pub sidebar_width: f32,
    pub history_files_width: f32,
    pub external_editor: String,
    pub window_width: f32,
    pub window_height: f32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            repositories: Vec::new(),
            active_repo: None,
            theme: ThemeMode::System,
            diff_mode: DiffDisplayMode::Unified,
            hide_whitespace: false,
            syntax_highlight: true,
            notifications_enabled: true,
            auto_watch: true,
            github_api_base: "https://api.github.com".to_string(),
            github_login: None,
            sidebar_width: 250.0,
            history_files_width: 250.0,
            external_editor: detect_default_editor(),
            window_width: 1180.0,
            window_height: 760.0,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("github-desktop-rs").join("config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::bootstrap_default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            let cfg = Self::bootstrap_default();
            let _ = cfg.save();
            return cfg;
        };
        match serde_json::from_str::<Self>(&raw) {
            Ok(mut cfg) => {
                cfg.repositories.retain(|r| is_git_repo(&r.path));
                if let Some(ref active) = cfg.active_repo
                    && !cfg.repositories.iter().any(|r| &r.path == active)
                {
                    cfg.active_repo = cfg.repositories.first().map(|r| r.path.clone());
                }
                if cfg.sidebar_width < 220.0 {
                    cfg.sidebar_width = 250.0;
                }
                if cfg.history_files_width < 140.0 {
                    cfg.history_files_width = 250.0;
                }
                if cfg.github_api_base.trim().is_empty() {
                    cfg.github_api_base = "https://api.github.com".to_string();
                }
                cfg
            }
            Err(_) => Self::bootstrap_default(),
        }
    }

    fn bootstrap_default() -> Self {
        let mut cfg = Self::default();
        if let Some(home) = dirs::home_dir() {
            let github_dir = home.join("Documents").join("GitHub");
            if github_dir.is_dir() {
                cfg.repositories = discover_git_repos(&github_dir);
                cfg.active_repo = cfg.repositories.first().map(|r| r.path.clone());
            }
        }
        cfg
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::config_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }

    pub fn add_or_select_repo(&mut self, path: PathBuf) -> bool {
        let canonical = fs::canonicalize(&path).unwrap_or(path);
        if !is_git_repo(&canonical) {
            return false;
        }
        if !self.repositories.iter().any(|r| r.path == canonical) {
            self.repositories.push(RepoEntry::from_path(canonical.clone()));
            self.repositories.sort_by(|a, b| {
                a.display_name()
                    .to_lowercase()
                    .cmp(&b.display_name().to_lowercase())
            });
        }
        self.active_repo = Some(canonical);
        let _ = self.save();
        true
    }

    pub fn remove_repo(&mut self, path: &Path) {
        self.repositories.retain(|r| r.path != path);
        if self.active_repo.as_deref() == Some(path) {
            self.active_repo = self.repositories.first().map(|r| r.path.clone());
        }
        let _ = self.save();
    }

    pub fn active_repo_entry(&self) -> Option<&RepoEntry> {
        let active = self.active_repo.as_ref()?;
        self.repositories.iter().find(|r| &r.path == active)
    }
}

pub fn is_git_repo(path: &Path) -> bool {
    path.is_dir() && path.join(".git").exists()
}

pub fn discover_git_repos(root: &Path) -> Vec<RepoEntry> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut repos = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if is_git_repo(&path) {
            let canonical = fs::canonicalize(&path).unwrap_or(path);
            repos.push(RepoEntry::from_path(canonical));
        }
    }
    repos.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    repos
}

pub fn detect_system_dark_mode() -> bool {
    #[cfg(target_os = "macos")]
    {
        Command::new("defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
            .map(|o| {
                o.status.success()
                    && String::from_utf8_lossy(&o.stdout)
                        .trim()
                        .eq_ignore_ascii_case("dark")
            })
            .unwrap_or(true)
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

fn detect_default_editor() -> String {
    for cmd in ["cursor", "code", "zed"] {
        if Command::new("which")
            .arg(cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return cmd.to_string();
        }
    }
    #[cfg(target_os = "macos")]
    {
        for app in ["Visual Studio Code", "Cursor", "Antigravity IDE", "Zed"] {
            let p = format!("/Applications/{app}.app");
            if Path::new(&p).is_dir() {
                return app.to_string();
            }
        }
    }
    "code".to_string()
}
