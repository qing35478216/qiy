//! 公历 / 农历 / 干支换算。
//!
//! 数据表由 `scripts/gen-rust-data.mjs` 从 lunar-typescript 导出，
//! 算法按 lunar-typescript 的实现复刻（含几处反直觉的取舍）：
//! - 日柱以「正午的儒略日 - 11」取干支，23:00 之后进位到次日
//! - 年柱 `byLiChun` 只比到**日期**，月柱 exact 比到**时刻**（原库如此）

use crate::data_gen::{JIE, MONTHS, MONTH_OFF, YEAR_MAX, YEAR_MIN, YEAR_START};

// ---------------- 日期 ----------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Solar {
    pub y: i32,
    pub m: u8,
    pub d: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lunar {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub leap: bool,
}

pub fn is_leap_year(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_solar_month(y: i32, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// 公历 -> 自 1970-01-01 起的天数（Howard Hinnant 算法）
pub fn to_days(y: i32, m: u8, d: u8) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn from_days(z: i64) -> (i32, u8, u8) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    ((if m <= 2 { y + 1 } else { y }) as i32, m, d)
}

impl Solar {
    pub fn new(y: i32, m: u8, d: u8) -> Self {
        Solar { y, m, d }
    }
    pub fn days(&self) -> i64 {
        to_days(self.y, self.m, self.d)
    }
    pub fn add_days(&self, n: i64) -> Self {
        let (y, m, d) = from_days(self.days() + n);
        Solar { y, m, d }
    }
    /// 用「天 + 分钟」表示的绝对时刻，便于比较节气
    pub fn minute(&self, hour: u8, minute: u8) -> i64 {
        self.days() * 1440 + hour as i64 * 60 + minute as i64
    }
}

// ---------------- 农历 ----------------

fn year_index(ly: i32) -> Option<usize> {
    if ly < YEAR_MIN || ly > YEAR_MAX {
        None
    } else {
        Some((ly - YEAR_MIN) as usize)
    }
}

fn year_start_days(idx: usize) -> i64 {
    let s = YEAR_START[idx];
    to_days(s[0] as i32, s[1] as u8, s[2] as u8)
}

/// 某农历年的全部月份（月序, 是否闰月, 天数）
pub fn months_of_year(ly: i32) -> &'static [[u8; 3]] {
    let idx = year_index(ly).expect("lunar year out of range");
    let lo = MONTH_OFF[idx] as usize;
    let hi = MONTH_OFF[idx + 1] as usize;
    &MONTHS[lo..hi]
}

pub fn lunar_month_days(ly: i32, month: u8, leap: bool) -> u8 {
    for row in months_of_year(ly) {
        if row[0] == month && (row[1] == 1) == leap {
            return row[2];
        }
    }
    0
}

pub fn solar_to_lunar(s: Solar) -> Option<Lunar> {
    let dn = s.days();
    if dn < year_start_days(0) {
        return None;
    }
    // 找到不晚于该日的最后一个农历年
    let mut idx = 0usize;
    while idx + 1 < YEAR_START.len() && year_start_days(idx + 1) <= dn {
        idx += 1;
    }
    let ly = YEAR_MIN + idx as i32;
    let mut rem = dn - year_start_days(idx);
    for row in months_of_year(ly) {
        let days = row[2] as i64;
        if rem < days {
            return Some(Lunar {
                year: ly,
                month: row[0],
                day: (rem + 1) as u8,
                leap: row[1] == 1,
            });
        }
        rem -= days;
    }
    None
}

/// 农历转公历。闰月不存在时忽略 leap（与原库一致）。
pub fn lunar_to_solar(ly: i32, month: u8, day: u8, leap: bool) -> Option<Solar> {
    let idx = year_index(ly)?;
    let months = months_of_year(ly);
    let has_leap = months.iter().any(|r| r[0] == month && r[1] == 1);
    let target_leap = leap && has_leap;
    let mut off = 0i64;
    for r in months {
        if r[0] == month && (r[1] == 1) == target_leap {
            let (y, m, d) = from_days(year_start_days(idx) + off + day as i64 - 1);
            return Some(Solar { y, m, d });
        }
        off += r[2] as i64;
    }
    None
}

