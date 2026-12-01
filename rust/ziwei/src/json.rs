//! 盘面 -> JSON。字段名、顺序、可选字段的出现条件都对齐 iztro 的序列化结果。

use crate::calendar::{BRANCHES, STEMS};
use crate::chart::{t, Chart, Palace, Star, PALACES};
use serde_json::{json, Map, Value};

pub const TIME_NAMES: [&str; 13] = [
    "早子时", "丑时", "寅时", "卯时", "辰时", "巳时", "午时", "未时", "申时", "酉时", "戌时", "亥时",
    "晚子时",
];

/// iztro 的 chart.timeRange（用波浪号，与 meta 里的不同）
pub const TIME_RANGE_CHART: [&str; 13] = [
    "00:00~01:00",
    "01:00~03:00",
    "03:00~05:00",
    "05:00~07:00",
    "07:00~09:00",
    "09:00~11:00",
    "11:00~13:00",
    "13:00~15:00",
    "15:00~17:00",
    "17:00~19:00",
    "19:00~21:00",
    "21:00~23:00",
    "23:00~00:00",
];

pub const TIME_RANGES: [&str; 13] = [
    "00:00-00:59",
    "01:00-02:59",
    "03:00-04:59",
    "05:00-06:59",
    "07:00-08:59",
    "09:00-10:59",
    "11:00-12:59",
    "13:00-14:59",
    "15:00-16:59",
    "17:00-18:59",
    "19:00-20:59",
    "21:00-22:59",
    "23:00-23:59",
];

pub fn star_json(s: &Star) -> Value {
    let mut m = Map::new();
    m.insert("name".into(), Value::String(t(s.key).into()));
    m.insert("type".into(), Value::String(s.kind.into()));
    m.insert("scope".into(), Value::String(s.scope.into()));
    if let Some(b) = s.brightness {
        m.insert("brightness".into(), Value::String(t(b).into()));
    }
    if let Some(mu) = s.mutagen {
        m.insert("mutagen".into(), Value::String(t(mu).into()));
    }
    Value::Object(m)
}

fn stars_json(list: &[Star]) -> Value {
    Value::Array(list.iter().map(star_json).collect())
}

pub fn palace_json(p: &Palace, is_soul: bool) -> Value {
    let mut m = Map::new();
    m.insert("index".into(), Value::from(p.index));
    m.insert("name".into(), Value::String(t(p.name).into()));
    m.insert("isBodyPalace".into(), Value::Bool(p.is_body));
    m.insert("isOriginalPalace".into(), Value::Bool(p.is_original));
    m.insert("heavenlyStem".into(), Value::String(STEMS[p.stem as usize].into()));
    m.insert("earthlyBranch".into(), Value::String(BRANCHES[p.branch as usize].into()));
    m.insert("majorStars".into(), stars_json(&p.major));
    m.insert("minorStars".into(), stars_json(&p.minor));
    m.insert("adjectiveStars".into(), stars_json(&p.adj));
    m.insert("changsheng12".into(), Value::String(t(p.changsheng).into()));
    m.insert("boshi12".into(), Value::String(t(p.boshi).into()));
    m.insert("jiangqian12".into(), Value::String(t(p.jiangqian).into()));
    m.insert("suiqian12".into(), Value::String(t(p.suiqian).into()));
    let mut dec = Map::new();
    dec.insert("range".into(), Value::Array(vec![Value::from(p.decadal.start), Value::from(p.decadal.end)]));
    dec.insert("heavenlyStem".into(), Value::String(STEMS[p.decadal.stem as usize].into()));
    dec.insert("earthlyBranch".into(), Value::String(BRANCHES[p.decadal.branch as usize].into()));
    m.insert("decadal".into(), Value::Object(dec));
    m.insert(
        "ages".into(),
        Value::Array(p.ages.iter().map(|a| Value::from(*a)).collect()),
    );
    m.insert("isSoulPalace".into(), Value::Bool(is_soul));
    // 三方四正：本宫、三合两宫、对宫；宫位 0 对应寅，故 +2 换回地支
    let trine: Vec<Value> = [0, 4, 8, 6]
        .iter()
        .map(|off| Value::String(BRANCHES[(p.index + off + 2) % 12].into()))
        .collect();
    m.insert("trineAndOpposite".into(), Value::Array(trine));
    Value::Object(m)
}

