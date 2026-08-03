use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday};

use crate::models::{DayOfMonth, IntervalUnit, Schedule};

/// Парсинг ISO-подобной метки времени `YYYY-MM-DDTHH:MM:SS`.
pub fn parse_local(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()
}

pub fn format_local(dt: NaiveDateTime) -> String {
    dt.format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn weekday_iso(wd: Weekday) -> u8 {
    match wd {
        Weekday::Mon => 1,
        Weekday::Tue => 2,
        Weekday::Wed => 3,
        Weekday::Thu => 4,
        Weekday::Fri => 5,
        Weekday::Sat => 6,
        Weekday::Sun => 7,
    }
}

fn last_day_of_month(year: i32, month: u32) -> u32 {
    NaiveDate::from_ymd_opt(
        if month == 12 { year + 1 } else { year },
        if month == 12 { 1 } else { month + 1 },
        1,
    )
    .unwrap()
    .pred_opt()
    .unwrap()
    .day()
}

fn day_matches(dom: &DayOfMonth, date: NaiveDate) -> bool {
    if dom.is_last() {
        date.day() == last_day_of_month(date.year(), date.month())
    } else if let Some(n) = dom.number() {
        date.day() == n as u32
    } else {
        false
    }
}

fn parse_hhmm(s: &str) -> Option<(u32, u32)> {
    let parts: Vec<_> = s.trim().split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    let h: u32 = parts[0].parse().ok()?;
    let m: u32 = parts[1].parse().ok()?;
    if h > 23 || m > 59 {
        return None;
    }
    Some((h, m))
}

fn in_window(dt: NaiveDateTime, from: &Option<String>, to: &Option<String>) -> bool {
    let (Some(from_s), Some(to_s)) = (from, to) else {
        return true;
    };
    let (Some((fh, fm)), Some((th, tm))) = (parse_hhmm(from_s), parse_hhmm(to_s)) else {
        return true;
    };
    let t = dt.time();
    let from_t = NaiveTime::from_hms_opt(fh, fm, 0).unwrap();
    let to_t = NaiveTime::from_hms_opt(th, tm, 0).unwrap();
    if from_t <= to_t {
        t >= from_t && t <= to_t
    } else {
        t >= from_t || t <= to_t
    }
}

fn calendar_matches(schedule: &Schedule, date: NaiveDate) -> bool {
    match schedule {
        Schedule::Daily { .. } => true,
        Schedule::Weekly { weekdays, .. } => weekdays.contains(&weekday_iso(date.weekday())),
        Schedule::Monthly { day_of_month, .. } => day_matches(day_of_month, date),
        Schedule::Advanced {
            months,
            weekdays,
            days_of_month,
            ..
        } => {
            if let Some(ms) = months {
                if !ms.is_empty() && !ms.contains(&(date.month() as u8)) {
                    return false;
                }
            }
            let wd_ok = match weekdays {
                Some(ws) if !ws.is_empty() => ws.contains(&weekday_iso(date.weekday())),
                _ => false,
            };
            let dom_ok = match days_of_month {
                Some(ds) if !ds.is_empty() => ds.iter().any(|d| day_matches(d, date)),
                _ => false,
            };
            let wd_any = weekdays.as_ref().map(|w| !w.is_empty()).unwrap_or(false);
            let dom_any = days_of_month
                .as_ref()
                .map(|d| !d.is_empty())
                .unwrap_or(false);
            match (wd_any, dom_any) {
                (false, false) => true,
                (true, false) => wd_ok,
                (false, true) => dom_ok,
                (true, true) => wd_ok || dom_ok,
            }
        }
        Schedule::Interval { .. } => false,
    }
}

fn fixed_time(schedule: &Schedule) -> Option<(u8, u8)> {
    match schedule {
        Schedule::Daily { hour, minute }
        | Schedule::Weekly { hour, minute, .. }
        | Schedule::Monthly { hour, minute, .. }
        | Schedule::Advanced { hour, minute, .. } => Some((*hour, *minute)),
        Schedule::Interval { .. } => None,
    }
}

fn minute_floor(dt: NaiveDateTime) -> NaiveDateTime {
    dt.date()
        .and_hms_opt(dt.hour(), dt.minute(), 0)
        .unwrap_or(dt)
}

/// Первый слот расписания строго после `after`.
pub fn next_run_after(
    schedule: &Schedule,
    after: NaiveDateTime,
    last_triggered: Option<NaiveDateTime>,
) -> Option<NaiveDateTime> {
    if let Schedule::Interval {
        every,
        unit,
        window_from,
        window_to,
    } = schedule
    {
        if *every == 0 {
            return None;
        }
        let interval = match unit {
            IntervalUnit::Minutes => Duration::minutes(*every as i64),
            IntervalUnit::Hours => Duration::hours(*every as i64),
        };
        let mut candidate = match last_triggered {
            Some(last) => last + interval,
            None => after + interval,
        };
        if candidate <= after {
            candidate = after + Duration::minutes(1);
        }
        candidate = minute_floor(candidate);

        for _ in 0..(60 * 24 * 60) {
            if candidate > after && in_window(candidate, window_from, window_to) {
                return Some(candidate);
            }
            candidate += Duration::minutes(1);
        }
        return None;
    }

    let (hour, minute) = fixed_time(schedule)?;
    let mut cursor = minute_floor(after) + Duration::minutes(1);

    for _ in 0..(60 * 24 * 366 * 2) {
        if calendar_matches(schedule, cursor.date())
            && cursor.hour() == hour as u32
            && cursor.minute() == minute as u32
        {
            return Some(cursor);
        }
        cursor += Duration::minutes(1);
    }
    None
}

/// Есть ли непройденный слот, попадающий в окно `(window_from, window_to]`.
///
/// Учитывает `last_triggered`: слоты ≤ last_triggered считаются уже выполненными.
/// Так догоняются пропуски, пока приложение/ПК были выключены
/// (`window_from` = время прошлой проверки планировщика).
pub fn is_due_in_window(
    schedule: &Schedule,
    window_from: NaiveDateTime,
    window_to: NaiveDateTime,
    last_triggered: Option<NaiveDateTime>,
) -> bool {
    if window_to <= window_from {
        return false;
    }

    // Ищем следующий слот после последнего запуска (или после начала окна).
    let search_after = match last_triggered {
        Some(last) => last,
        None => window_from,
    };

    let Some(next) = next_run_after(schedule, search_after, last_triggered) else {
        return false;
    };

    // Слот должен попасть не позже конца текущего окна проверки.
    // Если next оказался ещё до window_from (редкий случай), он всё равно «должен»
    // был выполниться — догоняем, пока next <= window_to.
    next <= window_to
}

pub fn next_run_iso(schedule: &Schedule, last_triggered_iso: Option<&str>) -> Option<String> {
    let after = Local::now().naive_local();
    let last = last_triggered_iso.and_then(parse_local);
    next_run_after(schedule, after, last).map(format_local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Schedule;

    #[test]
    fn daily_next() {
        let s = Schedule::Daily {
            hour: 10,
            minute: 0,
        };
        let after = NaiveDate::from_ymd_opt(2026, 8, 1)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        let next = next_run_after(&s, after, None).unwrap();
        assert_eq!(next.hour(), 10);
        assert_eq!(next.day(), 1);
    }

    #[test]
    fn due_when_slot_between_checks() {
        let s = Schedule::Daily {
            hour: 10,
            minute: 0,
        };
        let from = NaiveDate::from_ymd_opt(2026, 8, 2)
            .unwrap()
            .and_hms_opt(9, 59, 50)
            .unwrap();
        let to = NaiveDate::from_ymd_opt(2026, 8, 2)
            .unwrap()
            .and_hms_opt(10, 0, 5)
            .unwrap();
        assert!(is_due_in_window(&s, from, to, None));
    }

    #[test]
    fn due_catches_up_after_downtime() {
        let s = Schedule::Daily {
            hour: 10,
            minute: 0,
        };
        // Проверка была 2 дня назад; слот сегодня в 10:00 пропущен.
        let from = NaiveDate::from_ymd_opt(2026, 7, 31)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let to = NaiveDate::from_ymd_opt(2026, 8, 2)
            .unwrap()
            .and_hms_opt(15, 0, 0)
            .unwrap();
        let last = NaiveDate::from_ymd_opt(2026, 7, 31)
            .unwrap()
            .and_hms_opt(10, 0, 30)
            .unwrap();
        assert!(is_due_in_window(&s, from, to, Some(last)));
    }

    #[test]
    fn not_due_before_slot() {
        let s = Schedule::Daily {
            hour: 10,
            minute: 0,
        };
        let from = NaiveDate::from_ymd_opt(2026, 8, 2)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        let to = NaiveDate::from_ymd_opt(2026, 8, 2)
            .unwrap()
            .and_hms_opt(9, 0, 10)
            .unwrap();
        assert!(!is_due_in_window(&s, from, to, None));
    }

    #[test]
    fn not_due_if_already_ran_slot() {
        let s = Schedule::Daily {
            hour: 10,
            minute: 0,
        };
        let from = NaiveDate::from_ymd_opt(2026, 8, 2)
            .unwrap()
            .and_hms_opt(9, 59, 50)
            .unwrap();
        let to = NaiveDate::from_ymd_opt(2026, 8, 2)
            .unwrap()
            .and_hms_opt(10, 0, 20)
            .unwrap();
        let last = NaiveDate::from_ymd_opt(2026, 8, 2)
            .unwrap()
            .and_hms_opt(10, 0, 5)
            .unwrap();
        assert!(!is_due_in_window(&s, from, to, Some(last)));
    }

    #[test]
    fn interval_due_after_period() {
        let s = Schedule::Interval {
            every: 30,
            unit: IntervalUnit::Minutes,
            window_from: None,
            window_to: None,
        };
        let last = NaiveDate::from_ymd_opt(2026, 8, 2)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap();
        let from = last + Duration::minutes(29);
        let to = last + Duration::minutes(31);
        assert!(is_due_in_window(&s, from, to, Some(last)));
    }
}
