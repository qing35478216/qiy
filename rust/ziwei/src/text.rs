//! 完整盘面文本：对齐文墨天机的导出层级，给 AI 读、也给人复制。

use crate::calendar::{BRANCHES, STEMS};
use crate::chart::{mutagens_of, t, Chart};
use crate::horoscope::{Horoscope, ScopeInfo};
use crate::json::TIME_RANGE_CHART;
use crate::timeline::Timeline;

const KINDS: [&str; 4] = ["禄", "权", "科", "忌"];
const WEEKDAYS: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
const CN_MONTHS: [&str; 12] = [
    "正月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "冬月", "腊月",
];

fn mutagen_text(names: &[&'static str; 4]) -> String {
    let mut parts = Vec::new();
    for (i, name) in names.iter().enumerate() {
        if !name.is_empty() {
            parts.push(format!("{}{}", t(name), KINDS[i]));
        }
    }
    parts.join(" ")
}

/// 从「二〇〇四年腊月廿四」里取出「腊月」
fn cn_month(lunar_text: &str) -> String {
    let chars: Vec<char> = lunar_text.chars().collect();
    let start = match chars.iter().position(|c| *c == '年') {
        Some(i) => i + 1,
        None => return String::new(),
    };
    let mut out = String::new();
    for c in &chars[start..] {
        out.push(*c);
        if *c == '月' {
            break;
        }
    }
    out
}

fn star_text(star: &crate::chart::Star, palace: &crate::chart::Palace, opposite: &crate::chart::Palace) -> String {
    let mut parts = vec![t(star.key).to_string()];
    if let Some(b) = star.brightness {
        if !b.is_empty() {
            parts.push(format!("[{}]", t(b)));
        }
    }
    if let Some(m) = star.mutagen {
        if !m.is_empty() {
            parts.push(format!("[生年{}]", t(m)));
        }
    }
    let own = mutagens_of(palace.stem);
    if let Some(i) = own.iter().position(|k| *k == star.key) {
        parts.push(format!("[↓{}]", KINDS[i]));
    }
    let other = mutagens_of(opposite.stem);
    if let Some(i) = other.iter().position(|k| *k == star.key) {
        parts.push(format!("[↑{}]", KINDS[i]));
    }
    parts.concat()
}

/// 运限干支：未起运时原库直接拼未翻译的 'jia'/'zi'
fn scope_gz(s: &ScopeInfo) -> String {
    let stem = match s.stem_raw {
        Some(r) => r.to_string(),
        None => STEMS[s.heavenly_stem as usize].to_string(),
    };
    let branch = match s.branch_raw {
        Some(r) => r.to_string(),
        None => BRANCHES[s.earthly_branch as usize].to_string(),
    };
    format!("{stem}{branch}")
}

fn host_name(chart: &Chart, index: i32) -> &'static str {
    if (0..12).contains(&index) {
        t(chart.palaces[index as usize].name)
    } else {
        ""
    }
}

fn scope_line(label: &str, s: &ScopeInfo, chart: &Chart, extra: &str) -> String {
    format!(
        "│ ├{} : {}{} · 落本命{}宫 · 四化 {}",
        label,
        scope_gz(s),
        extra,
        host_name(chart, s.index),
        {
            let m = mutagen_text(&s.mutagen);
            if m.is_empty() {
                "无".to_string()
            } else {
                m
            }
        }
    )
}

pub struct Today {
    pub text: String,
    pub weekday: &'static str,
}

pub fn weekday_of(days: i64) -> &'static str {
    // 1970-01-01 是周四
    let idx = (days + 3).rem_euclid(7) as usize;
    WEEKDAYS[idx]
}

