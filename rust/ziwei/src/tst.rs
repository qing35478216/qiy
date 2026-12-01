//! 真太阳时校正：钟表时间 + (经度 - 标准经线) × 4 分钟 + 均时差。

use crate::calendar::{from_days, to_days, Solar};

/// 均时差（分钟），NOAA 近似公式，全年误差约 ±0.5 分钟
fn equation_of_time(y: i32, m: u8, d: u8) -> f64 {
    let doy = (to_days(y, m, d) - to_days(y, 1, 1)) as f64 + 1.0;
    let b = 2.0 * std::f64::consts::PI * (doy - 81.0) / 364.0;
    9.87 * (2.0 * b).sin() - 7.53 * b.cos() - 1.5 * b.sin()
}

/// 中国 1986-1991 年夏令时区间
fn is_china_dst(y: i32, m: u8, d: u8) -> bool {
    let span: Option<(&str, &str)> = match y {
        1986 => Some(("1986-05-04", "1986-09-14")),
        1987 => Some(("1987-04-12", "1987-09-13")),
        1988 => Some(("1988-04-17", "1988-09-11")),
        1989 => Some(("1989-04-16", "1989-09-17")),
        1990 => Some(("1990-04-15", "1990-09-16")),
        1991 => Some(("1991-04-14", "1991-09-15")),
        _ => None,
    };
    let Some((s, e)) = span else { return false };
    let key = to_days(y, m, d);
    key >= parse_ymd(s) && key <= parse_ymd(e)
}

fn parse_ymd(s: &str) -> i64 {
    let p: Vec<i64> = s.split('-').filter_map(|x| x.parse().ok()).collect();
    to_days(p[0] as i32, p[1] as u8, p[2] as u8)
}

pub struct Adjusted {
    pub date: Solar,
    pub hour: u8,
    pub minute: u8,
    pub total_offset: f64,
    pub longitude_offset: f64,
    pub eot: f64,
    pub dst_offset: i32,
    pub crossed_day: bool,
}

pub fn adjust(
    longitude: f64,
    standard_meridian: f64,
    dst_adjust: bool,
    date: Solar,
    hour: u8,
    minute: u8,
) -> Result<Adjusted, String> {
    if !(-180.0..=180.0).contains(&longitude) {
        return Err(format!("longitude 必须是 -180 到 180 之间的数字，收到 {longitude}"));
    }
    let longitude_offset = (longitude - standard_meridian) * 4.0;
    let eot = equation_of_time(date.y, date.m, date.d);
    let dst_offset = if dst_adjust && is_china_dst(date.y, date.m, date.d) {
        -60
    } else {
        0
    };
    let total = longitude_offset + eot + dst_offset as f64;
    // 以秒为单位加减，和原库 Math.round(total * 60) 秒一致
    let base_seconds = to_days(date.y, date.m, date.d) * 86400 + hour as i64 * 3600 + minute as i64 * 60;
    let shifted = base_seconds + (total * 60.0).round() as i64;
    let days = shifted.div_euclid(86400);
    let rem = shifted.rem_euclid(86400);
    let (y, m, d) = from_days(days);
    Ok(Adjusted {
        date: Solar::new(y, m, d),
        hour: (rem / 3600) as u8,
        minute: ((rem % 3600) / 60) as u8,
        total_offset: total,
        longitude_offset,
        eot,
        dst_offset,
        crossed_day: days != to_days(date.y, date.m, date.d),
    })
}

/// JS 的 Number(x.toFixed(2))：保留两位，整数则输出整数
pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
