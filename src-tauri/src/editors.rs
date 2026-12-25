use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::models::new_id;

const CACHE_TTL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EditorSource {
    Catalog,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub source: EditorSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomEditor {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomEditorView {
    pub id: String,
    pub name: String,
    pub path: String,
    pub missing: bool,
}

#[derive(Debug, Clone)]
pub struct EnvRoots {
    pub local_app_data: PathBuf,
    pub program_files: PathBuf,
    pub program_files_x86: Option<PathBuf>,
}

pub trait ProbeFs {
    fn is_file(&self, path: &Path) -> bool;
    fn is_dir(&self, path: &Path) -> bool;
    fn read_dir_names(&self, path: &Path) -> Vec<String>;
    fn canonicalize_key(&self, path: &Path) -> String;
}

pub struct RealFs;

impl ProbeFs for RealFs {
    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn read_dir_names(&self, path: &Path) -> Vec<String> {
        std::fs::read_dir(path)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn canonicalize_key(&self, path: &Path) -> String {
        match std::fs::canonicalize(path) {
            Ok(p) => norm_path(&p),
            Err(_) => norm_path(path),
        }
    }
}

#[derive(Clone, Copy)]
enum Probe {
    /// `{LocalAppData}\Programs\{rel}`, `{ProgramFiles}\{rel}`, `{ProgramFiles(x86)}\{rel}`
    Rel(&'static str),
    /// `{root}\{folder_prefix}*\bin\{exe}` under Local Programs and Program Files\JetBrains
    JetBrains {
        folder_prefix: &'static str,
        exe: &'static str,
    },
    AndroidStudio,
    VsDevenv,
    Toolbox(&'static str),
}

struct CatalogEntry {
    id: &'static str,
    name: &'static str,
    exe_names: &'static [&'static str],
    path_reject: &'static [&'static str],
    probes: &'static [Probe],
}

macro_rules! jb_entry {
    ($id:expr, $name:expr, $exe:expr, $prefix:expr) => {
        CatalogEntry {
            id: $id,
            name: $name,
            exe_names: &[$exe],
            path_reject: &[],
            probes: &[
                Probe::JetBrains {
                    folder_prefix: $prefix,
                    exe: $exe,
                },
                Probe::Toolbox($exe),
            ],
        }
    };
}

const CATALOG: &[CatalogEntry] = &[
    CatalogEntry {
        id: "vscode",
        name: "Visual Studio Code",
        exe_names: &["Code.exe", "code.exe", "code.cmd"],
        path_reject: &[
            "\\cursor\\",
            "/cursor/",
            "\\windsurf\\",
            "\\vscodium\\",
            "\\trae\\",
        ],
        probes: &[Probe::Rel(r"Microsoft VS Code\Code.exe")],
    },
    CatalogEntry {
        id: "vscode-insiders",
        name: "VS Code Insiders",
        exe_names: &[
            "Code - Insiders.exe",
            "code-insiders.exe",
            "code-insiders.cmd",
        ],
        path_reject: &[],
        probes: &[Probe::Rel(
            r"Microsoft VS Code Insiders\Code - Insiders.exe",
        )],
    },
    CatalogEntry {
        id: "vscodium",
        name: "VSCodium",
        exe_names: &["VSCodium.exe", "codium.exe", "codium.cmd"],
        path_reject: &[],
        probes: &[Probe::Rel(r"VSCodium\VSCodium.exe")],
    },
    CatalogEntry {
        id: "cursor",
        name: "Cursor",
        exe_names: &["Cursor.exe", "cursor.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"cursor\Cursor.exe")],
    },
    CatalogEntry {
        id: "windsurf",
        name: "Windsurf",
        exe_names: &["Windsurf.exe", "windsurf.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Windsurf\Windsurf.exe")],
    },
    CatalogEntry {
        id: "trae",
        name: "Trae",
        exe_names: &["Trae.exe", "trae.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Trae\Trae.exe")],
    },
    CatalogEntry {
        id: "void",
        name: "Void",
        exe_names: &["Void.exe", "void.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Void\Void.exe")],
    },
    CatalogEntry {
        id: "pearai",
        name: "PearAI",
        exe_names: &["PearAI.exe", "pearai.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"PearAI\PearAI.exe")],
    },
    CatalogEntry {
        id: "positron",
        name: "Positron",
        exe_names: &["Positron.exe", "positron.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Positron\Positron.exe")],
    },
    CatalogEntry {
        id: "zed",
        name: "Zed",
        exe_names: &["Zed.exe", "zed.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Zed\zed.exe"), Probe::Rel(r"Zed\Zed.exe")],
    },
    jb_entry!("idea", "IntelliJ IDEA", "idea64.exe", "IntelliJ IDEA"),
    jb_entry!("rider", "Rider", "rider64.exe", "Rider"),
    jb_entry!("pycharm", "PyCharm", "pycharm64.exe", "PyCharm"),
    jb_entry!("webstorm", "WebStorm", "webstorm64.exe", "WebStorm"),
    jb_entry!("phpstorm", "PhpStorm", "phpstorm64.exe", "PhpStorm"),
    jb_entry!("clion", "CLion", "clion64.exe", "CLion"),
    jb_entry!("goland", "GoLand", "goland64.exe", "GoLand"),
    jb_entry!("rustrover", "RustRover", "rustrover64.exe", "RustRover"),
    jb_entry!("rubymine", "RubyMine", "rubymine64.exe", "RubyMine"),
    jb_entry!("datagrip", "DataGrip", "datagrip64.exe", "DataGrip"),
    CatalogEntry {
        id: "android-studio",
        name: "Android Studio",
        exe_names: &["studio64.exe"],
        path_reject: &[],
        probes: &[Probe::AndroidStudio, Probe::Toolbox("studio64.exe")],
    },
    CatalogEntry {
        id: "fleet",
        name: "Fleet",
        exe_names: &["Fleet.exe", "fleet.exe"],
        path_reject: &[],
        probes: &[
            Probe::Rel(r"Fleet\Fleet.exe"),
            Probe::JetBrains {
                folder_prefix: "Fleet",
                exe: "Fleet.exe",
            },
            Probe::Toolbox("Fleet.exe"),
        ],
    },
    CatalogEntry {
        id: "vs",
        name: "Visual Studio",
        exe_names: &["devenv.exe"],
        path_reject: &[],
        probes: &[Probe::VsDevenv],
    },
    CatalogEntry {
        id: "sublime",
        name: "Sublime Text",
        exe_names: &["subl.exe", "sublime_text.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Sublime Text\sublime_text.exe")],
    },
    CatalogEntry {
        id: "notepadpp",
        name: "Notepad++",
        exe_names: &["notepad++.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Notepad++\notepad++.exe")],
    },
    CatalogEntry {
        id: "eclipse",
        name: "Eclipse",
        exe_names: &["eclipse.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Eclipse\eclipse.exe")],
    },
    CatalogEntry {
        id: "netbeans",
        name: "NetBeans",
        exe_names: &["netbeans64.exe", "netbeans.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"NetBeans\netbeans64.exe")],
    },
    CatalogEntry {
        id: "qtcreator",
        name: "Qt Creator",
        exe_names: &["qtcreator.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Qt Creator\bin\qtcreator.exe")],
    },
    CatalogEntry {
        id: "codeblocks",
        name: "Code::Blocks",
        exe_names: &["codeblocks.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"CodeBlocks\codeblocks.exe")],
    },
    CatalogEntry {
        id: "rstudio",
        name: "RStudio",
        exe_names: &["rstudio.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"RStudio\rstudio.exe")],
    },
    CatalogEntry {
        id: "nvim-qt",
        name: "Neovim",
        exe_names: &["nvim-qt.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Neovim\bin\nvim-qt.exe")],
    },
    CatalogEntry {
        id: "gvim",
        name: "GVim",
        exe_names: &["gvim.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Vim\gvim.exe")],
    },
    CatalogEntry {
        id: "emacs",
        name: "Emacs",
        exe_names: &["runemacs.exe", "emacs.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Emacs\bin\runemacs.exe")],
    },
    CatalogEntry {
        id: "pulsar",
        name: "Pulsar",
        exe_names: &["Pulsar.exe", "pulsar.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Pulsar\Pulsar.exe")],
    },
    CatalogEntry {
        id: "lapce",
        name: "Lapce",
        exe_names: &["lapce.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Lapce\lapce.exe")],
    },
    CatalogEntry {
        id: "geany",
        name: "Geany",
        exe_names: &["geany.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"Geany\bin\geany.exe")],
    },
    CatalogEntry {
        id: "lite-xl",
        name: "Lite XL",
        exe_names: &["lite-xl.exe"],
        path_reject: &[],
        probes: &[Probe::Rel(r"lite-xl\lite-xl.exe")],
    },
];

