use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::Local;
use tauri::{AppHandle, Emitter};

use crate::logger;
use crate::models::{AppSettings, HistoryEntry, Job};

const HISTORY_LIMIT: usize = 200;

fn is_blank_json(raw: &str) -> bool {
    raw.chars().all(|c| c.is_whitespace() || c == '\0')
}

/// Атомарная запись: temp + fsync + replace, чтобы не оставлять обрезанный/нулевой JSON.
fn atomic_write(path: &Path, raw: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("нет родительской папки для {}", path.display()))?;
    ensure_dir(parent)?;

    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("json")
    ));

    {
        let mut file = fs::File::create(&tmp)
            .map_err(|e| format!("не удалось создать {}: {e}", tmp.display()))?;
        file.write_all(raw.as_bytes())
            .map_err(|e| format!("не удалось записать {}: {e}", tmp.display()))?;
        file.sync_all()
            .map_err(|e| format!("не удалось sync {}: {e}", tmp.display()))?;
    }

    if path.exists() {
        let bak = path.with_extension("bak");
        let _ = fs::remove_file(&bak);
        if let Err(e) = fs::rename(path, &bak) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("не удалось подготовить {}: {e}", path.display()));
        }
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::rename(&bak, path);
            let _ = fs::remove_file(&tmp);
            return Err(format!("не удалось заменить {}: {e}", path.display()));
        }
        let _ = fs::remove_file(&bak);
    } else if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("не удалось сохранить {}: {e}", path.display()));
    }

    Ok(())
}

pub struct AppState {
    pub running_jobs: Mutex<std::collections::HashSet<String>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            running_jobs: Mutex::new(std::collections::HashSet::new()),
        }
    }
}

/// Папка `data/` рядом с exe (portable). В dev — рядом с target/.../backuper.exe.
pub fn data_dir(_app: &AppHandle) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let base = exe
        .parent()
        .ok_or_else(|| "не удалось определить каталог exe".to_string())?;
    let dir = base.join("data");
    ensure_dir(&dir)?;
    ensure_dir(&dir.join("logs"))?;
    Ok(dir)
}

pub fn ensure_dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| format!("не удалось создать {}: {e}", path.display()))
}

fn jobs_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("jobs.json"))
}

fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("settings.json"))
}

fn history_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("history.json"))
}