fn pillars_json(c: &Chart) -> Value {
    let mut m = Map::new();
    for (key, gz) in [
        ("yearly", c.pillars.yearly),
        ("monthly", c.pillars.monthly),
        ("daily", c.pillars.daily),
        ("hourly", c.pillars.hourly),
    ] {
        m.insert(
            key.into(),
            Value::Array(vec![
                Value::String(STEMS[gz.stem as usize].into()),
                Value::String(BRANCHES[gz.branch as usize].into()),
            ]),
        );
    }
    Value::Object(m)
}

fn mutagens_json(c: &Chart) -> Value {
    let mut out = Map::new();
    for name in ["禄", "权", "科", "忌"].iter() {
        let mut list = Vec::new();
        for p in &c.palaces {
            for s in p.major.iter().chain(p.minor.iter()) {
                if let Some(mu) = s.mutagen {
                    if t(mu) == *name {
                        let mut item = Map::new();
                        item.insert("star".into(), Value::String(t(s.key).into()));
                        item.insert("palace".into(), Value::String(t(p.name).into()));
                        item.insert("branch".into(), Value::String(BRANCHES[p.branch as usize].into()));
                        let b = s.brightness.unwrap_or("");
                        item.insert(
                            "brightness".into(),
                            if b.is_empty() { Value::Null } else { Value::String(t(b).into()) },
                        );
                        list.push(Value::Object(item));
                    }
                }
            }
        }
        out.insert((*name).to_string(), Value::Array(list));
    }
    Value::Object(out)
}