fn norm_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn path_rejected(path: &Path, needles: &[&str]) -> bool {
    if needles.is_empty() {
        return false;
    }
    let n = norm_path(path);
    needles
        .iter()
        .any(|s| n.contains(&s.replace('/', "\\").to_lowercase()))
}

pub fn env_roots_from_env() -> EnvRoots {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Default\AppData\Local"));
    let pf = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    let pf86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);
    EnvRoots {
        local_app_data: local,
        program_files: pf,
        program_files_x86: pf86,
    }
}

pub fn snapshot_path_index() -> HashMap<String, PathBuf> {
    let mut map = HashMap::new();
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().to_lowercase();
            map.entry(name).or_insert_with(|| ent.path());
        }
    }
    map
}

fn program_roots(roots: &EnvRoots) -> Vec<PathBuf> {
    let mut v = vec![
        roots.local_app_data.join("Programs"),
        roots.program_files.clone(),
    ];
    if let Some(x86) = &roots.program_files_x86 {
        v.push(x86.clone());
    }
    v
}

fn prefixed_dirs(parent: &Path, prefix: &str, fs: &impl ProbeFs) -> Vec<PathBuf> {
    if !fs.is_dir(parent) {
        return Vec::new();
    }
    fs.read_dir_names(parent)
        .into_iter()
        .filter(|n| n.len() >= prefix.len() && n[..prefix.len()].eq_ignore_ascii_case(prefix))
        .map(|n| parent.join(n))
        .filter(|p| fs.is_dir(p))
        .collect()
}

