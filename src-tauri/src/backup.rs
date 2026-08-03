use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{Duration, Local, NaiveDateTime};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;
use zip::ZipWriter;

use crate::models::{BackupFormat, Retention};
use crate::storage::{ensure_dir, sanitize_job_name};

pub struct BackupResult {
    pub version_path: PathBuf,
    pub versions_deleted: u32,
    pub source_deleted: bool,
    /// Бэкап успешен, но удаление источника не удалось.
    pub delete_warning: Option<String>,
}

fn version_stamp() -> String {
    Local::now().format("%Y-%m-%d_%H%M%S").to_string()
}

fn version_base_name(job_name: &str) -> String {
    format!("{}_{}", sanitize_job_name(job_name), version_stamp())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    ensure_dir(dst)?;
    for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();
        let rel = path
            .strip_prefix(src)
            .map_err(|e| e.to_string())?;
        let target = dst.join(rel);
        if path.is_dir() {
            ensure_dir(&target)?;
        } else if path.is_file() {
            if let Some(parent) = target.parent() {
                ensure_dir(parent)?;
            }
            fs::copy(path, &target).map_err(|e| {
                format!(
                    "копирование {} → {}: {e}",
                    path.display(),
                    target.display()
                )
            })?;
        }
    }
    Ok(())
}

fn zip_path(src: &Path, zip_file: &Path, root_name: &str, level: u8) -> Result<(), String> {
    let level = crate::models::clamp_zip_level(level);
    let file = File::create(zip_file).map_err(|e| e.to_string())?;
    let mut zip = ZipWriter::new(BufWriter::new(file));
    let options = if level == 0 {
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
    } else {
        SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(level as i64))
    };

    if src.is_file() {
        let name = format!("{}/{}", root_name, src.file_name().unwrap().to_string_lossy());
        zip.start_file(name, options)
            .map_err(|e| e.to_string())?;
        let bytes = fs::read(src).map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
    } else if src.is_dir() {
        let folder_name = src
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| root_name.to_string());
        for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            let rel = path.strip_prefix(src).map_err(|e| e.to_string())?;
            let archive_path = if rel.as_os_str().is_empty() {
                format!("{folder_name}/")
            } else {
                format!(
                    "{}/{}",
                    folder_name,
                    rel.to_string_lossy().replace('\\', "/")
                )
            };
            if path.is_dir() {
                let dir_name = if archive_path.ends_with('/') {
                    archive_path
                } else {
                    format!("{archive_path}/")
                };
                zip.add_directory(dir_name, options)
                    .map_err(|e| e.to_string())?;
            } else if path.is_file() {
                zip.start_file(archive_path, options)
                    .map_err(|e| e.to_string())?;
                let bytes = fs::read(path).map_err(|e| e.to_string())?;
                zip.write_all(&bytes).map_err(|e| e.to_string())?;
            }
        }
    } else {
        return Err(format!("источник не найден: {}", src.display()));
    }

    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn list_versions(dest: &Path, job_name: &str) -> Result<Vec<PathBuf>, String> {
    let prefix = format!("{}_", sanitize_job_name(job_name));
    if !dest.exists() {
        return Ok(vec![]);
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(dest).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(&prefix) {
            items.push(entry.path());
        }
    }
    items.sort_by(|a, b| {
        let ma = a
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let mb = b
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        mb.cmp(&ma) // новые первые
    });
    Ok(items)
}

fn parse_version_time(path: &Path) -> Option<NaiveDateTime> {
    let name = path.file_stem()?.to_str()?;
    // JobName_YYYY-MM-DD_HHMMSS
    let parts: Vec<_> = name.rsplitn(3, '_').collect();
    // parts: [HHMMSS, YYYY-MM-DD, JobName...]
    if parts.len() < 3 {
        return None;
    }
    let time_part = parts[0];
    let date_part = parts[1];
    if time_part.len() != 6 {
        return None;
    }
    let stamp = format!(
        "{date_part}T{}:{}:{}",
        &time_part[0..2],
        &time_part[2..4],
        &time_part[4..6]
    );
    NaiveDateTime::parse_from_str(&stamp, "%Y-%m-%dT%H:%M:%S").ok()
}

