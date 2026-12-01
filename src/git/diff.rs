use std::collections::HashSet;

use super::models::{FileChange, FileStatus, ImageDiffData, SecretHit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Add,
    Delete,
    NoNewline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineRange {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub id: usize,
    pub kind: DiffLineKind,
    pub old_lineno: Option<u32>,
    pub new_lineno: Option<u32>,
    pub text: String,
    pub highlight: Option<InlineRange>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    pub header: String,
    pub old_start: u32,
    pub new_start: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitRow {
    pub left: Option<DiffLine>,
    pub right: Option<DiffLine>,
    pub is_hunk_header: bool,
    pub hunk_header: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedDiff {
    pub path: String,
    pub is_binary: bool,
    pub is_truncated: bool,
    pub additions: usize,
    pub deletions: usize,
    pub hunks: Vec<DiffHunk>,
    pub image_diff: Option<ImageDiffData>,
    pub notice: Option<String>,
}

pub const MAX_DEFAULT_DIFF_BYTES: usize = 512 * 1024;
pub const MAX_DEFAULT_DIFF_LINES: usize = 4_000;

pub fn is_image_path(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp")
}

impl ParsedDiff {
    pub fn empty(path: String, notice: Option<String>) -> Self {
        Self {
            path,
            is_binary: false,
            is_truncated: false,
            additions: 0,
            deletions: 0,
            hunks: Vec::new(),
            image_diff: None,
            notice,
        }
    }

    pub fn binary(path: String, total_bytes: usize) -> Self {
        Self {
            path,
            is_binary: true,
            is_truncated: false,
            additions: 0,
            deletions: 0,
            hunks: Vec::new(),
            image_diff: None,
            notice: Some(format!("Binary file ({total_bytes} bytes). Text diff is unavailable.")),
        }
    }

    pub fn image(path: String, data: ImageDiffData) -> Self {
        Self {
            path,
            is_binary: true,
            is_truncated: false,
            additions: 0,
            deletions: 0,
            hunks: Vec::new(),
            image_diff: Some(data),
            notice: None,
        }
    }

    pub fn from_new_file_text(path: String, content: &str, force_full: bool) -> Self {
        let total_bytes = content.len();
        if !force_full && total_bytes > MAX_DEFAULT_DIFF_BYTES {
            return Self {
                path,
                is_binary: false,
                is_truncated: true,
                additions: content.lines().count(),
                deletions: 0,
                hunks: Vec::new(),
                image_diff: None,
                notice: Some(format!(
                    "Large new file ({:.1} KB). Click \"Show full diff\" to load it.",
                    total_bytes as f64 / 1024.0
                )),
            };
        }

        let mut lines = Vec::new();
        let mut lineno = 1u32;
        let mut next_id = 0usize;
        let mut truncated = false;
        for line in content.lines() {
            if !force_full && lines.len() >= MAX_DEFAULT_DIFF_LINES {
                truncated = true;
                break;
            }
            lines.push(DiffLine {
                id: next_id,
                kind: DiffLineKind::Add,
                old_lineno: None,
                new_lineno: Some(lineno),
                text: line.to_string(),
                highlight: None,
            });
            next_id += 1;
            lineno += 1;
        }
        let count = lines.len();
        let hunk = DiffHunk {
            header: format!("@@ -0,0 +1,{count} @@"),
            old_start: 0,
            new_start: 1,
            lines,
        };
        Self {
            path,
            is_binary: false,
            is_truncated: truncated,
            additions: count,
            deletions: 0,
            hunks: if count > 0 { vec![hunk] } else { Vec::new() },
            image_diff: None,
            notice: if truncated {
                Some("Diff truncated for low memory usage. Click \"Show full diff\" to expand.".into())
            } else if count == 0 {
                Some("Empty file.".into())
            } else {
                None
            },
        }
    }

    pub fn parse_unified(path: String, raw: &str, force_full: bool) -> Self {
        let total_bytes = raw.len();
        if raw.contains("Binary files ") && raw.contains(" differ")
            || raw.contains("GIT binary patch")
        {
            return Self::binary(path, total_bytes);
        }

        if !force_full && total_bytes > MAX_DEFAULT_DIFF_BYTES {
            return Self {
                path,
                is_binary: false,
                is_truncated: true,
                additions: 0,
                deletions: 0,
                hunks: Vec::new(),
                image_diff: None,
                notice: Some(format!(
                    "Large diff ({:.1} KB) hidden to keep RAM usage low. Click \"Show full diff\" to render.",
                    total_bytes as f64 / 1024.0
                )),
            };
        }

        let mut hunks = Vec::new();
        let mut current_hunk: Option<DiffHunk> = None;
        let mut old_ln = 0u32;
        let mut new_ln = 0u32;
        let mut additions = 0usize;
        let mut deletions = 0usize;
        let mut rendered_lines = 0usize;
        let mut next_id = 0usize;
        let mut truncated = false;

        for raw_line in raw.lines() {
            if raw_line.starts_with("diff --git ")
                || raw_line.starts_with("index ")
                || raw_line.starts_with("--- ")
                || raw_line.starts_with("+++ ")
                || raw_line.starts_with("new file mode ")
                || raw_line.starts_with("deleted file mode ")
                || raw_line.starts_with("old mode ")
                || raw_line.starts_with("new mode ")
                || raw_line.starts_with("similarity index ")
                || raw_line.starts_with("rename from ")
                || raw_line.starts_with("rename to ")
            {
                continue;
            }

            if raw_line.starts_with("@@ ") {
                if let Some(mut h) = current_hunk.take() {
                    annotate_inline_highlights(&mut h.lines);
                    hunks.push(h);
                }
                let (o, n) = parse_hunk_start(raw_line);
                old_ln = o;
                new_ln = n;
                current_hunk = Some(DiffHunk {
                    header: raw_line.to_string(),
                    old_start: o,
                    new_start: n,
                    lines: Vec::new(),
                });
                continue;
            }

            let Some(hunk) = current_hunk.as_mut() else {
                continue;
            };

            if !force_full && rendered_lines >= MAX_DEFAULT_DIFF_LINES {
                truncated = true;
                break;
            }

            if let Some(rest) = raw_line.strip_prefix('+') {
                additions += 1;
                hunk.lines.push(DiffLine {
                    id: next_id,
                    kind: DiffLineKind::Add,
                    old_lineno: None,
                    new_lineno: Some(new_ln),
                    text: rest.to_string(),
                    highlight: None,
                });
                next_id += 1;
                new_ln += 1;
                rendered_lines += 1;
            } else if let Some(rest) = raw_line.strip_prefix('-') {
                deletions += 1;
                hunk.lines.push(DiffLine {
                    id: next_id,
                    kind: DiffLineKind::Delete,
                    old_lineno: Some(old_ln),
                    new_lineno: None,
                    text: rest.to_string(),
                    highlight: None,
                });
                next_id += 1;
                old_ln += 1;
                rendered_lines += 1;
            } else if let Some(rest) = raw_line.strip_prefix(' ') {
                hunk.lines.push(DiffLine {
                    id: next_id,
                    kind: DiffLineKind::Context,
                    old_lineno: Some(old_ln),
                    new_lineno: Some(new_ln),
                    text: rest.to_string(),
                    highlight: None,
                });
                next_id += 1;
                old_ln += 1;
                new_ln += 1;
                rendered_lines += 1;
            } else if raw_line.starts_with("\\ No newline") {
                hunk.lines.push(DiffLine {
                    id: next_id,
                    kind: DiffLineKind::NoNewline,
                    old_lineno: None,
                    new_lineno: None,
                    text: raw_line.to_string(),
                    highlight: None,
                });
                next_id += 1;
            }
        }

        if let Some(mut h) = current_hunk.take() {
            annotate_inline_highlights(&mut h.lines);
            hunks.push(h);
        }

        let notice = if truncated {
            Some("Diff truncated for low memory usage. Click \"Show full diff\" to render all lines.".into())
        } else if hunks.is_empty() {
            Some("No textual changes in this file (mode change or empty file).".into())
        } else {
            None
        };

        Self {
            path,
            is_binary: false,
            is_truncated: truncated,
            additions,
            deletions,
            hunks,
            image_diff: None,
            notice,
        }
    }

    pub fn changeable_line_ids(&self) -> Vec<usize> {
        self.hunks
            .iter()
            .flat_map(|h| h.lines.iter())
            .filter(|l| matches!(l.kind, DiffLineKind::Add | DiffLineKind::Delete))
            .map(|l| l.id)
            .collect()
    }

    pub fn to_split_rows(&self) -> Vec<SplitRow> {
        let mut rows = Vec::new();
        for hunk in &self.hunks {
            rows.push(SplitRow {
                left: None,
                right: None,
                is_hunk_header: true,
                hunk_header: Some(hunk.header.clone()),
            });

            let mut i = 0;
            while i < hunk.lines.len() {
                match hunk.lines[i].kind {
                    DiffLineKind::Context | DiffLineKind::NoNewline => {
                        let line = hunk.lines[i].clone();
                        rows.push(SplitRow {
                            left: Some(line.clone()),
                            right: Some(line),
                            is_hunk_header: false,
                            hunk_header: None,
                        });
                        i += 1;
                    }
                    DiffLineKind::Delete => {
                        let del_start = i;
                        while i < hunk.lines.len() && hunk.lines[i].kind == DiffLineKind::Delete {
                            i += 1;
                        }
                        let add_start = i;
                        while i < hunk.lines.len() && hunk.lines[i].kind == DiffLineKind::Add {
                            i += 1;
                        }
                        let del_slice = &hunk.lines[del_start..add_start];
                        let add_slice = &hunk.lines[add_start..i];
                        let max_len = del_slice.len().max(add_slice.len());
                        for k in 0..max_len {
                            rows.push(SplitRow {
                                left: del_slice.get(k).cloned(),
                                right: add_slice.get(k).cloned(),
                                is_hunk_header: false,
                                hunk_header: None,
                            });
                        }
                    }
                    DiffLineKind::Add => {
                        rows.push(SplitRow {
                            left: None,
                            right: Some(hunk.lines[i].clone()),
                            is_hunk_header: false,
                            hunk_header: None,
                        });
                        i += 1;
                    }
                }
            }
        }
        rows
    }
}

// Build a valid unified diff patch containing only non-excluded +/- lines for git apply --cached.
pub fn build_partial_patch(
    diff: &ParsedDiff,
    excluded_line_ids: &HashSet<usize>,
) -> Option<String> {
    if diff.is_binary || diff.hunks.is_empty() {
        return None;
    }

    let mut out = format!(
        "diff --git a/{p} b/{p}\n--- a/{p}\n+++ b/{p}\n",
        p = diff.path
    );
    let mut cumulative_delta: i64 = 0;
    let mut included_hunks = 0usize;

    for hunk in &diff.hunks {
        let mut body = Vec::new();
        let mut old_count = 0u32;
        let mut new_count = 0u32;
        let mut has_selected_change = false;

        for line in &hunk.lines {
            match line.kind {
                DiffLineKind::Context => {
                    body.push(format!(" {}", line.text));
                    old_count += 1;
                    new_count += 1;
                }
                DiffLineKind::Add => {
                    if !excluded_line_ids.contains(&line.id) {
                        body.push(format!("+{}", line.text));
                        new_count += 1;
                        has_selected_change = true;
                    }
                }
                DiffLineKind::Delete => {
                    if !excluded_line_ids.contains(&line.id) {
                        body.push(format!("-{}", line.text));
                        old_count += 1;
                        has_selected_change = true;
                    } else {
                        // Unselected deletion stays present in the patched result as context.
                        body.push(format!(" {}", line.text));
                        old_count += 1;
                        new_count += 1;
                    }
                }
                DiffLineKind::NoNewline => {
                    body.push(line.text.clone());
                }
            }
        }

        if !has_selected_change {
            continue;
        }

        let new_start = (hunk.old_start as i64 + cumulative_delta).max(1) as u32;
        out.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            hunk.old_start, old_count, new_start, new_count
        ));
        for b in body {
            out.push_str(&b);
            out.push('\n');
        }
        cumulative_delta += new_count as i64 - old_count as i64;
        included_hunks += 1;
    }

    if included_hunks == 0 { None } else { Some(out) }
}

pub fn scan_text_for_secrets(path: &str, text: &str) -> Vec<SecretHit> {
    let mut hits = Vec::new();
    let patterns: &[(&str, &str)] = &[
        ("ghp_", "GitHub Classic PAT"),
        ("github_pat_", "GitHub Fine-Grained PAT"),
        ("gho_", "GitHub OAuth Token"),
        ("AKIA", "AWS Access Key ID"),
        ("-----BEGIN OPENSSH PRIVATE KEY-----", "SSH Private Key"),
        ("-----BEGIN RSA PRIVATE KEY-----", "RSA Private Key"),
        ("-----BEGIN EC PRIVATE KEY-----", "EC Private Key"),
        ("sk-live-", "Live API Secret Key"),
        ("xoxb-", "Slack Bot Token"),
    ];

    for line in text.lines() {
        let added = line.strip_prefix('+').unwrap_or(line);
        if added.starts_with("+++ ") {
            continue;
        }
        for &(pat, kind) in patterns {
            if let Some(pos) = added.find(pat) {
                let tail = &added[pos..];
                // Require realistic token length for short prefixes to avoid false positives.
                let token_len = tail
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' '))
                    .count();
                if pat.len() <= 5 && token_len < 16 {
                    continue;
                }
                let masked = format!("{}***", &pat[..pat.len().min(8)]);
                hits.push(SecretHit {
                    path: path.to_string(),
                    kind: kind.to_string(),
                    preview: masked,
                });
                break;
            }
        }
    }
    hits
}