fn find_named_file(start: &Path, exe: &str, max_depth: u32, fs: &impl ProbeFs) -> Option<PathBuf> {
    if max_depth == 0 || !fs.is_dir(start) {
        return None;
    }
    let direct = start.join(exe);
    if fs.is_file(&direct) {
        return Some(direct);
    }
    let in_bin = start.join("bin").join(exe);
    if fs.is_file(&in_bin) {
        return Some(in_bin);
    }
    for name in fs.read_dir_names(start) {
        if name.eq_ignore_ascii_case(exe) {
            let p = start.join(&name);
            if fs.is_file(&p) {
                return Some(p);
            }
        }
        let child = start.join(&name);
        if fs.is_dir(&child) {
            if let Some(found) = find_named_file(&child, exe, max_depth - 1, fs) {
                return Some(found);
            }
        }
    }
    None
}

fn probe_rel(rel: &str, roots: &EnvRoots, fs: &impl ProbeFs) -> Option<PathBuf> {
    for root in program_roots(roots) {
        let p = root.join(rel);
        if fs.is_file(&p) {
            return Some(p);
        }
    }
    None
}

fn probe_jetbrains(
    folder_prefix: &str,
    exe: &str,
    roots: &EnvRoots,
    fs: &impl ProbeFs,
) -> Option<PathBuf> {
    let mut parents = vec![roots.local_app_data.join("Programs")];
    parents.push(roots.program_files.join("JetBrains"));
    if let Some(x86) = &roots.program_files_x86 {
        parents.push(x86.join("JetBrains"));
    }
    for parent in parents {
        for dir in prefixed_dirs(&parent, folder_prefix, fs) {
            let p = dir.join("bin").join(exe);
            if fs.is_file(&p) {
                return Some(p);
            }
        }
    }
    None
}

