use std::process::{Command, Stdio};

use crate::error::AppError;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// How to CreateProcess the terminal. `DETACHED_PROCESS` and `CREATE_NEW_CONSOLE` are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnKind {
    /// GUI host such as `wt.exe`.
    GuiDetached,
    /// Console host (`powershell.exe`, `cmd.exe`, unknown preferred).
    NewConsole,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub kind: SpawnKind,
}

pub fn spawn_kind_for_program(program: &str) -> SpawnKind {
    let name = std::path::Path::new(program)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(program);
    let stem = name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name);
    if stem.eq_ignore_ascii_case("wt") {
        SpawnKind::GuiDetached
    } else {
        SpawnKind::NewConsole
    }
}

pub fn creation_flags(kind: SpawnKind) -> u32 {
    match kind {
        SpawnKind::GuiDetached => DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP,
        SpawnKind::NewConsole => CREATE_NEW_CONSOLE | CREATE_NEW_PROCESS_GROUP,
    }
}

fn spec(program: impl Into<String>, args: Vec<String>, path: &str) -> LaunchSpec {
    let program = program.into();
    let kind = spawn_kind_for_program(&program);
    LaunchSpec {
        program,
        args,
        cwd: Some(path.to_string()),
        kind,
    }
}

/// Split on ASCII whitespace only; no quotes or shell expansion.
pub fn split_command_line(cmd: &str) -> Vec<String> {
    cmd.split_whitespace().map(str::to_string).collect()
}

fn powershell_spec(path: &str) -> LaunchSpec {
    let quoted = path.replace('\'', "''");
    spec(
        "powershell.exe",
        vec![
            "-NoExit".into(),
            "-Command".into(),
            format!("Set-Location -LiteralPath '{quoted}'"),
        ],
        path,
    )
}

fn cmd_spec(path: &str) -> LaunchSpec {
    let escaped = path.replace('"', "\"\"");
    spec(
        "cmd.exe",
        vec!["/K".into(), format!("cd /d \"{escaped}\"")],
        path,
    )
}

fn wt_spec(path: &str) -> LaunchSpec {
    spec("wt.exe", vec!["-d".into(), path.to_string()], path)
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
    Ok(spec(program, tokens, path))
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
    match spec.kind {
        SpawnKind::GuiDetached => {
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
        }
        SpawnKind::NewConsole => {
            // Leave stdio inherited so CREATE_NEW_CONSOLE can attach a visible console.
        }
    }
    cmd.creation_flags(creation_flags(spec.kind));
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
        assert_eq!(spec.kind, SpawnKind::GuiDetached);
        let flags = creation_flags(spec.kind);
        assert_eq!(flags, DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        assert_eq!(flags & CREATE_NEW_CONSOLE, 0);
    }

    #[test]
    fn falls_back_to_powershell_when_wt_absent() {
        let spec = select_launch("", PATH, lookup(&["powershell.exe"])).unwrap();
        assert_eq!(spec.program, "powershell.exe");
        assert_eq!(spec.kind, SpawnKind::NewConsole);
        let flags = creation_flags(spec.kind);
        assert_eq!(flags, CREATE_NEW_CONSOLE | CREATE_NEW_PROCESS_GROUP);
        assert_eq!(flags & DETACHED_PROCESS, 0);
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
        assert_eq!(spec.kind, SpawnKind::NewConsole);
        assert_eq!(
            creation_flags(spec.kind),
            CREATE_NEW_CONSOLE | CREATE_NEW_PROCESS_GROUP
        );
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
        assert_eq!(spec.kind, SpawnKind::GuiDetached);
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
        assert_eq!(spec.kind, SpawnKind::NewConsole);
        assert_eq!(
            creation_flags(spec.kind) & DETACHED_PROCESS,
            0,
            "console hosts must not use DETACHED_PROCESS"
        );
    }

    #[test]
    fn spawn_kind_wt_is_gui_even_with_path() {
        assert_eq!(
            spawn_kind_for_program(r"C:\Program Files\WindowsApps\wt.exe"),
            SpawnKind::GuiDetached
        );
        assert_eq!(
            spawn_kind_for_program("powershell.exe"),
            SpawnKind::NewConsole
        );
        assert_eq!(spawn_kind_for_program("cmd"), SpawnKind::NewConsole);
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
