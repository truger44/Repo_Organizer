use std::ffi::OsString;
use std::io::BufRead;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use crate::models::GitStatus;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `git clone --progress --single-branch <url> <dest>`
pub fn clone_args(url: &str, dest: &Path) -> Vec<OsString> {
    vec![
        OsString::from("clone"),
        OsString::from("--progress"),
        OsString::from("--single-branch"),
        OsString::from(url),
        dest.as_os_str().to_os_string(),
    ]
}

pub fn spawn_clone(url: &str, dest: &Path) -> std::io::Result<Child> {
    let mut cmd = Command::new("git");
    cmd.args(clone_args(url, dest));
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::null());
    cmd.stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
}

/// Read one git-progress line. `--progress` updates often use `\r` rather than `\n`.
pub fn read_git_progress_line<R: BufRead>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> std::io::Result<Option<String>> {
    loop {
        buf.clear();
        let mut saw_eof = false;
        loop {
            let avail = reader.fill_buf()?;
            if avail.is_empty() {
                saw_eof = true;
                break;
            }
            if let Some(i) = avail.iter().position(|&b| b == b'\n' || b == b'\r') {
                buf.extend_from_slice(&avail[..i]);
                let sep = avail[i];
                let mut eat = i + 1;
                if sep == b'\r' && i + 1 < avail.len() && avail[i + 1] == b'\n' {
                    eat = i + 2;
                }
                reader.consume(eat);
                break;
            }
            let n = avail.len();
            buf.extend_from_slice(avail);
            reader.consume(n);
        }
        if buf.is_empty() {
            if saw_eof {
                return Ok(None);
            }
            continue;
        }
        return Ok(Some(String::from_utf8_lossy(buf).into_owned()));
    }
}

pub fn stderr_tail(s: &str, max_chars: usize) -> String {
    let t = s.trim();
    if t.is_empty() {
        return "git clone failed".to_string();
    }
    let count = t.chars().count();
    if count <= max_chars {
        return t.to_string();
    }
    t.chars().skip(count - max_chars).collect()
}

fn parse_ahead_behind(header: &str) -> (u32, u32) {
    let Some(start) = header.rfind('[') else {
        return (0, 0);
    };
    let inside = header[start + 1..].trim_end_matches(']');
    let mut ahead = 0u32;
    let mut behind = 0u32;
    for part in inside.split(',') {
        let p = part.trim();
        if let Some(n) = p.strip_prefix("ahead ") {
            ahead = n.trim().parse().unwrap_or(0);
        } else if let Some(n) = p.strip_prefix("behind ") {
            behind = n.trim().parse().unwrap_or(0);
        }
    }
    (ahead, behind)
}

/// Map `git status --porcelain=v1 -b` stdout to a badge.
///
/// Empty porcelain (no file lines) → clean, unless the branch header has
/// `[ahead N]` / `[behind M]`. Any file status line → dirty (wins over ahead/behind).
/// If both ahead and behind with a clean tree, ahead wins.
pub fn parse_porcelain(output: &str) -> GitStatus {
    let mut dirty = false;
    let mut ahead = 0u32;
    let mut behind = 0u32;
    for line in output.lines() {
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("## ") {
            let (a, b) = parse_ahead_behind(rest);
            ahead = a;
            behind = b;
        } else {
            dirty = true;
        }
    }
    if dirty {
        GitStatus::Dirty
    } else if ahead > 0 {
        GitStatus::Ahead
    } else if behind > 0 {
        GitStatus::Behind
    } else {
        GitStatus::Clean
    }
}

fn run_porcelain(path: &Path) -> std::io::Result<std::process::Output> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(path)
        .args(["status", "--porcelain=v1", "-b"]);
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.output()
}

/// Cheap working-tree badge. Missing `.git` or a failed git invocation → unknown.
pub fn status_at(path: &Path) -> GitStatus {
    if !path.join(".git").exists() {
        return GitStatus::Unknown;
    }
    match run_porcelain(path) {
        Ok(out) if out.status.success() => parse_porcelain(&String::from_utf8_lossy(&out.stdout)),
        _ => GitStatus::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::path::Path;

    #[test]
    fn clone_args_includes_single_branch_and_progress() {
        let dest = Path::new("C:\\ws\\Uncategorized\\Hello-World");
        let args = clone_args("https://github.com/octocat/Hello-World.git", dest);
        let as_str: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            as_str,
            [
                "clone",
                "--progress",
                "--single-branch",
                "https://github.com/octocat/Hello-World.git",
                "C:\\ws\\Uncategorized\\Hello-World",
            ]
        );
    }

    #[test]
    fn read_git_progress_line_splits_cr_and_lf() {
        let mut r = Cursor::new(b"a\rb\r\nc\n");
        let mut buf = Vec::new();
        assert_eq!(
            read_git_progress_line(&mut r, &mut buf).unwrap().as_deref(),
            Some("a")
        );
        assert_eq!(
            read_git_progress_line(&mut r, &mut buf).unwrap().as_deref(),
            Some("b")
        );
        assert_eq!(
            read_git_progress_line(&mut r, &mut buf).unwrap().as_deref(),
            Some("c")
        );
        assert_eq!(read_git_progress_line(&mut r, &mut buf).unwrap(), None);
    }

    #[test]
    fn stderr_tail_empty_has_fallback() {
        assert_eq!(stderr_tail("  \n", 100), "git clone failed");
    }

    #[test]
    fn porcelain_branch_only_is_clean() {
        assert_eq!(parse_porcelain("## main...origin/main\n"), GitStatus::Clean);
    }

    #[test]
    fn porcelain_empty_is_clean() {
        assert_eq!(parse_porcelain(""), GitStatus::Clean);
    }

    #[test]
    fn porcelain_modified_is_dirty() {
        let s = "## main...origin/main\n M src/lib.rs\n";
        assert_eq!(parse_porcelain(s), GitStatus::Dirty);
    }

    #[test]
    fn porcelain_untracked_is_dirty() {
        let s = "## main...origin/main\n?? scratch.txt\n";
        assert_eq!(parse_porcelain(s), GitStatus::Dirty);
    }

    #[test]
    fn porcelain_ahead() {
        let s = "## main...origin/main [ahead 2]\n";
        assert_eq!(parse_porcelain(s), GitStatus::Ahead);
    }

    #[test]
    fn porcelain_behind() {
        let s = "## main...origin/main [behind 3]\n";
        assert_eq!(parse_porcelain(s), GitStatus::Behind);
    }

    #[test]
    fn porcelain_ahead_and_behind_is_ahead() {
        let s = "## main...origin/main [ahead 1, behind 2]\n";
        assert_eq!(parse_porcelain(s), GitStatus::Ahead);
    }

    #[test]
    fn porcelain_dirty_wins_over_ahead() {
        let s = "## main...origin/main [ahead 1]\n M file.txt\n";
        assert_eq!(parse_porcelain(s), GitStatus::Dirty);
    }

    #[test]
    fn porcelain_gone_upstream_is_clean() {
        let s = "## main...origin/main [gone]\n";
        assert_eq!(parse_porcelain(s), GitStatus::Clean);
    }

    #[test]
    fn porcelain_crlf_ahead() {
        let s = "## main...origin/main [ahead 4]\r\n";
        assert_eq!(parse_porcelain(s), GitStatus::Ahead);
    }

    #[test]
    fn status_at_missing_git_dir_is_unknown() {
        let dir = std::env::temp_dir().join(format!(
            "repoorganizer-git-unknown-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(status_at(&dir), GitStatus::Unknown);
        assert_eq!(status_at(&dir.join("no-such")), GitStatus::Unknown);
    }
}