/// 盘面主体（含 chart.js 追加的 summary）
pub fn chart_json(c: &Chart, solar_str: &str) -> Value {
    let soul = c.soul_index();
    let mut m = Map::new();
    m.insert("gender".into(), Value::String(if c.gender == crate::chart::Gender::Male { "男".into() } else { "女".into() }));
    m.insert("solarDate".into(), Value::String(solar_str.to_string()));
    m.insert("lunarDate".into(), Value::String(c.lunar.text()));
    let cn = format!(
        "{} {} {} {}",
        c.pillars.yearly.text(),
        c.pillars.monthly.text(),
        c.pillars.daily.text(),
        c.pillars.hourly.text()
    );
    m.insert("chineseDate".into(), Value::String(cn.clone()));
    let mut raw = Map::new();
    let mut ld = Map::new();
    ld.insert("lunarYear".into(), Value::from(c.lunar.year));
    ld.insert("lunarMonth".into(), Value::from(c.lunar.month));
    ld.insert("lunarDay".into(), Value::from(c.lunar.day));
    ld.insert("isLeap".into(), Value::Bool(c.lunar.leap));
    raw.insert("lunarDate".into(), Value::Object(ld));
    raw.insert("chineseDate".into(), pillars_json(c));
    m.insert("rawDates".into(), Value::Object(raw));
    m.insert(
        "time".into(),
        Value::String(TIME_NAMES[c.time_index as usize].into()),
    );
    m.insert("timeRange".into(), Value::String(TIME_RANGE_CHART[c.time_index as usize].into()));
    m.insert("sign".into(), Value::String(format!("{}座", c.sign)));
    m.insert("zodiac".into(), Value::String(t(c.zodiac).into()));
    m.insert("earthlyBranchOfBodyPalace".into(), Value::String(BRANCHES[c.body_branch as usize].into()));
    m.insert("earthlyBranchOfSoulPalace".into(), Value::String(BRANCHES[c.soul_branch as usize].into()));
    m.insert("soul".into(), Value::String(t(c.soul_star).into()));
    m.insert("body".into(), Value::String(t(c.body_star).into()));
    m.insert("fiveElementsClass".into(), Value::String(t(c.five_elements).into()));

    let palaces: Vec<Value> = c
        .palaces
        .iter()
        .map(|p| palace_json(p, p.index == soul))
        .collect();
    m.insert("palaces".into(), Value::Array(palaces));
    m.insert(
        "copyright".into(),
        Value::String("copyright © 2023-2026 iztro (https://github.com/SylarLong/iztro)".into()),
    );

    // summary
    let soul_p = &c.palaces[soul];
    let body_p = &c.palaces[c.body_index()];
    let mut sum = Map::new();
    sum.insert("solarDate".into(), Value::String(solar_str.to_string()));
    sum.insert("lunarDate".into(), Value::String(c.lunar.text()));
    sum.insert("chineseDate".into(), Value::String(cn.clone()));
    sum.insert("zodiac".into(), Value::String(t(c.zodiac).into()));
    sum.insert("sign".into(), Value::String(format!("{}座", c.sign)));
    sum.insert("time".into(), Value::String(TIME_NAMES[c.time_index as usize].into()));
    sum.insert("timeRange".into(), Value::String(TIME_RANGE_CHART[c.time_index as usize].into()));
    let mut sp = Map::new();
    sp.insert("name".into(), Value::String(t(soul_p.name).into()));
    sp.insert("branch".into(), Value::String(BRANCHES[soul_p.branch as usize].into()));
    sp.insert("stem".into(), Value::String(STEMS[soul_p.stem as usize].into()));
    sum.insert("soulPalace".into(), Value::Object(sp));
    let mut bp = Map::new();
    bp.insert("name".into(), Value::String(t(body_p.name).into()));
    bp.insert("branch".into(), Value::String(BRANCHES[body_p.branch as usize].into()));
    sum.insert("bodyPalace".into(), Value::Object(bp));
    sum.insert("soulBranchOfBodyPalace".into(), Value::String(BRANCHES[c.body_branch as usize].into()));
    sum.insert("soulBranchOfSoulPalace".into(), Value::String(BRANCHES[c.soul_branch as usize].into()));
    sum.insert("fiveElementsClass".into(), Value::String(t(c.five_elements).into()));
    sum.insert("soul".into(), Value::String(t(c.soul_star).into()));
    sum.insert("body".into(), Value::String(t(c.body_star).into()));
    sum.insert(
        "gender".into(),
        Value::String(if c.gender == crate::chart::Gender::Male { "男".into() } else { "女".into() }),
    );
    sum.insert("mutagens".into(), mutagens_json(c));
    m.insert("summary".into(), Value::Object(sum));
    Value::Object(m)
}

/// 宫名（从寅宫起）
pub fn palace_name_list(from: usize) -> Vec<&'static str> {
    (0..12)
        .map(|i| PALACES[(i + 12 - from) % 12])
        .collect()
}

// ---------------- 运限 ----------------

use crate::horoscope::{Horoscope, ScopeInfo};
use crate::timeline::Timeline;

pub fn scope_json(s: &ScopeInfo) -> Value {
    let mut m = Map::new();
    m.insert("index".into(), Value::from(s.index));
    m.insert("name".into(), Value::String(t(s.name).into()));
    m.insert(
        "heavenlyStem".into(),
        Value::String(match s.stem_raw {
            Some(raw) => raw.to_string(),
            None => STEMS[s.heavenly_stem as usize].to_string(),
        }),
    );
    m.insert(
        "earthlyBranch".into(),
        Value::String(match s.branch_raw {
            Some(raw) => raw.to_string(),
            None => BRANCHES[s.earthly_branch as usize].to_string(),
        }),
    );
    m.insert(
        "palaceNames".into(),
        Value::Array(s.palace_names.iter().map(|k| Value::String(t(k).into())).collect()),
    );
    m.insert(
        "mutagen".into(),
        Value::Array(s.mutagen.iter().map(|k| Value::String(t(k).into())).collect()),
    );
    if s.name != "turn" {
        // 小限没有流曜
        m.insert(
            "stars".into(),
            Value::Array(s.stars.iter().map(|list| stars_json(list)).collect()),
        );
    }
    Value::Object(m)
}

