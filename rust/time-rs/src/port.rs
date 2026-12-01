//! The Rust port of `src/time.js`.
//!
//! 日期运算手写（不引 chrono），并复刻 JS `Date.UTC` 的几处特殊语义：
//! - 年份 0-99 视为 1900+year
//! - 月/日越界时自动进位（`Date.UTC(y, 12, 1)` 等于下一年 1 月）
//!
//! 这些细节由 record 生成的用例覆盖，diff 逐条比对。

#![forbid(unsafe_code)]

use crate::js;
use serde_json::{Value, json};

// ---------------- 日期工具 ----------------

/// JS `Date.UTC` 的年份语义：0-99 映射到 1900-1999。
fn norm_year(year: f64) -> i64 {
    let v = year as i64;
    if (0..=99).contains(&v) { 1900 + v } else { v }
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// 月份越界时进位（对应 `Date.UTC` 的行为）。
fn normalize_ym(y: i64, m: i64) -> (i64, i64) {
    let m0 = m - 1;
    (y + m0.div_euclid(12), m0.rem_euclid(12) + 1)
}

/// 公历 -> 纪元日（Howard Hinnant 算法）。`d` 允许越界，自然进位。
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let (y, m) = normalize_ym(y, m);
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 纪元日 -> 公历 (y, m, d)
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// JS Date 能表示的最大毫秒数（±100,000,000 天），超出即 Invalid Date。
const MAX_DATE_MS: f64 = 8.64e15;

/// 等价于 `Date.UTC(y, month0, d, h, mi)`：**month0 是 0-based**，
/// 参数非有限或结果超出 Date 范围时返回 NaN（与 JS 一致）。
fn utc_ms(y: f64, month0: f64, d: f64, h: f64, mi: f64) -> f64 {
    if !y.is_finite() || !month0.is_finite() || !d.is_finite() || !h.is_finite() || !mi.is_finite()
    {
        return f64::NAN;
    }
    let yy = norm_year(y);
    if !(-271_821..=275_760).contains(&yy) {
        return f64::NAN;
    }
    let days = days_from_civil(yy, month0 as i64 + 1, d as i64) as f64;
    let ms = days * 86_400_000.0 + (h as i64) as f64 * 3_600_000.0 + (mi as i64) as f64 * 60_000.0;
    if ms.abs() > MAX_DATE_MS { f64::NAN } else { ms }
}

/// JS `Number(x.toFixed(2))`
fn fixed2(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    format!("{:.2}", x).parse::<f64>().unwrap_or(x)
}

// ---------------- 移植函数 ----------------

/// Port of `hourToTimeIndex` (`src/time.js:28`).
pub fn hour_to_time_index(hour: f64) -> Result<serde_json::Value, String> {
    if !hour.is_finite() || hour.fract() != 0.0 || hour < 0.0 || hour > 23.0 {
        return Err(format!(
            "hour 必须是 0-23 的整数，收到 {}",
            js::number_to_string(hour)
        ));
    }
    let index = if hour == 23.0 {
        12.0
    } else {
        ((hour + 1.0) / 2.0).floor()
    };
    Ok(js::number(index))
}

/// Port of `timeIndexToStartHour` (`src/time.js:40`).
pub fn time_index_to_start_hour(time_index: f64) -> Result<serde_json::Value, String> {
    let hour = if time_index == 0.0 {
        0.0
    } else if time_index == 12.0 {
        23.0
    } else {
        time_index * 2.0 - 1.0
    };
    Ok(js::number(hour))
}

/// Port of `parseDate` (`src/time.js:50`).
pub fn parse_date(date_str: serde_json::Value) -> Result<serde_json::Value, String> {
    let raw = match date_str.as_str() {
        Some(s) => s.to_string(),
        None => {
            return Err(format!(
                "date 必须是字符串，格式 YYYY-MM-DD（收到 {}）",
                date_str
            ));
        }
    };
    let text = raw.trim().to_string();

    // 对应 /^(\d{1,4})[-/.](\d{1,2})[-/.](\d{1,2})$/
    let mut parts: Vec<&str> = Vec::new();
    let mut start = 0usize;
    for (i, b) in text.bytes().enumerate() {
        if b == b'-' || b == b'/' || b == b'.' {
            parts.push(&text[start..i]);
            start = i + 1;
        }
    }
    parts.push(&text[start..]);

    let bad = || format!("date 格式不正确：{}，应为 YYYY-MM-DD", raw);
    if parts.len() != 3 {
        return Err(bad());
    }
    let limits = [4usize, 2, 2];
    let mut nums = [0i64; 3];
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || part.len() > limits[i] || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        nums[i] = part.parse::<i64>().map_err(|_| bad())?;
    }
    let (year, month, day) = (nums[0], nums[1], nums[2]);

    if !(1..=9999).contains(&year) {
        return Err(format!("date 年份超出范围 1-9999：{}", year));
    }
    if !(1..=12).contains(&month) {
        return Err(format!("date 月份不正确：{}", month));
    }
    let max_day = days_in_month(norm_year(year as f64), month);
    if day < 1 || day > max_day {
        return Err(format!("date 日期不正确：{}-{}-{}", year, month, day));
    }

    Ok(json!({ "year": year, "month": month, "day": day }))
}

