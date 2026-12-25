fn main() {
    // Custom commands must be listed here so ACL permissions are generated.
    // Starts empty; add command names as they are implemented.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_settings",
            "set_workspace_root",
            "set_preferred_terminal",
            "check_git",
            "list_categories",
            "create_category",
            "rename_category",
            "recolor_category",
            "set_category_icon",
            "reorder_categories",
            "delete_category",
            "add_repository",
            "cancel_clone",
            "list_repositories",
            "refresh_path_existence",
            "read_readme",
            "open_terminal",
            "git_status",
            "open_file_manager",
            "open_editor",
            "open_remote",
            "record_opened",
            "set_bookmarked",
            "move_repository",
            "remove_from_library",
            "delete_from_disk",
        ]),
    ))
    .expect("failed to run tauri-build");
}