pub fn load_jobs(app: &AppHandle) -> Result<Vec<Job>, String> {
    let path = jobs_path(app)?;
    if !path.exists() {
        save_jobs(app, &[])?;
        return Ok(vec![]);
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    if is_blank_json(&raw) {
        return Ok(vec![]);
    }
    serde_json::from_str(&raw).map_err(|e| format!("jobs.json: {e}"))
}

pub fn save_jobs(app: &AppHandle, jobs: &[Job]) -> Result<(), String> {
    let path = jobs_path(app)?;
    let raw = serde_json::to_string_pretty(jobs).map_err(|e| e.to_string())?;
    atomic_write(&path, &raw)
}

pub fn load_settings(app: &AppHandle) -> Result<AppSettings, String> {
    let path = settings_path(app)?;
    if !path.exists() {
        let s = AppSettings::default();
        save_settings(app, &s)?;
        return Ok(s);
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    if is_blank_json(&raw) {
        let s = AppSettings::default();
        save_settings(app, &s)?;
        return Ok(s);
    }
    match serde_json::from_str(&raw) {
        Ok(s) => Ok(s),
        Err(e) => {
            // Повреждённый файл (например, нули после сбоя записи) — бэкапим и пересоздаём.
            let corrupt = path.with_extension("json.corrupt");
            let _ = fs::write(&corrupt, raw.as_bytes());
            logger::error(
                app,
                format!(
                    "settings.json повреждён ({e}), восстановлен по умолчанию; копия: {}",
                    corrupt.display()
                ),
            );
            let s = AppSettings::default();
            save_settings(app, &s)?;
            Ok(s)
        }
    }
}

pub fn save_settings(app: &AppHandle, settings: &AppSettings) -> Result<(), String> {
    let path = settings_path(app)?;
    let raw = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    atomic_write(&path, &raw)
}

pub fn load_history(app: &AppHandle) -> Result<Vec<HistoryEntry>, String> {
    let path = history_path(app)?;
    if !path.exists() {
        return Ok(vec![]);
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    if is_blank_json(&raw) {
        return Ok(vec![]);
    }
    serde_json::from_str(&raw).map_err(|e| format!("history.json: {e}"))
}

pub fn push_history(app: &AppHandle, entry: HistoryEntry) -> Result<(), String> {
    let mut items = load_history(app)?;
    items.insert(0, entry);
    if items.len() > HISTORY_LIMIT {
        items.truncate(HISTORY_LIMIT);
    }
    let path = history_path(app)?;
    let raw = serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?;
    atomic_write(&path, &raw)
}

pub fn now_iso() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

pub fn sanitize_job_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let s = s.trim().trim_matches('.');
    if s.is_empty() {
        "Backup".to_string()
    } else {
        s.to_string()
    }
}

/// Resolve resource path helper for tray icon etc.
pub fn _app_data_hint(app: &AppHandle) -> String {
    data_dir(app)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|e| e)
}

pub fn get_job(app: &AppHandle, id: &str) -> Result<Job, String> {
    load_jobs(app)?
        .into_iter()
        .find(|j| j.id == id)
        .ok_or_else(|| format!("задание не найдено: {id}"))
}

pub fn upsert_job(app: &AppHandle, job: Job) -> Result<Job, String> {
    let mut jobs = load_jobs(app)?;
    if let Some(pos) = jobs.iter().position(|j| j.id == job.id) {
        jobs[pos] = job.clone();
    } else {
        jobs.push(job.clone());
    }
    save_jobs(app, &jobs)?;
    Ok(job)
}

pub fn delete_job(app: &AppHandle, id: &str) -> Result<(), String> {
    let mut jobs = load_jobs(app)?;
    let before = jobs.len();
    jobs.retain(|j| j.id != id);
    if jobs.len() == before {
        return Err(format!("задание не найдено: {id}"));
    }
    save_jobs(app, &jobs)
}

pub fn update_job_triggered(app: &AppHandle, id: &str, at: &str) -> Result<(), String> {
    let mut jobs = load_jobs(app)?;
    let job = jobs
        .iter_mut()
        .find(|j| j.id == id)
        .ok_or_else(|| format!("задание не найдено: {id}"))?;
    job.last_triggered_at = Some(at.to_string());
    job.updated_at = now_iso();
    save_jobs(app, &jobs)
}

pub fn running_job_ids(state: &AppState) -> Vec<String> {
    state
        .running_jobs
        .lock()
        .map(|g| g.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn try_mark_running(state: &AppState, id: &str) -> Result<(), String> {
    let mut guard = state.running_jobs.lock().map_err(|e| e.to_string())?;
    if guard.contains(id) {
        return Err("бэкап этого задания уже выполняется".to_string());
    }
    guard.insert(id.to_string());
    Ok(())
}

pub fn unmark_running(state: &AppState, id: &str) {
    if let Ok(mut guard) = state.running_jobs.lock() {
        guard.remove(id);
    }
}

pub fn emit_jobs_changed(app: &AppHandle) {
    let _ = app.emit("jobs-changed", ());
}

pub fn emit_history_changed(app: &AppHandle) {
    let _ = app.emit("history-changed", ());
}

pub fn emit_backup_status(app: &AppHandle, job_id: &str, running: bool) {
    #[derive(serde::Serialize, Clone)]
    #[serde(rename_all = "camelCase")]
    struct Payload {
        job_id: String,
        running: bool,
    }
    let _ = app.emit(
        "backup-status",
        Payload {
            job_id: job_id.to_string(),
            running,
        },
    );
}
