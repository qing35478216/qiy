//! 运限时间轴：十二大限 × 十年流年 + 指定年份的十二流月。

use crate::calendar::{lunar_month_days, lunar_to_solar, pillars, solar_to_lunar, year_gz, Divide, Solar};
use crate::chart::{fix12, mutagens_of, Chart};

#[derive(Clone, Debug)]
pub struct YearItem {
    pub index: usize,
    pub year: i32,
    pub age: u16,
    pub gz: String,
}

#[derive(Clone, Debug)]
pub struct DecadalItem {
    pub index: usize,
    pub palace_name: &'static str,
    pub age_range: [u16; 2],
    pub year_range: [i32; 2],
    pub gz: String,
    pub years: Vec<YearItem>,
}

#[derive(Clone, Debug)]
pub struct MonthItem {
    pub index: usize,
    pub month: u8,
    pub is_leap: bool,
    pub gz: String,
    pub day_range: [u8; 2],
    pub mutagen: [&'static str; 4],
    pub stem: u8,
}

#[derive(Clone, Debug)]
pub struct Timeline {
    pub decadals: Vec<DecadalItem>,
    pub months: Vec<MonthItem>,
    pub year: i32,
}

/// 某年的十二（或十三）个流月，等价于 iztro 的 monthlyList 但只查表
pub fn months_of_year(chart: &Chart, year: i32) -> Vec<MonthItem> {
    let birth = chart.lunar;
    let hour_index = chart.pillars.hourly.branch;
    let leap_add = if birth.leap && birth.day > 15 { 1 } else { 0 };
    let yearly_branch = year_gz(year).branch as i32;

    let mut branch_to_index = [0usize; 12];
    for p in &chart.palaces {
        branch_to_index[p.branch as usize] = p.index;
    }
    let yearly_index = branch_to_index[yearly_branch as usize] as i32;

    let mut out: Vec<MonthItem> = Vec::new();
    let months = crate::calendar::months_of_year(year).to_vec();
    let mut seen: Vec<(u8, bool)> = Vec::new();
    for row in months {
        let (month, leap, last_day) = (row[0], row[1] == 1, row[2]);
        let parts: Vec<(&str, [u8; 2])> = if leap {
            vec![("first", [1, 15]), ("second", [16, last_day])]
        } else {
            vec![("normal", [1, last_day])]
        };
        for (part, day_range) in parts {
            let target_day = if part == "second" { 16 } else { 1 };
            let target = match lunar_to_solar(year, month, target_day, leap) {
                Some(d) => d,
                None => continue,
            };
            let p = pillars(target, hour_index, Divide::Normal, Divide::Normal);
            let date = solar_to_lunar(target).unwrap();
            let date_leap_add = if date.leap && date.day > 15 { 1 } else { 0 };
            let index = fix12(
                yearly_index - (birth.month as i32 + leap_add) + hour_index as i32
                    + (date.month as i32 + date_leap_add),
            );
            let key = (month, leap);
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            out.push(MonthItem {
                index,
                month,
                is_leap: leap,
                gz: p.monthly.text(),
                day_range,
                mutagen: mutagens_of(p.monthly.stem),
                stem: p.monthly.stem,
            });
        }
    }
    out
}

pub fn build(chart: &Chart, year: i32) -> Timeline {
    let birth_year = chart.lunar.year;
    let mut branch_to_index = [0usize; 12];
    for p in &chart.palaces {
        branch_to_index[p.branch as usize] = p.index;
    }

    let mut palaces: Vec<_> = chart.palaces.iter().collect();
    palaces.sort_by_key(|p| p.decadal.start);

    let mut decadals = Vec::with_capacity(12);
    for p in palaces {
        let start = p.decadal.start;
        let end = p.decadal.end;
        let mut years = Vec::new();
        for age in start..=end {
            let y = birth_year + age as i32 - 1;
            let gz = year_gz(y);
            years.push(YearItem {
                index: branch_to_index[gz.branch as usize],
                year: y,
                age,
                gz: gz.text(),
            });
        }
        decadals.push(DecadalItem {
            index: p.index,
            palace_name: p.name,
            age_range: [start, end],
            year_range: [birth_year + start as i32 - 1, birth_year + end as i32 - 1],
            gz: format!(
                "{}{}",
                crate::calendar::STEMS[p.decadal.stem as usize],
                crate::calendar::BRANCHES[p.decadal.branch as usize]
            ),
            years,
        });
    }

    let months = months_of_year(chart, year);

    Timeline {
        decadals,
        months,
        year,
    }
}

/// 某农历月的天数（给起动点用）
pub fn _month_days(s: Solar) -> u8 {
    let l = solar_to_lunar(s).unwrap();
    lunar_month_days(l.year, l.month, l.leap)
}