fn probe_android_studio(roots: &EnvRoots, fs: &impl ProbeFs) -> Option<PathBuf> {
    let candidates = [
        roots
            .local_app_data
            .join(r"Programs\Android Studio\bin\studio64.exe"),
        roots
            .program_files
            .join(r"Android\Android Studio\bin\studio64.exe"),
        roots.program_files.join(r"Android Studio\bin\studio64.exe"),
    ];
    candidates.into_iter().find(|p| fs.is_file(p))
}

fn probe_vs_devenv(roots: &EnvRoots, fs: &impl ProbeFs) -> Option<PathBuf> {
    const YEARS: &[&str] = &["2026", "2025", "2022", "2019"];
    const EDITIONS: &[&str] = &["Community", "Professional", "Enterprise"];
    let mut bases = vec![roots.program_files.join("Microsoft Visual Studio")];
    if let Some(x86) = &roots.program_files_x86 {
        bases.push(x86.join("Microsoft Visual Studio"));
    }
    for base in bases {
        for year in YEARS {
            for edition in EDITIONS {
                let p = base
                    .join(year)
                    .join(edition)
                    .join(r"Common7\IDE\devenv.exe");
                if fs.is_file(&p) {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn probe_toolbox(exe: &str, roots: &EnvRoots, fs: &impl ProbeFs) -> Option<PathBuf> {
    let apps = roots.local_app_data.join(r"JetBrains\Toolbox\apps");
    find_named_file(&apps, exe, 5, fs)
}

fn run_probe(probe: Probe, roots: &EnvRoots, fs: &impl ProbeFs) -> Option<PathBuf> {
    match probe {
        Probe::Rel(rel) => probe_rel(rel, roots, fs),
        Probe::JetBrains { folder_prefix, exe } => probe_jetbrains(folder_prefix, exe, roots, fs),
        Probe::AndroidStudio => probe_android_studio(roots, fs),
        Probe::VsDevenv => probe_vs_devenv(roots, fs),
        Probe::Toolbox(exe) => probe_toolbox(exe, roots, fs),
    }
}

fn path_hit<'a>(entry: &CatalogEntry, index: &'a HashMap<String, PathBuf>) -> Option<&'a PathBuf> {
    for name in entry.exe_names {
        if let Some(p) = index.get(&name.to_lowercase()) {
            if !path_rejected(p, entry.path_reject) {
                return Some(p);
            }
        }
    }
    None
}

pub fn detect_catalog(
    index: &HashMap<String, PathBuf>,
    roots: &EnvRoots,
    fs: &impl ProbeFs,
) -> Vec<EditorInfo> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for entry in CATALOG {
        let mut found = path_hit(entry, index).filter(|p| fs.is_file(p)).cloned();
        if found.is_none() {
            for probe in entry.probes {
                if let Some(p) = run_probe(*probe, roots, fs) {
                    found = Some(p);
                    break;
                }
            }
        }
        let Some(path) = found else {
            continue;
        };
        if !fs.is_file(&path) {
            continue;
        }
        let key = fs.canonicalize_key(&path);
        if !seen.insert(key) {
            continue;
        }
        out.push(EditorInfo {
            id: format!("catalog:{}", entry.id),
            name: entry.name.to_string(),
            path: path.to_string_lossy().into_owned(),
            source: EditorSource::Catalog,
        });
    }
    out
}

pub fn parse_custom_editors(json: &str) -> Result<Vec<CustomEditor>, AppError> {
    if json.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(json).map_err(|e| AppError::new("DB", format!("custom_editors: {e}")))
}

pub fn custom_to_json(list: &[CustomEditor]) -> Result<String, AppError> {
    serde_json::to_string(list).map_err(|e| AppError::new("DB", e.to_string()))
}

pub fn default_custom_name(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Editor")
        .to_string()
}

pub fn validate_custom_exe(path: &Path, fs: &impl ProbeFs) -> Result<PathBuf, AppError> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if !ext.eq_ignore_ascii_case("exe") {
        return Err(AppError::new("INVALID", "Choose an .exe file"));
    }
    if !fs.is_file(path) {
        return Err(AppError::new(
            "NOT_FOUND",
            format!("File does not exist: {}", path.display()),
        ));
    }
    Ok(path.to_path_buf())
}

pub fn add_custom(
    existing: &[CustomEditor],
    path: &Path,
    name: Option<&str>,
    fs: &impl ProbeFs,
) -> Result<Vec<CustomEditor>, AppError> {
    let path = validate_custom_exe(path, fs)?;
    let key = fs.canonicalize_key(&path);
    for e in existing {
        if fs.canonicalize_key(Path::new(&e.path)) == key {
            return Err(AppError::new(
                "DUPLICATE",
                format!("{} is already in the list", e.name),
            ));
        }
    }
    let name = name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| default_custom_name(&path));
    let mut next = existing.to_vec();
    next.push(CustomEditor {
        id: format!("custom:{}", new_id()),
        name,
        path: path.to_string_lossy().into_owned(),
    });
    Ok(next)
}

