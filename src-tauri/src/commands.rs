use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;
use uuid::Uuid;

use crate::backup::run_full_backup;
use crate::logger;
use crate::models::{AppSettings, HistoryEntry, Job, Schedule};
use crate::schedule::next_run_iso;
use crate::storage::{
    self, delete_job, emit_backup_status, emit_history_changed, emit_jobs_changed, load_history,
    load_jobs, load_settings, now_iso, save_settings, try_mark_running, unmark_running, upsert_job,
    AppState,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    #[serde(flatten)]
    pub job: Job,
    pub next_run: Option<String>,
    pub running: bool,
}

fn to_view(job: Job, running: bool) -> JobView {
    let next_run = job
        .schedule
        .as_ref()
        .and_then(|s| next_run_iso(s, job.last_triggered_at.as_deref()));
    JobView {
        job,
        next_run,
        running,
    }
}

#[tauri::command]
pub fn get_data_dir(app: AppHandle) -> Result<String, String> {
    storage::data_dir(&app).map(|p| p.display().to_string())
}

#[tauri::command]
pub fn list_jobs(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<JobView>, String> {
    let running = storage::running_job_ids(&state);
    Ok(load_jobs(&app)?
        .into_iter()
        .map(|j| {
            let is_running = running.iter().any(|id| id == &j.id);
            to_view(j, is_running)
        })
        .collect())
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobInput {
    pub id: Option<String>,
    pub name: String,
    pub source: String,
    pub destination: String,
    pub format: crate::models::BackupFormat,
    #[serde(default = "crate::models::default_zip_level")]
    pub zip_compression_level: u8,
    pub schedule: Option<Schedule>,
    pub retention: crate::models::Retention,
    #[serde(default)]
    pub delete_source_after: bool,
}

#[tauri::command]
pub fn save_job(app: AppHandle, input: JobInput) -> Result<JobView, String> {
    if input.name.trim().is_empty() {
        return Err("укажите имя задания".into());
    }
    if input.source.trim().is_empty() {
        return Err("укажите источник".into());
    }
    if input.destination.trim().is_empty() {
        return Err("укажите папку назначения".into());
    }

    let now = now_iso();
    let (id, created_at, mut last_triggered_at) =
        if let Some(id) = input.id.filter(|s| !s.is_empty()) {
            let existing = storage::get_job(&app, &id)?;
            (existing.id, existing.created_at, existing.last_triggered_at)
        } else {
            (Uuid::new_v4().to_string(), now.clone(), None)
        };

    // Интервал: якорим last_triggered на «сейчас», чтобы первый запуск был через N, а не сразу.
    if last_triggered_at.is_none()
        && matches!(
            input.schedule,
            Some(Schedule::Interval { .. })
        )
    {
        last_triggered_at = Some(now.clone());
    }

    let job = Job {
        id,
        name: input.name.trim().to_string(),
        source: input.source.trim().to_string(),
        destination: input.destination.trim().to_string(),
        format: input.format,
        zip_compression_level: crate::models::clamp_zip_level(input.zip_compression_level),
        schedule: input.schedule.clone(),
        retention: input.retention,
        delete_source_after: input.delete_source_after,
        // Включено в планировщик = задано расписание («Запускать по расписанию»).
        enabled: input.schedule.is_some(),
        created_at,
        updated_at: now,
        last_triggered_at,
    };

    let saved = upsert_job(&app, job)?;
    emit_jobs_changed(&app);
    Ok(to_view(saved, false))
}

#[tauri::command]
pub fn remove_job(app: AppHandle, id: String) -> Result<(), String> {
    delete_job(&app, &id)?;
    emit_jobs_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn preview_next_run(
    schedule: Schedule,
    last_triggered_at: Option<String>,
) -> Result<Option<String>, String> {
    Ok(next_run_iso(
        &schedule,
        last_triggered_at.as_deref(),
    ))
}

#[tauri::command]
pub fn get_history(app: AppHandle) -> Result<Vec<HistoryEntry>, String> {
    load_history(&app)
}

/// Открыть папку назначения (родитель пути версии) в Проводнике.
#[tauri::command]
pub fn open_destination_folder(path: String) -> Result<(), String> {
    use std::path::PathBuf;
    use std::process::Command;

    let version = PathBuf::from(path.trim());
    if path.trim().is_empty() {
        return Err("путь не указан".into());
    }
    let folder = version
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| "не удалось определить папку назначения".to_string())?;

    if !folder.exists() {
        return Err(format!("папка не найдена: {}", folder.display()));
    }

    Command::new("explorer")
        .arg(folder)
        .spawn()
        .map_err(|e| format!("не удалось открыть Проводник: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Result<AppSettings, String> {
    load_settings(&app)
}

#[tauri::command]
pub fn get_autostart_enabled(app: AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_autostart_enabled(app: AppHandle, enabled: bool) -> Result<(), String> {
    let autolaunch = app.autolaunch();
    if enabled {
        autolaunch.enable().map_err(|e| e.to_string())?;
    } else {
        autolaunch.disable().map_err(|e| e.to_string())?;
    }
    let mut settings = load_settings(&app)?;
    settings.autostart = enabled;
    save_settings(&app, &settings)?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub success: bool,
    pub version_path: Option<String>,
    pub error: Option<String>,
    pub versions_deleted: u32,
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    let _ = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .show();
}

pub fn execute_backup(app: &AppHandle, state: &AppState, job_id: &str) -> RunResult {
    if let Err(e) = try_mark_running(state, job_id) {
        return RunResult {
            success: false,
            version_path: None,
            error: Some(e),
            versions_deleted: 0,
        };
    }
    emit_backup_status(app, job_id, true);

    let job = match storage::get_job(app, job_id) {
        Ok(j) => j,
        Err(e) => {
            unmark_running(state, job_id);
            emit_backup_status(app, job_id, false);
            return RunResult {
                success: false,
                version_path: None,
                error: Some(e),
                versions_deleted: 0,
            };
        }
    };

    let started_at = now_iso();
    logger::info(
        app,
        format!(
            "старт бэкапа «{}» ({}) → {}",
            job.name, job.source, job.destination
        ),
    );

    let result = run_full_backup(
        &job.name,
        &job.source,
        &job.destination,
        &job.format,
        job.zip_compression_level,
        &job.retention,
        job.delete_source_after,
    );

    let finished_at = now_iso();
    let run = match result {
        Ok(r) => {
            let path = r.version_path.display().to_string();
            let mut log_msg = format!(
                "бэкап «{}» завершён: {} (удалено версий: {})",
                job.name, path, r.versions_deleted
            );
            if r.source_deleted {
                log_msg.push_str("; источник удалён");
            }
            if let Some(ref w) = r.delete_warning {
                log_msg.push_str(&format!("; предупреждение: {w}"));
                logger::error(app, format!("«{}»: {w}", job.name));
            }
            logger::info(app, log_msg);
            let _ = storage::update_job_triggered(app, &job.id, &finished_at);
            let warn = r.delete_warning.clone();
            let entry = HistoryEntry {
                id: Uuid::new_v4().to_string(),
                job_id: job.id.clone(),
                job_name: job.name.clone(),
                started_at,
                finished_at,
                success: true,
                version_path: Some(path.clone()),
                error: warn.clone(),
                versions_deleted: r.versions_deleted,
            };
            let _ = storage::push_history(app, entry);
            emit_history_changed(app);
            emit_jobs_changed(app);
            let toast_body = if let Some(w) = &warn {
                format!("«{}» → {} (источник не удалён: {w})", job.name, path)
            } else if r.source_deleted {
                format!("«{}» → {}; источник удалён", job.name, path)
            } else {
                format!("«{}» → {}", job.name, path)
            };
            notify(app, "Бэкап выполнен", &toast_body);
            RunResult {
                success: true,
                version_path: Some(path),
                error: warn,
                versions_deleted: r.versions_deleted,
            }
        }
        Err(e) => {
            logger::error(app, format!("бэкап «{}» ошибка: {e}", job.name));
            // Помечаем слот обработанным, чтобы планировщик не долбил каждые 10 с.
            let _ = storage::update_job_triggered(app, &job.id, &finished_at);
            let entry = HistoryEntry {
                id: Uuid::new_v4().to_string(),
                job_id: job.id.clone(),
                job_name: job.name.clone(),
                started_at,
                finished_at,
                success: false,
                version_path: None,
                error: Some(e.clone()),
                versions_deleted: 0,
            };
            let _ = storage::push_history(app, entry);
            emit_history_changed(app);
            emit_jobs_changed(app);
            notify(
                app,
                "Ошибка бэкапа",
                &format!("«{}»: {e}", job.name),
            );
            RunResult {
                success: false,
                version_path: None,
                error: Some(e),
                versions_deleted: 0,
            }
        }
    };

    unmark_running(state, job_id);
    emit_backup_status(app, job_id, false);
    run
}

#[tauri::command]
pub fn run_job(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<RunResult, String> {
    Ok(execute_backup(&app, &state, &id))
}

#[tauri::command]
pub fn run_all_enabled(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<RunResult>, String> {
    let jobs = load_jobs(&app)?;
    let mut results = Vec::new();
    for job in jobs.into_iter().filter(|j| j.enabled) {
        results.push(execute_backup(&app, &state, &job.id));
    }
    Ok(results)
}
