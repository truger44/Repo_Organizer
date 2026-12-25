mod commands;
mod db;
mod error;
mod git;
mod github;
mod models;
mod paths;
mod terminal;
mod trash_ops;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data)?;
            let pool = tauri::async_runtime::block_on(db::init(&app_data))?;
            app.manage(pool);
            app.manage(commands::new_clone_slot());
            app.manage(commands::new_move_lock());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::set_workspace_root,
            commands::set_preferred_terminal,
            commands::check_git,
            commands::list_categories,
            commands::create_category,
            commands::rename_category,
            commands::recolor_category,
            commands::set_category_icon,
            commands::reorder_categories,
            commands::delete_category,
            commands::add_repository,
            commands::cancel_clone,
            commands::list_repositories,
            commands::refresh_path_existence,
            commands::read_readme,
            commands::open_terminal,
            commands::git_status,
            commands::open_file_manager,
            commands::open_editor,
            commands::open_remote,
            commands::record_opened,
            commands::set_bookmarked,
            commands::move_repository,
            commands::remove_from_library,
            commands::delete_from_disk,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
