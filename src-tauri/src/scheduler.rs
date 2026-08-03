use std::collections::HashSet;
use std::thread;
use std::time::Duration;

use chrono::Local;
use tauri::{AppHandle, Manager};

use crate::commands::execute_backup;
use crate::logger;
use crate::schedule::{format_local, is_due_in_window, parse_local};
use crate::storage::{self, AppState};

const POLL_SECS: u64 = 10;

/// Планировщик: каждые 10 секунд проверяет окно (прошлый check, сейчас].
/// Если в окне был слот расписания — запускает бэкап (догон при выключенном ПК/приложении).
pub fn start(app: AppHandle) {
    thread::spawn(move || {
        logger::info(&app, "планировщик запущен (интервал 10 с, с догоном пропусков)");

        // Чтобы не ставить одно задание в очередь повторно, пока идёт бэкап / до записи last_triggered.
        let mut queued: HashSet<String> = HashSet::new();

        loop {
            let now = Local::now().naive_local();

            let mut settings = match storage::load_settings(&app) {
                Ok(s) => s,
                Err(e) => {
                    logger::error(&app, format!("планировщик: settings: {e}"));
                    thread::sleep(Duration::from_secs(POLL_SECS));
                    continue;
                }
            };

            let window_from = match settings
                .last_schedule_check_at
                .as_deref()
                .and_then(parse_local)
            {
                Some(t) => t,
                None => {
                    // Первая проверка — только фиксируем baseline, без догона «с начала времён».
                    settings.last_schedule_check_at = Some(format_local(now));
                    let _ = storage::save_settings(&app, &settings);
                    logger::info(
                        &app,
                        format!(
                            "планировщик: начальная отметка времени {}",
                            format_local(now)
                        ),
                    );
                    thread::sleep(Duration::from_secs(POLL_SECS));
                    continue;
                }
            };

            let window_to = now;

            // Снимаем из queued то, что уже не running.
            {
                let running = storage::running_job_ids(&app.state::<AppState>());
                queued.retain(|id| running.iter().any(|r| r == id));
            }

            if window_to > window_from {
                let jobs = match storage::load_jobs(&app) {
                    Ok(j) => j,
                    Err(e) => {
                        logger::error(&app, format!("планировщик: jobs: {e}"));
                        thread::sleep(Duration::from_secs(POLL_SECS));
                        continue;
                    }
                };

                let state = app.state::<AppState>();
                for job in jobs {
                    if !job.enabled {
                        continue;
                    }
                    let Some(schedule) = job.schedule.as_ref() else {
                        continue;
                    };
                    if queued.contains(&job.id) {
                        continue;
                    }
                    if storage::running_job_ids(&state).iter().any(|id| id == &job.id) {
                        continue;
                    }

                    let last = job.last_triggered_at.as_deref().and_then(parse_local);
                    if !is_due_in_window(schedule, window_from, window_to, last) {
                        continue;
                    }

                    queued.insert(job.id.clone());
                    logger::info(
                        &app,
                        format!(
                            "планировщик: запуск «{}» (окно {} → {}, last={})",
                            job.name,
                            format_local(window_from),
                            format_local(window_to),
                            job.last_triggered_at.as_deref().unwrap_or("—")
                        ),
                    );
                    let app2 = app.clone();
                    let id = job.id.clone();
                    thread::spawn(move || {
                        let st = app2.state::<AppState>();
                        let _ = execute_backup(&app2, &st, &id);
                    });
                }
            }

            // Двигаем отметку проверки вперёд — даже если бэкапы ещё идут.
            settings.last_schedule_check_at = Some(format_local(window_to));
            if let Err(e) = storage::save_settings(&app, &settings) {
                logger::error(&app, format!("планировщик: не удалось сохранить отметку: {e}"));
            }

            thread::sleep(Duration::from_secs(POLL_SECS));
        }
    });
}
