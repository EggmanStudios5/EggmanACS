use std::collections::BTreeSet;

use chrono::{DateTime, Datelike, NaiveTime, Utc};
use chrono_tz::Tz;

use crate::error::AppError;

pub fn normalize_days_of_week(raw: &str) -> Result<String, AppError> {
    let mut days = BTreeSet::new();
    for token in raw.split(',') {
        let t = token.trim().to_ascii_lowercase();
        if t.is_empty() {
            continue;
        }
        let day_num: u32 = match t.as_str() {
            "1" | "mon" | "monday" => 1,
            "2" | "tue" | "tuesday" => 2,
            "3" | "wed" | "wednesday" => 3,
            "4" | "thu" | "thursday" => 4,
            "5" | "fri" | "friday" => 5,
            "6" | "sat" | "saturday" => 6,
            "7" | "sun" | "sunday" => 7,
            _ => {
                return Err(AppError::BadRequest(format!(
                    "Invalid day_of_week token '{token}'; use 1..7 or mon..sun"
                )))
            }
        };
        days.insert(day_num);
    }

    if days.is_empty() {
        return Err(AppError::BadRequest(
            "days_of_week must contain at least one day".to_string(),
        ));
    }

    let joined = days
        .into_iter()
        .map(|d| d.to_string())
        .collect::<Vec<_>>()
        .join(",");
    Ok(joined)
}

pub fn validate_hhmm(raw: &str) -> Result<NaiveTime, AppError> {
    let trimmed = raw.trim();
    if trimmed.len() != 5 {
        return Err(AppError::BadRequest(format!(
            "Time '{trimmed}' must be in HH:MM 24-hour format"
        )));
    }
    NaiveTime::parse_from_str(trimmed, "%H:%M").map_err(|_| {
        AppError::BadRequest(format!(
            "Time '{trimmed}' must be in HH:MM 24-hour format"
        ))
    })
}

pub fn validate_timezone(raw: &str) -> Result<Tz, AppError> {
    raw.trim()
        .parse::<Tz>()
        .map_err(|_| AppError::BadRequest(format!("Invalid IANA timezone '{raw}'")))
}

fn parse_day_set(days_of_week: &str) -> Result<Vec<u32>, AppError> {
    let mut out = Vec::new();
    for part in days_of_week.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let d = trimmed.parse::<u32>().map_err(|_| {
            AppError::Internal(format!("Invalid stored days_of_week '{days_of_week}'"))
        })?;
        out.push(d);
    }
    Ok(out)
}

pub fn is_within_schedule(
    utc_time: DateTime<Utc>,
    days_of_week: &str,
    start_time: &str,
    end_time: &str,
    timezone: &str,
) -> Result<bool, AppError> {
    let tz = validate_timezone(timezone)?;
    let start = validate_hhmm(start_time)?;
    let end = validate_hhmm(end_time)?;
    let allowed_days = parse_day_set(days_of_week)?;

    let local_dt = utc_time.with_timezone(&tz);
    let local_time = local_dt.time();
    let weekday = local_dt.weekday().number_from_monday(); // 1..=7
    let prev_weekday = if weekday == 1 { 7 } else { weekday - 1 };

    if start <= end {
        Ok(allowed_days.contains(&weekday) && local_time >= start && local_time <= end)
    } else {
        // Overnight window (e.g., 22:00 - 06:00)
        let started_today = allowed_days.contains(&weekday) && local_time >= start;
        let carried_from_yesterday = allowed_days.contains(&prev_weekday) && local_time <= end;
        Ok(started_today || carried_from_yesterday)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn normalizes_days_and_timezones() {
        assert_eq!(
            normalize_days_of_week("fri, mon, 3, mon").expect("valid"),
            "1,3,5"
        );
        assert!(normalize_days_of_week("8").is_err());
        assert!(validate_hhmm("07:30").is_ok());
        assert!(validate_hhmm("25:00").is_err());
        assert!(validate_timezone("Europe/Berlin").is_ok());
        assert!(validate_timezone("Mars/Olympus").is_err());
    }

    #[test]
    fn evaluates_daytime_and_overnight_windows_with_timezone() {
        // 2026-12-02 is Wednesday (ISO weekday 3)
        // 08:30 UTC -> 09:30 CET in Europe/Berlin (UTC+1 in Dec)
        let wed_morning = Utc.with_ymd_and_hms(2026, 12, 2, 8, 30, 0).unwrap();
        assert!(is_within_schedule(wed_morning, "1,2,3,4,5", "07:00", "18:00", "Europe/Berlin").unwrap());
        assert!(!is_within_schedule(wed_morning, "6,7", "07:00", "18:00", "Europe/Berlin").unwrap());
        assert!(!is_within_schedule(wed_morning, "1,2,3,4,5", "10:00", "18:00", "Europe/Berlin").unwrap());

        // Overnight window: Mon 22:00 - 06:00 -> Tue 04:00 UTC should be granted!
        // 2026-12-01 is Tuesday (weekday 2), prev_weekday is Monday (1)
        let tue_0400 = Utc.with_ymd_and_hms(2026, 12, 1, 4, 0, 0).unwrap();
        assert!(is_within_schedule(tue_0400, "1", "22:00", "06:00", "UTC").unwrap());
        assert!(!is_within_schedule(tue_0400, "2", "22:00", "06:00", "UTC").unwrap());
    }
}
