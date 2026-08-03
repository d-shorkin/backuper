mod backup;
mod commands;
mod logger;
mod models;
mod schedule;
mod scheduler;
mod storage;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use commands::{
    get_autostart_enabled, get_data_dir, get_history, get_settings, list_jobs, open_destination_folder,
    preview_next_run, remove_job, run_all_enabled, run_job, save_job, set_autostart_enabled,
};
use storage::AppState;

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_i = MenuItem::with_id(app, "show", "Открыть", true, None::<&str>)?;
    let run_all_i = MenuItem::with_id(
        app,
        "run_all",
        "Запустить все включённые",
        true,
        None::<&str>,
    )?;
    let quit_i = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_i, &run_all_i, &quit_i])?;

    let icon = app
        .default_window_icon()
        .cloned()
        .expect("default window icon");

    let _tray = TrayIconBuilder::with_id("main-tray")
        .icon(icon)
        .menu(&menu)
        .tooltip("Backuper")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
            "run_all" => {
                let handle = app.clone();
                std::thread::spawn(move || {
                    let state = handle.state::<AppState>();
                    let jobs = storage::load_jobs(&handle).unwrap_or_default();
                    for job in jobs.into_iter().filter(|j| j.enabled) {
                        let _ = commands::execute_backup(&handle, &state, &job.id);
                    }
                });
            }
            "quit" => {
                logger::info(app, "выход из приложения");
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
        })
        .build(app)?;

    Ok(())
}

fn apply_startup_flags(app: &tauri::App) {
    let args: Vec<String> = std::env::args().collect();
    let minimized = args.iter().any(|a| a == "--minimized");
    if minimized {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let _ = storage::data_dir(app.handle());
            logger::info(app.handle(), "приложение запущено");
            setup_tray(app)?;
            apply_startup_flags(app);

            // Синхронизация настройки автозапуска с фактическим состоянием ОС
            if let Ok(enabled) = app.handle().autolaunch().is_enabled() {
                if let Ok(mut settings) = storage::load_settings(app.handle()) {
                    settings.autostart = enabled;
                    let _ = storage::save_settings(app.handle(), &settings);
                }
            }

            scheduler::start(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_autostart_enabled,
            set_autostart_enabled,
            get_data_dir,
            list_jobs,
            save_job,
            remove_job,
            preview_next_run,
            get_history,
            open_destination_folder,
            get_settings,
            run_job,
            run_all_enabled
        ])
        .run(tauri::generate_context!())
        .expect("ошибка запуска Backuper");
}
