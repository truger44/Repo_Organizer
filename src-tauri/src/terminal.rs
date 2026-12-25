use std::process::{Command, Stdio};

use crate::error::AppError;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
}

/// Split on ASCII whitespace only; no quotes or shell expansion.
pub fn split_command_line(cmd: &str) -> Vec<String> {
    cmd.split_whitespace().map(str::to_string).collect()
}

fn powershell_spec(path: &str) -> LaunchSpec {
    let quoted = path.replace('\'', "''");
    LaunchSpec {
        program: "powershell.exe".into(),
        args: vec![
            "-NoExit".into(),
            "-Command".into(),
            format!("Set-Location -LiteralPath '{quoted}'"),
        ],
        cwd: Some(path.to_string()),
    }
}

fn cmd_spec(path: &str) -> LaunchSpec {
    let escaped = path.replace('"', "\"\"");
    LaunchSpec {
        program: "cmd.exe".into(),
        args: vec!["/K".into(), format!("cd /d \"{escaped}\"")],
        cwd: Some(path.to_string()),
    }
}

fn wt_spec(path: &str) -> LaunchSpec {
    LaunchSpec {
        program: "wt.exe".into(),
        args: vec!["-d".into(), path.to_string()],
        cwd: Some(path.to_string()),
    }
}

fn parse_preferred(cmd: &str, path: &str) -> Result<LaunchSpec, AppError> {
    let mut tokens = split_command_line(cmd);
    if tokens.is_empty() {
        return Err(AppError::new(
            "INVALID_TERMINAL",
            "preferred_terminal is empty",
        ));
    }
    let has_path = tokens.iter().any(|t| t.contains("{path}"));
    for t in &mut tokens {
        *t = t.replace("{path}", path);
    }
    if !has_path {
        tokens.push("-d".into());
        tokens.push(path.to_string());
    }
    let program = tokens.remove(0);
    if program.is_empty() {
        return Err(AppError::new(
            "INVALID_TERMINAL",
            "preferred_terminal has no program",
        ));
    }
    Ok(LaunchSpec {
        program,
        args: tokens,
        cwd: Some(path.to_string()),
    })
}

fn lookup_any(on_path: &impl Fn(&str) -> bool, names: &[&str]) -> bool {
    names.iter().copied().any(on_path)
}

/// Choose the process to spawn. `on_path` is typically [`program_on_path`].
pub fn select_launch(
    preferred: &str,
    path: &str,
    on_path: impl Fn(&str) -> bool,
) -> Result<LaunchSpec, AppError> {
    let preferred = preferred.trim();
    if !preferred.is_empty() {
        return parse_preferred(preferred, path);
    }
    if lookup_any(&on_path, &["wt", "wt.exe"]) {
        return Ok(wt_spec(path));
    }
    if lookup_any(&on_path, &["powershell", "powershell.exe"]) {
        return Ok(powershell_spec(path));
    }
    Ok(cmd_spec(path))
}

/// `where` probe for Windows (`CREATE_NO_WINDOW`). Other OS: `which`.
pub fn program_on_path(name: &str) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("where");
        cmd.arg(name)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        cmd.status().map(|s| s.success()).unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("which");
        cmd.arg(name)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.status().map(|s| s.success()).unwrap_or(false)
    }
}

#[cfg(windows)]
pub fn spawn_detached(spec: &LaunchSpec) -> Result<(), AppError> {
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args);
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    cmd.spawn()?;
    Ok(())
}

#[cfg(not(windows))]
pub fn spawn_detached(_spec: &LaunchSpec) -> Result<(), AppError> {
    Err(AppError::new(
        "UNSUPPORTED",
        "Opening a terminal is only implemented on Windows",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = r"C:\ws\Uncategorized\Hello-World";

    fn lookup<'a>(names: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
        move |n: &str| names.iter().any(|x| x.eq_ignore_ascii_case(n))
    }

    #[test]
    fn prefers_wt_when_where_finds_it() {
        let spec = select_launch("", PATH, lookup(&["wt"])).unwrap();
        assert_eq!(spec.program, "wt.exe");
        assert_eq!(spec.args, vec!["-d", PATH]);
        assert_eq!(spec.cwd.as_deref(), Some(PATH));
    }

    #[test]
    fn falls_back_to_powershell_when_wt_absent() {
        let spec = select_launch("", PATH, lookup(&["powershell.exe"])).unwrap();
        assert_eq!(spec.program, "powershell.exe");
        assert_eq!(spec.args[0], "-NoExit");
        assert_eq!(spec.args[1], "-Command");
        assert!(
            spec.args[2].contains("Set-Location -LiteralPath"),
            "{}",
            spec.args[2]
        );
        assert!(spec.args[2].contains(PATH), "{}", spec.args[2]);
    }

    #[test]
    fn falls_back_to_cmd_when_wt_and_powershell_absent() {
        let spec = select_launch("", PATH, lookup(&[])).unwrap();
        assert_eq!(spec.program, "cmd.exe");
        assert_eq!(spec.args[0], "/K");
        assert!(spec.args[1].contains("cd /d"), "{}", spec.args[1]);
        assert!(spec.args[1].contains(PATH), "{}", spec.args[1]);
    }

    #[test]
    fn preferred_replaces_path_token() {
        let spec = select_launch("wt.exe -d {path}", PATH, lookup(&[])).unwrap();
        assert_eq!(spec.program, "wt.exe");
        assert_eq!(spec.args, vec!["-d", PATH]);
        assert_eq!(spec.cwd.as_deref(), Some(PATH));
    }

    #[test]
    fn preferred_without_path_token_adds_dash_d() {
        let spec = select_launch("wt.exe", PATH, lookup(&["wt"])).unwrap();
        assert_eq!(spec.program, "wt.exe");
        assert_eq!(spec.args, vec!["-d", PATH]);
    }

    #[test]
    fn preferred_wins_over_path_lookup() {
        let spec = select_launch("custom-term {path}", PATH, lookup(&["wt"])).unwrap();
        assert_eq!(spec.program, "custom-term");
        assert_eq!(spec.args, vec![PATH]);
    }

    #[test]
    fn whitespace_only_preferred_uses_auto() {
        let spec = select_launch("   ", PATH, lookup(&["wt"])).unwrap();
        assert_eq!(spec.program, "wt.exe");
    }

    #[test]
    fn split_is_whitespace_only_no_shell() {
        let parts = split_command_line(r#"wt.exe -d {path}"#);
        assert_eq!(parts, vec!["wt.exe", "-d", "{path}"]);
    }
}