pub fn suggest_commit_summary(changes: &[FileChange]) -> String {
    if changes.is_empty() {
        return String::new();
    }
    if changes.len() == 1 {
        let c = &changes[0];
        let verb = match c.status {
            FileStatus::Added | FileStatus::Untracked => "Add",
            FileStatus::Deleted => "Remove",
            FileStatus::Renamed => "Rename",
            _ => "Update",
        };
        return format!("{verb} {}", c.file_name());
    }
    let all_added = changes
        .iter()
        .all(|c| matches!(c.status, FileStatus::Added | FileStatus::Untracked));
    let all_deleted = changes.iter().all(|c| c.status == FileStatus::Deleted);
    let verb = if all_added {
        "Add"
    } else if all_deleted {
        "Remove"
    } else {
        "Update"
    };
    let common_dir = changes
        .first()
        .and_then(|c| c.parent_dir())
        .filter(|dir| changes.iter().all(|c| c.parent_dir() == Some(*dir)));
    if let Some(dir) = common_dir {
        format!("{verb} {} files in {dir}", changes.len())
    } else {
        format!("{verb} {} files", changes.len())
    }
}

fn parse_hunk_start(header: &str) -> (u32, u32) {
    let mut old_start = 1u32;
    let mut new_start = 1u32;
    for part in header.split_whitespace() {
        if let Some(rest) = part.strip_prefix('-')
            && let Some(num) = rest.split(',').next()
            && let Ok(v) = num.parse::<u32>()
        {
            old_start = v;
        } else if let Some(rest) = part.strip_prefix('+')
            && let Some(num) = rest.split(',').next()
            && let Ok(v) = num.parse::<u32>()
        {
            new_start = v;
        }
    }
    (old_start, new_start)
}