/// Port of `equationOfTime` (`src/time.js:76`).
pub fn equation_of_time(year: f64, month: f64, day: f64) -> Result<serde_json::Value, String> {
    let start = utc_ms(year, 0.0, 1.0, 0.0, 0.0);
    let target = utc_ms(year, month - 1.0, day, 0.0, 0.0);
    let day_of_year = ((target - start) / 86_400_000.0).floor() + 1.0;

    let b = (2.0 * std::f64::consts::PI * (day_of_year - 81.0)) / 364.0;
    // 用 fdlibm 的移植（libm），与 V8 的 Math.sin/cos 同源，避免末位不一致
    let eot = 9.87 * libm::sin(2.0 * b) - 7.53 * libm::cos(b) - 1.5 * libm::sin(b);
    Ok(js::number(eot))
}

/// 中国 1986-1991 年夏令时区间
const CN_DST_SPANS: [(i64, &str, &str); 6] = [
    (1986, "1986-05-04", "1986-09-14"),
    (1987, "1987-04-12", "1987-09-13"),
    (1988, "1988-04-17", "1988-09-11"),
    (1989, "1989-04-16", "1989-09-17"),
    (1990, "1990-04-15", "1990-09-16"),
    (1991, "1991-04-14", "1991-09-15"),
];

fn parse_span(text: &str) -> (i64, i64, i64) {
    let mut it = text.split('-');
    let y = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let m = it.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    let d = it.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    (y, m, d)
}

/// Port of `isChinaDST` (`src/time.js:97`).
pub fn is_china_dst(
    year: serde_json::Value,
    month: serde_json::Value,
    day: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let (y, m, d) = match (
        js::as_number(&year),
        js::as_number(&month),
        js::as_number(&day),
    ) {
        (Some(y), Some(m), Some(d)) => (y, m, d),
        _ => return Ok(Value::Bool(false)),
    };
    let key = utc_ms(y, m - 1.0, d, 0.0, 0.0);

    let span = CN_DST_SPANS.iter().find(|(sy, _, _)| *sy == y as i64);
    let (_, start_text, end_text) = match span {
        Some(s) => *s,
        None => return Ok(Value::Bool(false)),
    };
    let (sy, sm, sd) = parse_span(start_text);
    let (ey, em, ed) = parse_span(end_text);
    let start = utc_ms(sy as f64, (sm - 1) as f64, sd as f64, 0.0, 0.0);
    let end = utc_ms(ey as f64, (em - 1) as f64, ed as f64, 0.0, 0.0);
    Ok(Value::Bool(key >= start && key <= end))
}

