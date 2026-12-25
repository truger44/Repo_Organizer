mod commands;
mod db;
mod error;
#[allow(dead_code)]
mod github;
mod models;
mod paths;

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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