const CN_DIGITS: [&str; 10] = ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
const CN_MONTH: [&str; 12] = [
    "正", "二", "三", "四", "五", "六", "七", "八", "九", "十", "冬", "腊",
];
const CN_DAY_1: [&str; 10] = ["十", "一", "二", "三", "四", "五", "六", "七", "八", "九"];

fn cn_year(y: i32) -> String {
    y.to_string()
        .chars()
        .map(|c| CN_DIGITS[c.to_digit(10).unwrap() as usize])
        .collect()
}

fn cn_day(d: u8) -> String {
    match d {
        1..=9 => format!("初{}", CN_DAY_1[d as usize]),
        10 => "初十".to_string(),
        11..=19 => format!("十{}", CN_DAY_1[(d - 10) as usize]),
        20 => "二十".to_string(),
        21..=29 => format!("廿{}", CN_DAY_1[(d - 20) as usize]),
        _ => "三十".to_string(),
    }
}

impl Lunar {
    /// 与 lunar-typescript 的 `Lunar.toString()` 同格式：二〇〇四年腊月廿四
    pub fn text(&self) -> String {
        format!(
            "{}年{}{}月{}",
            cn_year(self.year),
            if self.leap { "闰" } else { "" },
            CN_MONTH[(self.month - 1) as usize],
            cn_day(self.day)
        )
    }
}

// ---------------- 干支 ----------------

pub const STEMS: [&str; 10] = ["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"];
pub const BRANCHES: [&str; 12] = [
    "子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GanZhi {
    pub stem: u8,
    pub branch: u8,
}

impl GanZhi {
    pub fn text(&self) -> String {
        format!("{}{}", STEMS[self.stem as usize], BRANCHES[self.branch as usize])
    }
}

/// 公元年 -> 干支（公元 4 年为甲子）
pub fn year_gz(year: i32) -> GanZhi {
    let y = year as i64 - 4;
    GanZhi {
        stem: y.rem_euclid(10) as u8,
        branch: y.rem_euclid(12) as u8,
    }
}

/// 日柱：正午儒略日 - 11 取干支
pub fn day_gz(d: Solar) -> GanZhi {
    let n = d.days() + 2_440_577;
    GanZhi {
        stem: n.rem_euclid(10) as u8,
        branch: n.rem_euclid(12) as u8,
    }
}

/// 五虎遁：年干 -> 寅月天干
pub const TIGER: [u8; 10] = [2, 4, 6, 8, 0, 2, 4, 6, 8, 0];

#[derive(Clone, Copy, Debug, Default)]
pub struct Pillars {
    pub yearly: GanZhi,
    pub monthly: GanZhi,
    pub daily: GanZhi,
    pub hourly: GanZhi,
}

/// 时辰序号 -> 用于排盘的时刻（与原库一致：ti*2-1 点 30 分，丑时=1:30）
pub fn time_hour(time_index: u8) -> u8 {
    if time_index == 0 {
        0
    } else {
        time_index * 2 - 1
    }
}

