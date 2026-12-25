use std::ffi::OsString;
use std::io::BufRead;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use crate::error::AppError;
use crate::models::{GitStatus, RepoUpdate, UpdateOutcome};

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

pub fn stderr_or(s: &str, max_chars: usize, fallback: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        return fallback.to_string();
    }
    let count = t.chars().count();
    if count <= max_chars {
        return t.to_string();
    }
    t.chars().skip(count - max_chars).collect()
}

pub fn stderr_tail(s: &str, max_chars: usize) -> String {
    stderr_or(s, max_chars, "git clone failed")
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

struct Porcelain {
    dirty: bool,
    ahead: u32,
    behind: u32,
}

fn parse_porcelain_details(output: &str) -> Porcelain {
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
    Porcelain {
        dirty,
        ahead,
        behind,
    }
}

/// Map `git status --porcelain=v1 -b` stdout to a badge.
///
/// Empty porcelain (no file lines) → clean, unless the branch header has
/// `[ahead N]` / `[behind M]`. Any file status line → dirty (wins over ahead/behind).
/// If both ahead and behind with a clean tree, ahead wins.
pub fn parse_porcelain(output: &str) -> GitStatus {
    git_status_from(parse_porcelain_details(output))
}

fn git_status_from(p: Porcelain) -> GitStatus {
    if p.dirty {
        GitStatus::Dirty
    } else if p.ahead > 0 {
        GitStatus::Ahead
    } else if p.behind > 0 {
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

pub fn fetch_args() -> Vec<OsString> {
    vec![
        OsString::from("fetch"),
        OsString::from("--prune"),
        OsString::from("--progress"),
    ]
}

pub fn merge_ff_args() -> Vec<OsString> {
    vec![
        OsString::from("merge"),
        OsString::from("--ff-only"),
        OsString::from("@{u}"),
    ]
}

fn run_git(path: &Path, args: &[OsString]) -> std::io::Result<std::process::Output> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(path).args(args);
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.output()
}

fn git_ok(path: &Path, args: &[OsString], fail_code: &str, fallback: &str) -> Result<String, AppError> {
    let out = run_git(path, args).map_err(|e| AppError::new("IO", e.to_string()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(AppError::new(fail_code, stderr_or(&err, 2000, fallback)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn parse_name_only(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|s| s.to_string())
        .collect()
}

/// Fetch remote objects, then fast-forward the current branch if it is behind.
///
/// Downloads only new git objects (`git fetch`). Working-tree files change only
/// for commits that arrived (`git merge --ff-only @{u}`). Local edits abort the
/// merge; diverged branches are not rewritten.
pub fn update_at(path: &Path) -> Result<RepoUpdate, AppError> {
    if !path.join(".git").exists() {
        return Err(AppError::new(
            "not_a_repo",
            format!("Not a git repository: {}", path.display()),
        ));
    }
    git_ok(path, &fetch_args(), "update_failed", "git fetch failed")?;
    let porcelain_out = run_porcelain(path).map_err(|e| AppError::new("IO", e.to_string()))?;
    if !porcelain_out.status.success() {
        let err = String::from_utf8_lossy(&porcelain_out.stderr);
        return Err(AppError::new(
            "update_failed",
            stderr_or(&err, 2000, "git status failed"),
        ));
    }
    let details = parse_porcelain_details(&String::from_utf8_lossy(&porcelain_out.stdout));
    if details.behind == 0 {
        return Ok(RepoUpdate {
            outcome: UpdateOutcome::UpToDate,
            behind: 0,
            files: Vec::new(),
            status: git_status_from(details),
        });
    }
    if details.dirty {
        return Err(AppError::new(
            "dirty",
            format!(
                "Remote has {} new commit(s), but this repo has local changes. Commit or stash them first.",
                details.behind
            ),
        ));
    }
    if details.ahead > 0 {
        return Err(AppError::new(
            "diverged",
            "Local branch and remote have diverged. Fast-forward update is not possible.",
        ));
    }
    let files = parse_name_only(&git_ok(
        path,
        &[
            OsString::from("diff"),
            OsString::from("--name-only"),
            OsString::from("HEAD"),
            OsString::from("@{u}"),
        ],
        "update_failed",
        "git diff failed",
    )?);
    git_ok(path, &merge_ff_args(), "update_failed", "git merge failed")?;
    Ok(RepoUpdate {
        outcome: UpdateOutcome::Updated,
        behind: details.behind,
        files,
        status: status_at(path),
    })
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

    #[test]
    fn fetch_args_prune_and_progress() {
        let as_str: Vec<String> = fetch_args()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(as_str, ["fetch", "--prune", "--progress"]);
    }

    #[test]
    fn merge_ff_args_only_fast_forward_upstream() {
        let as_str: Vec<String> = merge_ff_args()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(as_str, ["merge", "--ff-only", "@{u}"]);
    }

    #[test]
    fn parse_name_only_skips_blank_lines() {
        assert_eq!(
            parse_name_only("src/lib.rs\n\nREADME.md\r\n"),
            ["src/lib.rs", "README.md"]
        );
    }

    #[test]
    fn stderr_or_empty_uses_fallback() {
        assert_eq!(stderr_or("  \n", 100, "git fetch failed"), "git fetch failed");
    }

    fn unique_temp_dir(prefix: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "{prefix}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git_cmd(cwd: &Path, args: &[&str]) -> std::process::Output {
        let mut cmd = Command::new("git");
        cmd.current_dir(cwd).args(args);
        cmd.stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.output().expect("git")
    }

    fn git_ok_test(cwd: &Path, args: &[&str]) {
        let out = git_cmd(cwd, args);
        assert!(
            out.status.success(),
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn git_available() -> bool {
        Command::new("git")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    #[test]
    fn update_at_fetches_and_fast_forwards_only_changed_files() {
        if !git_available() {
            return;
        }
        let root = unique_temp_dir("repoorganizer-git-update");
        let bare = root.join("origin.git");
        let src = root.join("src");
        let dest = root.join("dest");
        std::fs::create_dir_all(&bare).unwrap();
        git_ok_test(&bare, &["init", "--bare", "--initial-branch=main"]);
        git_ok_test(&root, &["clone", bare.to_str().unwrap(), src.to_str().unwrap()]);
        git_ok_test(&src, &["config", "user.email", "test@example.com"]);
        git_ok_test(&src, &["config", "user.name", "Test"]);
        std::fs::write(src.join("keep.txt"), "same\n").unwrap();
        std::fs::write(src.join("changing.txt"), "v1\n").unwrap();
        git_ok_test(&src, &["add", "."]);
        git_ok_test(&src, &["commit", "-m", "initial"]);
        git_ok_test(&src, &["push", "-u", "origin", "main"]);
        git_ok_test(&root, &["clone", bare.to_str().unwrap(), dest.to_str().unwrap()]);

        let first = update_at(&dest).unwrap();
        assert_eq!(first.outcome, UpdateOutcome::UpToDate);
        assert!(first.files.is_empty());

        std::fs::write(src.join("changing.txt"), "v2\n").unwrap();
        std::fs::write(src.join("new.txt"), "added\n").unwrap();
        git_ok_test(&src, &["add", "."]);
        git_ok_test(&src, &["commit", "-m", "update"]);
        git_ok_test(&src, &["push"]);

        let second = update_at(&dest).unwrap();
        assert_eq!(second.outcome, UpdateOutcome::Updated);
        assert_eq!(second.behind, 1);
        let mut files = second.files.clone();
        files.sort();
        assert_eq!(files, ["changing.txt", "new.txt"]);
        assert_eq!(
            std::fs::read_to_string(dest.join("changing.txt"))
                .unwrap()
                .replace("\r\n", "\n"),
            "v2\n"
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("keep.txt"))
                .unwrap()
                .replace("\r\n", "\n"),
            "same\n"
        );

        std::fs::write(dest.join("local.txt"), "dirty\n").unwrap();
        std::fs::write(src.join("changing.txt"), "v3\n").unwrap();
        git_ok_test(&src, &["add", "."]);
        git_ok_test(&src, &["commit", "-m", "again"]);
        git_ok_test(&src, &["push"]);
        let err = update_at(&dest).unwrap_err();
        assert_eq!(err.code, "dirty");
    }
}
