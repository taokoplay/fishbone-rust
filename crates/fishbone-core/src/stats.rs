//! Pure time-bucketing logic ported from `src/renderer/trendSeries.ts`.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};

use crate::model::TrendPoint;

/// Stable, sorted input for one trend point. `bucket` is a local date.
#[derive(Debug, Clone)]
pub struct TimedEvent {
    pub at: DateTime<Local>,
}

impl TimedEvent {
    pub fn from_iso(value: &str) -> Option<Self> {
        parse_timestamp(value).map(|at| Self { at })
    }
}

/// Parse the timestamps the Electron app writes.
///
/// Most rows are UTC ISO-8601 (`2026-12-01T10:53:49.173Z`), some carry an
/// offset (`+08:00`). Accept both, and a bare SQLite timestamp as a fallback.
pub fn parse_timestamp(value: &str) -> Option<DateTime<Local>> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(value) {
        return Some(dt.with_timezone(&Local));
    }
    for format in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(value, format) {
            return Local.from_local_datetime(&naive).single();
        }
        if let Ok(date) = NaiveDate::parse_from_str(value, format) {
            return date
                .and_hms_opt(0, 0, 0)
                .and_then(|n| Local.from_local_datetime(&n).single());
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildTrendInput {
    pub req_created: Vec<String>,
    pub bug_created: Vec<String>,
    pub ins_created: Vec<String>,
    pub req_done: Vec<String>,
    pub bug_verified: Vec<String>,
    /// Window size: 7 / 14 / 30 / 90. Anything else falls back to 14.
    pub window_days: u32,
}

fn day_key(date: NaiveDate) -> String {
    format!("{}-{}-{}", date.year(), date.month0(), date.day())
}

fn count_by_day(
    values: &[String],
    now: DateTime<Local>,
) -> std::collections::HashMap<NaiveDate, i64> {
    let mut out = std::collections::HashMap::new();
    let _ = now;
    for value in values {
        if let Some(event) = TimedEvent::from_iso(value) {
            *out.entry(event.at.date_naive()).or_insert(0) += 1;
        }
    }
    out
}

fn window_and_bucket(window_days: u32) -> (u32, u32) {
    let days = match window_days {
        7 | 14 | 30 | 90 => window_days,
        _ => 14,
    };
    let bucket = if days > 30 { 7 } else { 1 };
    (days, bucket)
}

fn bucket_count(days: u32, bucket: u32) -> u32 {
    days.div_ceil(bucket)
}

/// Mirrors `buildTrendSeries` from the Electron client: 7/14/30 days are daily
/// buckets, 90 days are weekly buckets ending today, oldest point first.
pub fn build_created(points: &BuildTrendInput, now: DateTime<Local>) -> Vec<TrendPoint> {
    let (days, bucket) = window_and_bucket(points.window_days);
    let req = count_by_day(&points.req_created, now);
    let bug = count_by_day(&points.bug_created, now);
    let ins = count_by_day(&points.ins_created, now);
    let today = now.date_naive();
    let mut out = Vec::with_capacity(bucket_count(days, bucket) as usize);

    for index in (0..bucket_count(days, bucket)).rev() {
        let newest_offset = index * bucket;
        let oldest_offset = ((index + 1) * bucket - 1).min(days - 1);
        let oldest = today - Duration::days(oldest_offset as i64);
        let mut point = TrendPoint {
            key: if bucket == 1 {
                day_key(oldest)
            } else {
                format!("w-{}", day_key(oldest))
            },
            label: format!("{}/{}", oldest.month(), oldest.day()),
            ..Default::default()
        };
        for offset in newest_offset..=oldest_offset {
            let date = today - Duration::days(offset as i64);
            point.req += req.get(&date).copied().unwrap_or(0);
            point.bug += bug.get(&date).copied().unwrap_or(0);
            point.ins += ins.get(&date).copied().unwrap_or(0);
        }
        out.push(point);
    }
    out
}

pub fn build_completed(points: &BuildTrendInput, now: DateTime<Local>) -> Vec<TrendPoint> {
    let (days, bucket) = window_and_bucket(points.window_days);
    let req = count_by_day(&points.req_done, now);
    let bug = count_by_day(&points.bug_verified, now);
    let today = now.date_naive();
    let mut out = Vec::with_capacity(bucket_count(days, bucket) as usize);

    for index in (0..bucket_count(days, bucket)).rev() {
        let newest_offset = index * bucket;
        let oldest_offset = ((index + 1) * bucket - 1).min(days - 1);
        let oldest = today - Duration::days(oldest_offset as i64);
        let mut point = TrendPoint {
            key: if bucket == 1 {
                day_key(oldest)
            } else {
                format!("w-{}", day_key(oldest))
            },
            label: format!("{}/{}", oldest.month(), oldest.day()),
            ..Default::default()
        };
        for offset in newest_offset..=oldest_offset {
            let date = today - Duration::days(offset as i64);
            point.req += req.get(&date).copied().unwrap_or(0);
            point.bug += bug.get(&date).copied().unwrap_or(0);
        }
        out.push(point);
    }
    out
}

/// Last 7 days (oldest first) for the KPI mini bars.
pub fn spark_last_7(values: &[String], now: DateTime<Local>) -> Vec<i64> {
    let counts = count_by_day(values, now);
    let today = now.date_naive();
    (0..7)
        .rev()
        .map(|offset| {
            counts
                .get(&(today - Duration::days(offset)))
                .copied()
                .unwrap_or(0)
        })
        .collect()
}