fn annotate_inline_highlights(lines: &mut [DiffLine]) {
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind != DiffLineKind::Delete {
            i += 1;
            continue;
        }
        let del_start = i;
        while i < lines.len() && lines[i].kind == DiffLineKind::Delete {
            i += 1;
        }
        let add_start = i;
        while i < lines.len() && lines[i].kind == DiffLineKind::Add {
            i += 1;
        }
        let pair_count = (add_start - del_start).min(i - add_start);
        for k in 0..pair_count {
            let (del_hl, add_hl) =
                compute_inline_diff(&lines[del_start + k].text, &lines[add_start + k].text);
            lines[del_start + k].highlight = del_hl;
            lines[add_start + k].highlight = add_hl;
        }
    }
}

fn compute_inline_diff(a: &str, b: &str) -> (Option<InlineRange>, Option<InlineRange>) {
    if a == b || a.is_empty() || b.is_empty() {
        return (None, None);
    }
    let a_chars: Vec<(usize, char)> = a.char_indices().collect();
    let b_chars: Vec<(usize, char)> = b.char_indices().collect();

    let mut prefix = 0usize;
    while prefix < a_chars.len()
        && prefix < b_chars.len()
        && a_chars[prefix].1 == b_chars[prefix].1
    {
        prefix += 1;
    }

    let mut suffix = 0usize;
    while suffix < (a_chars.len() - prefix)
        && suffix < (b_chars.len() - prefix)
        && a_chars[a_chars.len() - 1 - suffix].1 == b_chars[b_chars.len() - 1 - suffix].1
    {
        suffix += 1;
    }

    if prefix == 0 && suffix == 0 {
        return (None, None);
    }

    let range_for = |s: &str, chars: &[(usize, char)]| -> Option<InlineRange> {
        let end_idx = chars.len() - suffix;
        if prefix >= end_idx {
            return None;
        }
        let start_byte = chars[prefix].0;
        let end_byte = if end_idx < chars.len() {
            chars[end_idx].0
        } else {
            s.len()
        };
        Some(InlineRange {
            start: start_byte,
            end: end_byte,
        })
    };

    (range_for(a, &a_chars), range_for(b, &b_chars))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_unified_diff_and_inline_highlight() {
        let raw = "\
diff --git a/src/lib.rs b/src/lib.rs
index 1111111..2222222 100644
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -10,4 +10,5 @@ fn demo() {
 let a = 1;
-let b = 2;
+let b = 20;
-let x = 2;
+let x = 30;
+let c = 3;
";
        let diff = ParsedDiff::parse_unified("src/lib.rs".into(), raw, false);
        assert_eq!(diff.additions, 3);
        assert_eq!(diff.deletions, 2);
        assert_eq!(diff.hunks.len(), 1);
        let del_ins = &diff.hunks[0].lines[1];
        let add_ins = &diff.hunks[0].lines[2];
        assert_eq!(del_ins.highlight, None);
        assert_eq!(add_ins.highlight, Some(InlineRange { start: 9, end: 10 }));

        let del_rep = &diff.hunks[0].lines[3];
        let add_rep = &diff.hunks[0].lines[4];
        assert_eq!(del_rep.highlight, Some(InlineRange { start: 8, end: 9 }));
        assert_eq!(add_rep.highlight, Some(InlineRange { start: 8, end: 10 }));

        let split = diff.to_split_rows();
        assert_eq!(split.len(), 5);
        assert!(split[0].is_hunk_header);
    }

    #[test]
    fn builds_partial_patch_skipping_excluded_lines() {
        let raw = "\
diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1,3 +1,4 @@
 line1
-old2
+new2
+extra3
 line3
";
        let diff = ParsedDiff::parse_unified("a.txt".into(), raw, false);
        // Exclude `extra3` (line id 3) and keep `-old2`/`+new2`.
        let mut excluded = HashSet::new();
        excluded.insert(diff.hunks[0].lines[3].id);
        let patch = build_partial_patch(&diff, &excluded).unwrap();
        assert!(patch.contains("@@ -1,3 +1,3 @@"));
        assert!(patch.contains("-old2\n+new2\n"));
        assert!(!patch.contains("+extra3"));
    }

    #[test]
    fn detects_binary_patch_and_secret_pattern() {
        let raw = "diff --git a/icon.png b/icon.png\nBinary files a/icon.png and b/icon.png differ\n";
        let diff = ParsedDiff::parse_unified("icon.png".into(), raw, false);
        assert!(diff.is_binary);

        let fake_tok = format!("+const k = \"{}{}\";", "ghp_", "0123456789abcdef0123456789");
        let hits = scan_text_for_secrets("config.ts", &fake_tok);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, "GitHub Classic PAT");
    }
}
