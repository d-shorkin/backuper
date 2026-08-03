use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Retention {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_age_days: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_count: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BackupFormat {
    Copy,
    Zip,
}

pub fn default_zip_level() -> u8 {
    6
}

/// Уровень Deflate 0–9 (0 = без сжатия / store).
pub fn clamp_zip_level(level: u8) -> u8 {
    level.min(9)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IntervalUnit {
    Minutes,
    Hours,
}

/// День месяца: число 1–31 или «последний день».
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum DayOfMonth {
    Number(u8),
    Last(String),
}

impl DayOfMonth {
    pub fn is_last(&self) -> bool {
        match self {
            DayOfMonth::Number(_) => false,
            DayOfMonth::Last(s) => s.eq_ignore_ascii_case("last"),
        }
    }

    pub fn number(&self) -> Option<u8> {
        match self {
            DayOfMonth::Number(n) => Some(*n),
            DayOfMonth::Last(_) => None,
        }
    }
}

/// Расписание задания.
///
/// Правило для advanced: если заданы и `weekdays`, и `daysOfMonth`,
/// срабатывание при совпадении **хотя бы одного** (логика OR).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum Schedule {
    #[serde(rename_all = "camelCase")]
    Daily { hour: u8, minute: u8 },

    #[serde(rename_all = "camelCase")]
    Weekly {
        /// 1 = пн … 7 = вс (ISO)
        weekdays: Vec<u8>,
        hour: u8,
        minute: u8,
    },

    #[serde(rename_all = "camelCase")]
    Monthly {
        day_of_month: DayOfMonth,
        hour: u8,
        minute: u8,
    },

    #[serde(rename_all = "camelCase")]
    Interval {
        every: u32,
        unit: IntervalUnit,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window_from: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window_to: Option<String>,
    },

    #[serde(rename_all = "camelCase")]
    Advanced {
        /// None / пусто = каждый месяц
        #[serde(default, skip_serializing_if = "Option::is_none")]
        months: Option<Vec<u8>>,
        /// None / пусто = любой день недели
        #[serde(default, skip_serializing_if = "Option::is_none")]
        weekdays: Option<Vec<u8>>,
        /// None / пусто = любой день месяца
        #[serde(default, skip_serializing_if = "Option::is_none")]
        days_of_month: Option<Vec<DayOfMonth>>,
        hour: u8,
        minute: u8,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub name: String,
    /// Ровно один источник: файл или папка.
    pub source: String,
    pub destination: String,
    pub format: BackupFormat,
    /// Степень сжатия ZIP (0–9). Имеет смысл только при format = zip.
    #[serde(default = "default_zip_level")]
    pub zip_compression_level: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    #[serde(default)]
    pub retention: Retention,
    /// Удалить источник после успешного бэкапа.
    #[serde(default)]
    pub delete_source_after: bool,
    pub enabled: bool,
    pub created_at: String,
    pub updated_at: String,
    /// Для интервального режима и отображения «следующий запуск».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_triggered_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub job_id: String,
    pub job_name: String,
    pub started_at: String,
    pub finished_at: String,
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub versions_deleted: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub autostart: bool,
    /// Время последней проверки планировщика (для окна догона пропусков).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_schedule_check_at: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            autostart: false,
            last_schedule_check_at: None,
        }
    }
}

impl Default for Retention {
    fn default() -> Self {
        Self {
            max_age_days: None,
            max_count: None,
        }
    }
}