pub fn remove_custom(existing: &[CustomEditor], id: &str) -> Result<Vec<CustomEditor>, AppError> {
    let next: Vec<_> = existing.iter().filter(|e| e.id != id).cloned().collect();
    if next.len() == existing.len() {
        return Err(AppError::new(
            "NOT_FOUND",
            format!("Custom editor not found: {id}"),
        ));
    }
    Ok(next)
}

pub fn merge_for_menu(
    catalog: Vec<EditorInfo>,
    custom: &[CustomEditor],
    fs: &impl ProbeFs,
) -> Vec<EditorInfo> {
    let mut seen: HashSet<String> = catalog
        .iter()
        .map(|e| fs.canonicalize_key(Path::new(&e.path)))
        .collect();
    let mut out = catalog;
    let mut extras: Vec<EditorInfo> = custom
        .iter()
        .filter(|e| fs.is_file(Path::new(&e.path)))
        .filter(|e| seen.insert(fs.canonicalize_key(Path::new(&e.path))))
        .map(|e| EditorInfo {
            id: e.id.clone(),
            name: e.name.clone(),
            path: e.path.clone(),
            source: EditorSource::Custom,
        })
        .collect();
    extras.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out.append(&mut extras);
    out
}

pub fn custom_views(custom: &[CustomEditor], fs: &impl ProbeFs) -> Vec<CustomEditorView> {
    custom
        .iter()
        .map(|e| CustomEditorView {
            id: e.id.clone(),
            name: e.name.clone(),
            path: e.path.clone(),
            missing: !fs.is_file(Path::new(&e.path)),
        })
        .collect()
}

pub fn resolve_launch_path(
    editor_id: &str,
    menu: &[EditorInfo],
    custom: &[CustomEditor],
    fs: &impl ProbeFs,
) -> Result<PathBuf, AppError> {
    if let Some(info) = menu.iter().find(|e| e.id == editor_id) {
        let p = PathBuf::from(&info.path);
        if fs.is_file(&p) {
            return Ok(p);
        }
        return Err(AppError::new(
            "editor_missing",
            format!("{} was not found at {}", info.name, info.path),
        ));
    }
    if let Some(c) = custom.iter().find(|e| e.id == editor_id) {
        let p = PathBuf::from(&c.path);
        if fs.is_file(&p) {
            return Ok(p);
        }
        return Err(AppError::new(
            "editor_missing",
            format!("{} was not found at {}", c.name, c.path),
        ));
    }
    Err(AppError::new(
        "editor_missing",
        format!("Editor not found: {editor_id}"),
    ))
}

