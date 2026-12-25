fn main() {
    // Custom commands must be listed here so ACL permissions are generated.
    // Starts empty; add command names as they are implemented.
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "get_settings",
            "set_workspace_root",
            "set_preferred_terminal",
            "check_git",
        ])),
    )
    .expect("failed to run tauri-build");
}
