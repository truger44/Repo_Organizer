fn main() {
    // Custom commands must be listed here so ACL permissions are generated.
    // Starts empty; add command names as they are implemented.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_settings",
            "set_workspace_root",
            "set_preferred_terminal",
            "set_markdown_font_size",
            "set_appearing_position",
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
            "check_for_update",
            "open_file_manager",
            "open_editor",
            "list_editors",
            "list_custom_editors",
            "add_custom_editor",
            "remove_custom_editor",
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
