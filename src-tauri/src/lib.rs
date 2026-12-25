mod commands;
mod db;
mod editors;
mod error;
mod git;
mod github;
mod models;
mod paths;
mod terminal;
mod trash_ops;
mod winpos;

use sqlx::SqlitePool;
use tauri::{Manager, RunEvent, WindowEvent};

fn restore_main_window(app: &tauri::App) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let pool = app.state::<SqlitePool>().inner().clone();
    let layout = tauri::async_runtime::block_on(db::load_window_layout(&pool)).ok();
    if let Some(layout) = layout {
        winpos::apply_to_window(&window.as_ref().window(), &layout);
    } else {
        let _ = window.center();
    }
    let _ = window.show();
}

fn persist_main_window(window: &tauri::Window) {
    let Some(pool) = window.try_state::<SqlitePool>() else {
        return;
    };
    let pool = pool.inner().clone();
    let snap = winpos::snapshot_window(window);
    tauri::async_runtime::spawn(async move {
        let _ = db::save_window_snapshot(&pool, &snap).await;
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data)?;
            let pool = tauri::async_runtime::block_on(db::init(&app_data))?;
            app.manage(pool);
            app.manage(commands::new_clone_slot());
            app.manage(commands::new_move_lock());
            restore_main_window(app);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if matches!(event, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed)
            {
                let Some(pool) = window.try_state::<SqlitePool>() else {
                    return;
                };
                let pool = pool.inner().clone();
                let snap = winpos::snapshot_window(window);
                let _ = tauri::async_runtime::block_on(db::save_window_snapshot(&pool, &snap));
            } else if winpos::persist_event(event) {
                persist_main_window(window);
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::set_workspace_root,
            commands::set_preferred_terminal,
            commands::set_markdown_font_size,
            commands::set_appearing_position,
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
            commands::check_for_update,
            commands::open_file_manager,
            commands::open_editor,
            commands::list_editors,
            commands::list_custom_editors,
            commands::add_custom_editor,
            commands::remove_custom_editor,
            commands::open_remote,
            commands::record_opened,
            commands::set_bookmarked,
            commands::move_repository,
            commands::remove_from_library,
            commands::delete_from_disk,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|handle, event| {
        if matches!(event, RunEvent::Exit | RunEvent::ExitRequested { .. }) {
            if let Some(window) = handle.get_webview_window("main") {
                let Some(pool) = window.try_state::<SqlitePool>() else {
                    return;
                };
                let pool = pool.inner().clone();
                let snap = winpos::snapshot_window(&window.as_ref().window());
                let _ = tauri::async_runtime::block_on(db::save_window_snapshot(&pool, &snap));
            }
        }
    });
}