/// 某个干支年第 i 个节（0=立春/寅月）的绝对时刻
pub fn jie_minute(gz_year: i32, i: usize) -> Option<i64> {
    if gz_year < YEAR_MIN || gz_year > YEAR_MAX {
        return None;
    }
    let row = JIE[((gz_year - YEAR_MIN) as usize) * 12 + i];
    Some(Solar::new(row[0] as i32, row[1] as u8, row[2] as u8).minute(row[3] as u8, row[4] as u8))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Divide {
    Normal,
    Exact,
}

/// 年柱（独立函数：原库不同星曜会分别用 yearDivide / horoscopeDivide 取年支）
pub fn year_pillar(s: Solar, _time_index: u8, divide: Divide) -> GanZhi {
    let lunar = solar_to_lunar(s).unwrap_or(Lunar {
        year: s.y,
        month: 1,
        day: 1,
        leap: false,
    });
    match divide {
        Divide::Normal => year_gz(lunar.year),
        Divide::Exact => {
            // 原库 `getYearGanByLiChun` 只比到日期
            let lichun_day = jie_minute(s.y, 0).map(|m| m / 1440).unwrap_or(i64::MIN);
            year_gz(if s.days() >= lichun_day { s.y } else { s.y - 1 })
        }
    }
}

/// 四柱。
///
/// `year_divide` 控制年柱用农历年还是立春（日期级），
/// `month_divide` 控制月柱用农历月还是节气（时刻级）——与原库的粒度差异保持一致。
pub fn pillars(s: Solar, time_index: u8, year_divide: Divide, month_divide: Divide) -> Pillars {
    let lunar = solar_to_lunar(s).unwrap_or(Lunar {
        year: s.y,
        month: 1,
        day: 1,
        leap: false,
    });
    let hour = time_hour(time_index);
    let minute = 30u8;
    let now = s.minute(hour, minute);

    let y_gz = year_pillar(s, time_index, year_divide);

    // 月柱 exact 分支用的是「时刻级立春」的年干，与年柱的日期级口径不同
    let lichun_stem = {
        let lm = jie_minute(s.y, 0).unwrap_or(i64::MAX);
        year_gz(if now >= lm { s.y } else { s.y - 1 }).stem
    };

    let monthly = match month_divide {
        Divide::Normal => {
            let fix_leap = if lunar.leap && lunar.day > 15 { 1 } else { 0 };
            let m = lunar.month as i32 - 1 + fix_leap;
            GanZhi {
                stem: (TIGER[y_gz.stem as usize] as i32 + m).rem_euclid(10) as u8,
                branch: (2 + m).rem_euclid(12) as u8,
            }
        }
        Divide::Exact => {
            let mut best = (-1i32, 0usize);
            for y in (s.y - 1)..=(s.y + 1) {
                for i in 0..12 {
                    if let Some(m) = jie_minute(y, i) {
                        if m <= now && (y, i) > (best.0, best.1) {
                            best = (y, i);
                        }
                    }
                }
            }
            let m = best.1 as i32;
            GanZhi {
                stem: (TIGER[lichun_stem as usize] as i32 + m).rem_euclid(10) as u8,
                branch: (2 + m).rem_euclid(12) as u8,
            }
        }
    };

    // 日柱：23:00 起算次日
    let mut daily = day_gz(s);
    if hour >= 23 {
        daily.stem = (daily.stem + 1) % 10;
        daily.branch = (daily.branch + 1) % 12;
    }
    let hour_branch = time_index % 12;
    let hourly = GanZhi {
        stem: ((daily.stem % 5) * 2 + hour_branch) % 10,
        branch: hour_branch,
    };

    Pillars {
        yearly: y_gz,
        monthly,
        daily,
        hourly,
    }
}

/// 星座（与 lunar-typescript 的 getXingZuo 同边界）
pub fn xingzuo(s: Solar) -> &'static str {
    // 每个公历月内的星座序号，以及该月星座的起始日
    const SIGN_OF_MONTH: [&str; 12] = [
        "水瓶", "双鱼", "白羊", "金牛", "双子", "巨蟹", "狮子", "处女", "天秤", "天蝎", "射手", "摩羯",
    ];
    const START_DAY: [u8; 12] = [20, 19, 21, 20, 21, 22, 23, 23, 23, 24, 23, 22];
    let m = s.m as usize;
    if s.d >= START_DAY[m - 1] {
        SIGN_OF_MONTH[m - 1]
    } else if m == 1 {
        "摩羯"
    } else {
        SIGN_OF_MONTH[m - 2]
    }
}