/// Port of `toTrueSolarTime` (`src/time.js:123`).
pub fn to_true_solar_time(arg0: serde_json::Value) -> Result<serde_json::Value, String> {
    // 只有 null 在解构时抛 TypeError；数字/数组会被包装成对象，只是取不到字段
    if arg0.is_null() {
        return Err(
            "TypeError: Cannot destructure property 'longitude' of 'object null' as it is null."
                .into(),
        );
    }

    let opt = |key: &str| arg0.get(key).cloned();
    let num = |key: &str| opt(key).as_ref().and_then(js::as_number);

    let longitude = match num("longitude") {
        Some(v) => v,
        None => {
            return Err(format!(
                "longitude 必须是 -180 到 180 之间的数字，收到 {}",
                opt("longitude")
                    .as_ref()
                    .and_then(js::as_number)
                    .map(js::number_to_string)
                    .unwrap_or_else(|| "undefined".into())
            ));
        }
    };
    if !(-180.0..=180.0).contains(&longitude) {
        return Err(format!(
            "longitude 必须是 -180 到 180 之间的数字，收到 {}",
            js::number_to_string(longitude)
        ));
    }

    let standard_meridian = num("standardMeridian").unwrap_or(120.0);
    let dst_adjust = opt("dstAdjust")
        .map(|v| v.as_bool().unwrap_or(false))
        .unwrap_or(false);

    let parsed = parse_date(opt("dateStr").unwrap_or(Value::Null))?;
    let year = parsed.get("year").and_then(|v| v.as_i64()).unwrap_or(0);
    let month = parsed.get("month").and_then(|v| v.as_i64()).unwrap_or(1);
    let day = parsed.get("day").and_then(|v| v.as_i64()).unwrap_or(1);

    let hour = match num("hour") {
        Some(v) if v.is_finite() => v,
        _ => return Err("Invalid time value".into()),
    };
    let minute = num("minute").unwrap_or(0.0);

    let longitude_offset = (longitude - standard_meridian) * 4.0;
    let eot = equation_of_time(year as f64, month as f64, day as f64)
        .ok()
        .and_then(|v| js::as_number(&v))
        .unwrap_or(0.0);
    let dst_offset = if dst_adjust {
        let hit = is_china_dst(
            js::number(year as f64),
            js::number(month as f64),
            js::number(day as f64),
        )
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
        if hit { -60.0 } else { 0.0 }
    } else {
        0.0
    };

    let total_offset_minutes = longitude_offset + eot + dst_offset;

    let base = utc_ms(year as f64, (month - 1) as f64, day as f64, hour, minute);
    if !base.is_finite() {
        return Err("Invalid time value".into());
    }
    let shift_ms = js::math_round(total_offset_minutes * 60.0) * 1000.0;
    let shifted = (base + shift_ms) as i64;

    let days = shifted.div_euclid(86_400_000);
    let rest = shifted.rem_euclid(86_400_000);
    let (ry, rm, rd) = civil_from_days(days);
    let rh = rest / 3_600_000;
    let rmi = (rest % 3_600_000) / 60_000;

    let result_date = format!("{:04}-{:02}-{:02}", ry, rm, rd);
    let origin_date = format!("{:04}-{:02}-{:02}", year, month, day);

    Ok(json!({
        "dateStr": result_date,
        "hour": js::number(rh as f64),
        "minute": js::number(rmi as f64),
        "totalOffsetMinutes": js::number(fixed2(total_offset_minutes)),
        "crossedDay": result_date != origin_date,
        "breakdown": {
            "longitudeOffset": js::number(fixed2(longitude_offset)),
            "equationOfTime": js::number(fixed2(eot)),
            "dstOffset": js::number(dst_offset),
            "standardMeridian": js::number(standard_meridian),
            "longitude": js::number(longitude),
        }
    }))
}