pub fn apply_retention(
    dest: &Path,
    job_name: &str,
    retention: &Retention,
) -> Result<u32, String> {
    let mut versions = list_versions(dest, job_name)?;
    let mut deleted = 0u32;
    let now = Local::now().naive_local();

    if let Some(days) = retention.max_age_days {
        let cutoff = now - Duration::days(days as i64);
        let mut keep = Vec::new();
        for v in versions.drain(..) {
            let too_old = parse_version_time(&v)
                .map(|t| t < cutoff)
                .unwrap_or(false);
            if too_old {
                remove_version(&v)?;
                deleted += 1;
            } else {
                keep.push(v);
            }
        }
        versions = keep;
    }

    if let Some(max) = retention.max_count {
        if versions.len() > max as usize {
            for v in versions.into_iter().skip(max as usize) {
                remove_version(&v)?;
                deleted += 1;
            }
        }
    }

    Ok(deleted)
}

fn remove_version(path: &Path) -> Result<(), String> {
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|e| e.to_string())
    } else {
        fs::remove_file(path).map_err(|e| e.to_string())
    }
}

fn delete_source(src: &Path) -> Result<(), String> {
    if src.is_file() {
        fs::remove_file(src).map_err(|e| format!("не удалось удалить файл {}: {e}", src.display()))
    } else if src.is_dir() {
        fs::remove_dir_all(src)
            .map_err(|e| format!("не удалось удалить папку {}: {e}", src.display()))
    } else {
        Err(format!("источник уже отсутствует: {}", src.display()))
    }
}

fn path_is_inside(inner: &Path, outer: &Path) -> bool {
    let Ok(inner) = inner.canonicalize() else {
        return false;
    };
    let Ok(outer) = outer.canonicalize() else {
        return false;
    };
    inner.starts_with(&outer)
}

/// Полный бэкап одного источника.
pub fn run_full_backup(
    job_name: &str,
    source: &str,
    destination: &str,
    format: &BackupFormat,
    zip_compression_level: u8,
    retention: &Retention,
    delete_source_after: bool,
) -> Result<BackupResult, String> {
    let src = PathBuf::from(source);
    if !src.exists() {
        return Err(format!("источник не существует: {source}"));
    }

    let dest = PathBuf::from(destination);
    ensure_dir(&dest)?;

    if delete_source_after {
        // Иначе удаление источника снесло бы и только что созданный бэкап.
        if path_is_inside(&dest, &src) {
            return Err(
                "нельзя удалять источник: папка назначения находится внутри источника".into(),
            );
        }
    }

    let base = version_base_name(job_name);

    let version_path = match format {
        BackupFormat::Copy => {
            let version_dir = dest.join(&base);
            ensure_dir(&version_dir)?;
            if src.is_file() {
                let file_name = src
                    .file_name()
                    .ok_or_else(|| "некорректное имя файла".to_string())?;
                let target = version_dir.join(file_name);
                fs::copy(&src, &target).map_err(|e| e.to_string())?;
            } else {
                let folder_name = src
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "source".to_string());
                let target = version_dir.join(folder_name);
                copy_dir_recursive(&src, &target)?;
            }
            version_dir
        }
        BackupFormat::Zip => {
            let zip_path_buf = dest.join(format!("{base}.zip"));
            zip_path(
                &src,
                &zip_path_buf,
                &sanitize_job_name(job_name),
                zip_compression_level,
            )?;
            zip_path_buf
        }
    };

    let versions_deleted = apply_retention(&dest, job_name, retention)?;

    let mut source_deleted = false;
    let mut delete_warning = None;
    if delete_source_after {
        match delete_source(&src) {
            Ok(()) => source_deleted = true,
            Err(e) => delete_warning = Some(e),
        }
    }

    Ok(BackupResult {
        version_path,
        versions_deleted,
        source_deleted,
        delete_warning,
    })
}