struct DetectCache {
    at: Instant,
    editors: Vec<EditorInfo>,
}

static DETECT_CACHE: OnceLock<Mutex<Option<DetectCache>>> = OnceLock::new();

pub fn invalidate_detect_cache() {
    if let Some(m) = DETECT_CACHE.get() {
        *m.lock().expect("detect cache") = None;
    }
}

pub fn detect_installed() -> Vec<EditorInfo> {
    let slot = DETECT_CACHE.get_or_init(|| Mutex::new(None));
    let mut g = slot.lock().expect("detect cache");
    if let Some(c) = g.as_ref() {
        if c.at.elapsed() < CACHE_TTL {
            return c.editors.clone();
        }
    }
    let editors = detect_catalog(&snapshot_path_index(), &env_roots_from_env(), &RealFs);
    *g = Some(DetectCache {
        at: Instant::now(),
        editors: editors.clone(),
    });
    editors
}

pub fn spawn_editor(program: &Path, dir: &Path) -> Result<(), AppError> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(program);
    cmd.arg(dir);
    cmd.current_dir(dir);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::null());
    cmd.stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.spawn() {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(AppError::new(
            "editor_missing",
            format!("Editor was not found: {}", program.display()),
        )),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct MapFs {
        files: Vec<PathBuf>,
    }

    impl MapFs {
        fn new(files: &[&str]) -> Self {
            Self {
                files: files.iter().map(|s| PathBuf::from(s)).collect(),
            }
        }
    }

    impl ProbeFs for MapFs {
        fn is_file(&self, path: &Path) -> bool {
            let n = norm_path(path);
            self.files.iter().any(|f| norm_path(f) == n)
        }

        fn is_dir(&self, path: &Path) -> bool {
            let prefix = format!("{}\\", norm_path(path));
            self.files.iter().any(|f| norm_path(f).starts_with(&prefix))
        }

        fn read_dir_names(&self, path: &Path) -> Vec<String> {
            let prefix = format!("{}\\", norm_path(path));
            let mut names = BTreeMap::new();
            for f in &self.files {
                let n = norm_path(f);
                if let Some(rest) = n.strip_prefix(&prefix) {
                    if let Some(first) = rest.split('\\').next() {
                        names.insert(first.to_string(), ());
                    }
                }
            }
            names.into_keys().collect()
        }

        fn canonicalize_key(&self, path: &Path) -> String {
            norm_path(path)
        }
    }

    fn roots() -> EnvRoots {
        EnvRoots {
            local_app_data: PathBuf::from(r"C:\Users\dev\AppData\Local"),
            program_files: PathBuf::from(r"C:\Program Files"),
            program_files_x86: Some(PathBuf::from(r"C:\Program Files (x86)")),
        }
    }

    fn ids(list: &[EditorInfo]) -> Vec<&str> {
        list.iter().map(|e| e.id.as_str()).collect()
    }

    #[test]
    fn path_hit_cursor_does_not_list_vscode() {
        let mut index = HashMap::new();
        index.insert(
            "cursor.exe".into(),
            PathBuf::from(r"C:\Users\dev\AppData\Local\Programs\cursor\Cursor.exe"),
        );
        index.insert(
            "code.cmd".into(),
            PathBuf::from(r"C:\Users\dev\AppData\Local\Programs\cursor\resources\app\bin\code.cmd"),
        );
        let fs = MapFs::new(&[
            r"C:\Users\dev\AppData\Local\Programs\cursor\Cursor.exe",
            r"C:\Users\dev\AppData\Local\Programs\cursor\resources\app\bin\code.cmd",
        ]);
        let list = detect_catalog(&index, &roots(), &fs);
        assert_eq!(ids(&list), vec!["catalog:cursor"]);
    }

    #[test]
    fn known_folder_devenv_when_path_empty() {
        let fs = MapFs::new(&[
            r"C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\IDE\devenv.exe",
        ]);
        let list = detect_catalog(&HashMap::new(), &roots(), &fs);
        assert_eq!(ids(&list), vec!["catalog:vs"]);
        assert!(
            list[0]
                .path
                .replace('/', "\\")
                .ends_with(r"Common7\IDE\devenv.exe")
        );
    }

    #[test]
    fn dedup_same_canonical_path() {
        let mut index = HashMap::new();
        let p = PathBuf::from(r"C:\Users\dev\AppData\Local\Programs\Microsoft VS Code\Code.exe");
        index.insert("code.exe".into(), p.clone());
        index.insert("code.cmd".into(), p.clone());
        let fs = MapFs::new(&[p.to_str().unwrap()]);
        let list = detect_catalog(&index, &roots(), &fs);
        assert_eq!(ids(&list), vec!["catalog:vscode"]);
    }

    #[test]
    fn jetbrains_toolbox_and_programs_folder() {
        let fs = MapFs::new(&[
            r"C:\Users\dev\AppData\Local\Programs\IntelliJ IDEA Ultimate\bin\idea64.exe",
            r"C:\Users\dev\AppData\Local\JetBrains\Toolbox\apps\Rider\ch-0\1.0\bin\rider64.exe",
        ]);
        let list = detect_catalog(&HashMap::new(), &roots(), &fs);
        let got = ids(&list);
        assert!(got.contains(&"catalog:idea"), "{got:?}");
        assert!(got.contains(&"catalog:rider"), "{got:?}");
    }

    #[test]
    fn merge_skips_missing_custom_and_dedups() {
        let catalog = vec![EditorInfo {
            id: "catalog:vscode".into(),
            name: "Visual Studio Code".into(),
            path: r"C:\ed\Code.exe".into(),
            source: EditorSource::Catalog,
        }];
        let custom = vec![
            CustomEditor {
                id: "custom:1".into(),
                name: "Code again".into(),
                path: r"C:\ed\Code.exe".into(),
            },
            CustomEditor {
                id: "custom:2".into(),
                name: "Zed Portable".into(),
                path: r"C:\ed\zed.exe".into(),
            },
            CustomEditor {
                id: "custom:3".into(),
                name: "Gone".into(),
                path: r"C:\ed\missing.exe".into(),
            },
        ];
        let fs = MapFs::new(&[r"C:\ed\Code.exe", r"C:\ed\zed.exe"]);
        let menu = merge_for_menu(catalog, &custom, &fs);
        assert_eq!(ids(&menu), vec!["catalog:vscode", "custom:2"]);
    }

    #[test]
    fn add_custom_rejects_non_exe_and_duplicate() {
        let fs = MapFs::new(&[r"C:\ed\foo.exe", r"C:\ed\notes.txt"]);
        let err = add_custom(&[], Path::new(r"C:\ed\notes.txt"), None, &fs).unwrap_err();
        assert_eq!(err.code, "INVALID");
        let once = add_custom(&[], Path::new(r"C:\ed\foo.exe"), Some("Foo"), &fs).unwrap();
        assert_eq!(once[0].name, "Foo");
        assert!(once[0].id.starts_with("custom:"));
        let dup = add_custom(&once, Path::new(r"C:\ed\foo.exe"), None, &fs).unwrap_err();
        assert_eq!(dup.code, "DUPLICATE");
    }

    #[test]
    fn resolve_unknown_id_errors() {
        let fs = MapFs::new(&[r"C:\ed\Code.exe"]);
        let err = resolve_launch_path("catalog:vscode", &[], &[], &fs).unwrap_err();
        assert_eq!(err.code, "editor_missing");
    }

    #[test]
    fn resolve_custom_missing_file() {
        let fs = MapFs::new(&[]);
        let custom = [CustomEditor {
            id: "custom:1".into(),
            name: "Foo".into(),
            path: r"C:\ed\foo.exe".into(),
        }];
        let err = resolve_launch_path("custom:1", &[], &custom, &fs).unwrap_err();
        assert_eq!(err.code, "editor_missing");
    }
}