pub fn horoscope_json(h: &Horoscope) -> Value {
    let mut m = Map::new();
    m.insert("lunarDate".into(), Value::String(h.lunar_date.clone()));
    m.insert("solarDate".into(), Value::String(h.solar_date.clone()));
    m.insert("decadal".into(), scope_json(&h.decadal));
    let mut age = scope_json(&h.age);
    if let Value::Object(ref mut map) = age {
        map.insert("nominalAge".into(), Value::from(h.nominal_age));
    }
    m.insert("age".into(), age);
    let mut yearly = scope_json(&h.yearly);
    if let Value::Object(ref mut map) = yearly {
        let mut dec = Map::new();
        dec.insert(
            "jiangqian12".into(),
            Value::Array(h.yearly_dec.1.iter().map(|k| Value::String(t(k).into())).collect()),
        );
        dec.insert(
            "suiqian12".into(),
            Value::Array(h.yearly_dec.0.iter().map(|k| Value::String(t(k).into())).collect()),
        );
        map.insert("yearlyDecStar".into(), Value::Object(dec));
    }
    m.insert("yearly".into(), yearly);
    m.insert("monthly".into(), scope_json(&h.monthly));
    m.insert("daily".into(), scope_json(&h.daily));
    m.insert("hourly".into(), scope_json(&h.hourly));
    Value::Object(m)
}

pub fn timeline_json(
    tl: &Timeline,
    months_by_year: &[(i32, Vec<crate::timeline::MonthItem>)],
    horoscopes: &[(i32, Value)],
) -> Value {
    let mut m = Map::new();
    let decadals: Vec<Value> = tl
        .decadals
        .iter()
        .map(|d| {
            let mut x = Map::new();
            x.insert("index".into(), Value::from(d.index));
            x.insert("palaceName".into(), Value::String(t(d.palace_name).into()));
            x.insert("ageRange".into(), Value::Array(vec![Value::from(d.age_range[0]), Value::from(d.age_range[1])]));
            x.insert("yearRange".into(), Value::Array(vec![Value::from(d.year_range[0]), Value::from(d.year_range[1])]));
            x.insert("ganZhi".into(), Value::String(d.gz.clone()));
            let years: Vec<Value> = d
                .years
                .iter()
                .map(|y| {
                    json!({
                        "index": y.index,
                        "year": y.year,
                        "age": y.age,
                        "ganZhi": y.gz,
                    })
                })
                .collect();
            x.insert("years".into(), Value::Array(years));
            Value::Object(x)
        })
        .collect();
    let months: Vec<Value> = tl
        .months
        .iter()
        .map(|mo| {
            json!({
                "index": mo.index,
                "month": mo.month,
                "isLeapMonth": mo.is_leap,
                "ganZhi": mo.gz,
                "dayRange": [mo.day_range[0], mo.day_range[1]],
                "mutagen": mo.mutagen.iter().map(|k| t(k)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let mut out = Map::new();
    out.insert("decadals".into(), Value::Array(decadals));
    out.insert("months".into(), Value::Array(months));
    // 同一个大限的十年流月一次给全：前端切流年就不用再请求
    let mut by_year = Map::new();
    for (year, list) in months_by_year {
        let arr: Vec<Value> = list
            .iter()
            .map(|mo| {
                json!({
                    "index": mo.index,
                    "month": mo.month,
                    "isLeapMonth": mo.is_leap,
                    "ganZhi": mo.gz,
                    "dayRange": [mo.day_range[0], mo.day_range[1]],
                    "mutagen": mo.mutagen.iter().map(|k| t(k)).collect::<Vec<_>>(),
                })
            })
            .collect();
        by_year.insert(year.to_string(), Value::Array(arr));
    }
    out.insert("monthsByYear".into(), Value::Object(by_year));
    // 同一大限的十年运限也一起给：前端点流年不用再请求
    let mut horo = Map::new();
    for (year, h) in horoscopes {
        horo.insert(year.to_string(), h.clone());
    }
    out.insert("horoscopes".into(), Value::Object(horo));
    let _ = tl.year;
    Value::Object(out)
}
