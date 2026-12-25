use std::ffi::OsString;
use std::io::BufRead;
use std::path::Path;
use std::process::{Child, Command, Stdio};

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
}