pub fn render(chart: &Chart, today: &Today, horoscope: &Horoscope, timeline: &Timeline) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push("├符号定义│ ├(↓:离心自化)│ ├(↑:向心自化，从对宫化入)".to_string());

    let lunar_text = horoscope.lunar_date.clone();
    lines.push("├当前时间（问「现在/今年/这个月」必须以本段为准，不要自己推算）".to_string());
    lines.push(format!(
        "│ ├今天 : {} {} · 农历{}",
        today.text,
        today.weekday,
        if lunar_text.is_empty() { "未知" } else { &lunar_text }
    ));
    lines.push(format!("│ ├虚岁 : {}", horoscope.nominal_age));
    let month_extra = {
        let m = cn_month(&lunar_text);
        if m.is_empty() {
            String::new()
        } else {
            format!("（{}）", m)
        }
    };
    lines.push(scope_line("大限", &horoscope.decadal, chart, ""));
    lines.push(scope_line("流年", &horoscope.yearly, chart, ""));
    lines.push(scope_line("流月", &horoscope.monthly, chart, &month_extra));
    lines.push(scope_line("流日", &horoscope.daily, chart, ""));
    lines.push(scope_line("流时", &horoscope.hourly, chart, ""));
    lines.push(format!(
        "│ └小限 : {} · 落本命{}宫",
        scope_gz(&horoscope.age),
        host_name(chart, horoscope.age.index)
    ));

    // 基本信息
    lines.push("├基本信息".to_string());
    lines.push(format!("│ ├性别 : {}", if chart.gender == crate::chart::Gender::Male { "男" } else { "女" }));
    lines.push(format!(
        "│ ├阳历 : {} {} {}",
        chart.solar_text,
        t(crate::json::TIME_NAMES[chart.time_index as usize]),
        TIME_RANGE_CHART[chart.time_index as usize]
    ));
    lines.push(format!(
        "│ ├农历时间 : {} {}",
        chart.lunar.text(),
        crate::json::TIME_NAMES[chart.time_index as usize]
    ));
    lines.push(format!(
        "│ ├四柱 : {} {} {} {}",
        chart.pillars.yearly.text(),
        chart.pillars.monthly.text(),
        chart.pillars.daily.text(),
        chart.pillars.hourly.text()
    ));
    lines.push(format!("│ ├五行局数 : {}", t(chart.five_elements)));
    let body_p = &chart.palaces[chart.body_index()];
    let soul_p = &chart.palaces[chart.soul_index()];
    lines.push(format!(
        "│ ├命主 : {} · 身主 : {} · 身宫 : {}",
        t(chart.soul_star),
        t(chart.body_star),
        t(body_p.name)
    ));
    let same = if body_p.name == soul_p.name { "（身宫同宫）" } else { "" };
    lines.push(format!(
        "│ └命宫 : {}{}{}",
        STEMS[soul_p.stem as usize],
        BRANCHES[soul_p.branch as usize],
        same
    ));

    // 十二宫
    lines.push("├命盘十二宫".to_string());
    let dec_names = horoscope.decadal.palace_names;
    let year_names = horoscope.yearly.palace_names;
    let month_names = horoscope.monthly.palace_names;

    let n = chart.palaces.len();
    for (i, palace) in chart.palaces.iter().enumerate() {
        let last = i == n - 1;
        let opposite = &chart.palaces[(palace.index + 6) % 12];
        let tag = if palace.is_body { "[身宫]" } else { "" };
        lines.push(format!(
            "│ {}{}[{}{}]{}",
            if last { "└" } else { "├" },
            t(palace.name),
            STEMS[palace.stem as usize],
            BRANCHES[palace.branch as usize],
            tag
        ));
        let majors: Vec<String> = palace.major.iter().map(|s| star_text(s, palace, opposite)).collect();
        let minors: Vec<String> = palace.minor.iter().map(|s| star_text(s, palace, opposite)).collect();
        let adjs: Vec<String> = palace
            .adj
            .iter()
            .map(|s| {
                let b = s.brightness.unwrap_or("");
                if b.is_empty() {
                    t(s.key).to_string()
                } else {
                    format!("{}[{}]", t(s.key), t(b))
                }
            })
            .collect();
        lines.push(format!("│ │ ├主星 : {}", if majors.is_empty() { "无".into() } else { majors.join(",") }));
        lines.push(format!("│ │ ├辅星 : {}", if minors.is_empty() { "无".into() } else { minors.join(",") }));
        lines.push(format!("│ │ ├小星 : {}", if adjs.is_empty() { "无".into() } else { adjs.join(",") }));
        lines.push(format!(
            "│ │ ├神煞 : 岁前星={} · 将前星={} · 十二长生={} · 博士={}",
            t(palace.suiqian),
            t(palace.jiangqian),
            t(palace.changsheng),
            t(palace.boshi)
        ));
        lines.push(format!("│ │ ├大限 : {}-{}虚岁", palace.decadal.start, palace.decadal.end));
        let ages: Vec<String> = palace.ages.iter().take(6).map(|a| format!("{}岁", a)).collect();
        lines.push(format!("│ │ ├流年 : {}", if ages.is_empty() { "无".into() } else { ages.join(",") }));
        lines.push(format!(
            "│ │ └限流 : 限·{} / 年·{} / 月·{}",
            t(dec_names[palace.index]),
            t(year_names[palace.index]),
            t(month_names[palace.index])
        ));
    }

    // 大限一览
    if !timeline.decadals.is_empty() {
        lines.push("├大限一览".to_string());
        for item in &timeline.decadals {
            let mut mz = mutagen_text(&mutagens_of(stem_of(&item.gz)));
            if mz.is_empty() {
                mz = "无".to_string();
            }
            lines.push(format!(
                "│ ├{} · 本命{}宫 · {}-{}年（{}-{}虚岁）· 大限四化 {}",
                item.gz,
                t(item.palace_name),
                item.year_range[0],
                item.year_range[1],
                item.age_range[0],
                item.age_range[1],
                mz
            ));
        }
    }

    // 当前大限的十年流年
    let current = timeline
        .decadals
        .iter()
        .find(|d| d.index as i32 == horoscope.decadal.index);
    if let Some(cur) = current {
        lines.push(format!(
            "├当前大限 {}（{}-{}虚岁）的流年",
            cur.gz, cur.age_range[0], cur.age_range[1]
        ));
        for year in &cur.years {
            let host = &chart.palaces[year.index];
            lines.push(format!(
                "│ ├{}年 {} · {}虚岁 · 流年命宫{}{}（本命{}宫）",
                year.year,
                year.gz,
                year.age,
                STEMS[host.stem as usize],
                BRANCHES[host.branch as usize],
                t(host.name)
            ));
        }
    }

    // 当前流年的十二流月
    if !timeline.months.is_empty() {
        lines.push(format!(
            "├当前流年 {}{} 的流月（按农历）",
            STEMS[horoscope.yearly.heavenly_stem as usize],
            BRANCHES[horoscope.yearly.earthly_branch as usize]
        ));
        let current_month = cn_month(&lunar_text);
        for month in &timeline.months {
            let host = &chart.palaces[month.index];
            let number = month.month;
            let base = if (1..=12).contains(&number) {
                CN_MONTHS[(number - 1) as usize]
            } else {
                ""
            };
            let name = format!("{}{}", if month.is_leap { "闰" } else { "" }, base);
            let mark = if !current_month.is_empty() && name == current_month {
                " ←当前"
            } else {
                ""
            };
            let mut mz = mutagen_text(&month.mutagen);
            if mz.is_empty() {
                mz = "无".to_string();
            }
            lines.push(format!(
                "│ ├{} · {} · 流月命宫{}{}（本命{}宫） · 四化 {}{}",
                name,
                month.gz,
                STEMS[host.stem as usize],
                BRANCHES[host.branch as usize],
                t(host.name),
                mz,
                mark
            ));
        }
    }

    lines.push("├提示 : 运限须结合本命盘看；问「这个月」用流月段，问「今年」用流年段".to_string());
    lines.join("\n")
}

fn stem_of(gz: &str) -> u8 {
    let first = gz.chars().next().unwrap_or('甲');
    STEMS
        .iter()
        .position(|s| s.chars().next() == Some(first))
        .unwrap_or(0) as u8
}
