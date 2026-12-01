mod calendar;
mod chart;
mod corpus;
mod data_gen;
mod horoscope;
mod json;
mod miao_gen;
mod render;
mod server;
mod text;
mod tst;
mod timeline;

use calendar::{jie_minute, Divide, Solar};
use chart::{AgeDivide, Alg, Config, DayDivide, Gender, School};
use serde_json::{json, Map, Value};
use std::io::Read;
use std::sync::OnceLock;

fn arg_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(|s| s.to_string())
}

pub(crate) fn parse_date(s: &str) -> Option<Solar> {
    let parts: Vec<i64> = s
        .split(|c| c == '-' || c == '.' || c == '/' || c == ' ')
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse::<i64>().ok())
        .collect();
    if parts.len() < 3 {
        return None;
    }
    Some(Solar::new(parts[0] as i32, parts[1] as u8, parts[2] as u8))
}

fn gender_of(s: &str) -> Gender {
    match s {
        "女" | "female" | "f" | "F" => Gender::Female,
        _ => Gender::Male,
    }
}

fn cfg_of(v: &Value) -> Config {
    let mut cfg = Config::default();
    let get = |k: &str| arg_str(v, k);
    if get("algorithm").as_deref() == Some("zhongzhou") {
        cfg.algorithm = Alg::Zhongzhou;
    }
    // 口径：默认文墨（与盘库一致），ZIWEI_SCHOOL=iztro 可切回原 iztro 表做回归
    let school = get("school").or_else(|| std::env::var("ZIWEI_SCHOOL").ok());
    if school.as_deref() == Some("iztro") {
        cfg.school = School::Iztro;
    }
    if get("yearDivide").as_deref() == Some("exact") {
        cfg.year_divide = Divide::Exact;
    }
    if get("horoscopeDivide").as_deref() == Some("exact") {
        cfg.horoscope_divide = Divide::Exact;
    }
    if get("ageDivide").as_deref() == Some("birthday") {
        cfg.age_divide = AgeDivide::Birthday;
    }
    if get("dayDivide").as_deref() == Some("current") {
        cfg.day_divide = DayDivide::Current;
    }
    cfg
}

fn hour_to_index(h: i64) -> u8 {
    if h == 23 {
        12
    } else {
        ((h + 1) / 2) as u8
    }
}

fn time_index_of(v: &Value) -> Result<u8, String> {
    if let Some(t) = v.get("timeIndex").and_then(|x| x.as_i64()) {
        if !(0..=12).contains(&t) {
            return Err("timeIndex 必须是 0-12".into());
        }
        return Ok(t as u8);
    }
    if let Some(h) = v.get("hour").and_then(|x| x.as_i64()) {
        if !(0..=23).contains(&h) {
            return Err("hour 必须是 0-23".into());
        }
        return Ok(hour_to_index(h));
    }
    Err("缺少 timeIndex 或 hour".into())
}

fn input_meta(
    v: &Value,
    date_str: &str,
    time_index: u8,
    eff_date: &str,
    eff_ti: u8,
    gender: Gender,
    fix_leap: bool,
) -> Map<String, Value> {
    let mut input = Map::new();
    input.insert("type".into(), Value::String("solar".into()));
    input.insert("dateStr".into(), Value::String(date_str.to_string()));
    input.insert("timeIndex".into(), Value::from(time_index));
    input.insert(
        "gender".into(),
        Value::String(if gender == Gender::Male { "男".into() } else { "女".into() }),
    );
    input.insert(
        "isLeapMonth".into(),
        Value::Bool(v.get("isLeapMonth").and_then(|x| x.as_bool()).unwrap_or(false)),
    );
    input.insert("fixLeap".into(), Value::Bool(fix_leap));
    input.insert("language".into(), Value::String("zh-CN".into()));
    input.insert("effectiveDate".into(), Value::String(eff_date.to_string()));
    input.insert("effectiveTimeIndex".into(), Value::from(eff_ti));
    input.insert(
        "effectiveTimeName".into(),
        Value::String(json::TIME_NAMES[eff_ti as usize].to_string()),
    );
    input.insert(
        "effectiveTimeRange".into(),
        Value::String(json::TIME_RANGES[eff_ti as usize].to_string()),
    );
    input
}

fn config_meta(cfg: &Config) -> Value {
    json!({
        "algorithm": if cfg.algorithm == Alg::Zhongzhou { "zhongzhou" } else { "default" },
        "yearDivide": if cfg.year_divide == Divide::Exact { "exact" } else { "normal" },
        "horoscopeDivide": if cfg.horoscope_divide == Divide::Exact { "exact" } else { "normal" },
        "ageDivide": if cfg.age_divide == AgeDivide::Birthday { "birthday" } else { "normal" },
        "dayDivide": if cfg.day_divide == DayDivide::Current { "current" } else { "forward" },
    })
}

struct Built {
    chart: chart::Chart,
    input: Map<String, Value>,
    config: Value,
    true_solar: Value,
}

fn jnum(v: f64) -> Value {
    let r = tst::round2(v);
    if r.fract() == 0.0 {
        Value::from(r as i64)
    } else {
        Value::from(r)
    }
}

/// 真太阳时校正：返回（实际排盘日期, 实际时辰, meta.trueSolar）
fn apply_true_solar(
    params: &Value,
    date: Solar,
    time_index: u8,
) -> Result<(Solar, u8, Value), String> {
    let ts = match params.get("trueSolar") {
        Some(v) if v.is_object() => v,
        Some(_) => return Err("trueSolar 必须是对象，例如 {\"longitude\": 116.4}".into()),
        None => return Ok((date, time_index, Value::Null)),
    };
    if ts.get("enabled").and_then(|x| x.as_bool()) == Some(false) {
        return Ok((date, time_index, Value::Null));
    }
    let longitude = ts
        .get("longitude")
        .and_then(|x| match x {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.parse::<f64>().ok(),
            _ => None,
        })
        .ok_or("trueSolar.longitude 必填（出生地经度，东经为正）")?;
    let standard = ts.get("standardMeridian").and_then(|x| x.as_f64()).unwrap_or(120.0);
    let dst = ts.get("dstAdjust").and_then(|x| x.as_bool()).unwrap_or(false);

    let has_exact_hour = params.get("hour").and_then(|x| x.as_i64()).is_some();
    let start_hour = if has_exact_hour {
        params.get("hour").and_then(|x| x.as_i64()).unwrap_or(0) as u8
    } else if time_index == 0 {
        // 早子时从 0 点算起（u8 上直接 -1 会回绕成 255）
        0
    } else if time_index == 12 {
        23
    } else {
        time_index * 2 - 1
    };
    let minute = if has_exact_hour {
        params.get("minute").and_then(|x| x.as_i64()).unwrap_or(0) as u8
    } else {
        0
    };

    let adj = tst::adjust(longitude, standard, dst, date, start_hour, minute)?;
    let new_ti = hour_to_index(adj.hour as i64);
    let crossed_hour = new_ti != time_index;
    let estimated = !has_exact_hour;
    let warning = if estimated && crossed_hour {
        Value::String(format!(
            "按{}起点估算，校正后落到{}，时辰已被改写；填上具体出生钟点才能定准",
            json::TIME_NAMES[time_index as usize], json::TIME_NAMES[new_ti as usize]
        ))
    } else {
        Value::Null
    };
    let info = json!({
        "applied": true,
        "longitude": jnum(longitude),
        "standardMeridian": jnum(standard),
        "dstAdjust": dst,
        "totalOffsetMinutes": jnum(adj.total_offset),
        "breakdown": {
            "longitudeOffset": jnum(adj.longitude_offset),
            "equationOfTime": jnum(adj.eot),
            "dstOffset": adj.dst_offset,
            "standardMeridian": jnum(standard),
            "longitude": jnum(longitude),
        },
        "originalDate": format!("{}-{:02}-{:02}", date.y, date.m, date.d),
        "originalHour": format!("{:02}:{:02}", start_hour, minute),
        "originalTimeIndex": time_index,
        "adjustedDate": format!("{}-{:02}-{:02}", adj.date.y, adj.date.m, adj.date.d),
        "adjustedTime": format!("{:02}:{:02}", adj.hour, adj.minute),
        "adjustedTimeIndex": new_ti,
        "adjustedTimeName": json::TIME_NAMES[new_ti as usize],
        "crossedDay": adj.crossed_day,
        "crossedHour": crossed_hour,
        "estimated": estimated,
        "warning": warning,
    });
    Ok((adj.date, new_ti, info))
}

fn build(params: &Value) -> Result<Built, String> {
    let date_str = arg_str(params, "date")
        .or_else(|| arg_str(params, "lunarDate"))
        .ok_or("缺少 date")?;
    let solar = parse_date(&date_str).ok_or("date 格式不正确")?;
    let time_index = time_index_of(params)?;
    let gender = gender_of(&arg_str(params, "gender").unwrap_or_else(|| "男".into()));
    let fix_leap = params.get("fixLeap").and_then(|x| x.as_bool()).unwrap_or(true);
    let cfg = cfg_of(params);
    let (eff_date, eff_ti, true_solar) = apply_true_solar(params, solar, time_index)?;
    // 校正过就用原库补零后的日期串；没校正就原样透传调用方给的那串
    let eff_str = if true_solar.is_null() {
        date_str.clone()
    } else {
        format!("{:04}-{:02}-{:02}", eff_date.y, eff_date.m, eff_date.d)
    };
    let mut chart = chart::build(eff_date, eff_ti, gender, fix_leap, cfg);
    chart.solar_text = eff_str.clone();
    Ok(Built {
        chart,
        input: input_meta(params, &date_str, time_index, &eff_str, eff_ti, gender, fix_leap),
        config: config_meta(&cfg),
        true_solar,
    })
}

fn payload(key: &str, meta_extra: Vec<(&str, Value)>, b: Option<&Built>, body: Value) -> Value {
    let mut meta = Map::new();
    meta.insert("engine".into(), Value::String("iztro-rs".into()));
    meta.insert("generatedAt".into(), Value::String(String::new()));
    if let Some(b) = b {
        meta.insert("input".into(), Value::Object(b.input.clone()));
        meta.insert("config".into(), b.config.clone());
        meta.insert("trueSolar".into(), b.true_solar.clone());
    }
    for (k, v) in meta_extra {
        meta.insert(k.to_string(), v);
    }
    let mut out = Map::new();
    out.insert("ok".into(), Value::Bool(true));
    out.insert("meta".into(), Value::Object(meta));
    out.insert(key.to_string(), body);
    Value::Object(out)
}

/// 由生辰推出盘库键：年干支 + 农历月 + 农历日 + 时辰
fn corpus_key_of(chart: &chart::Chart) -> (String, u8, u8, u8) {
    let gz = chart.pillars.yearly.text();
    let mut month = chart.lunar.month;
    let mut day = chart.lunar.day;
    // 晚子时按次日算（盘库里时辰只到 11 亥，子时统一用 0）
    if chart.time_index == 12 {
        day += 1;
        if day > 30 {
            day -= 30;
            month += 1;
            if month > 12 {
                month = 1;
            }
        }
    }
    // 闰月后半月按下月算，与安星的月序一致
    if chart.lunar.leap && chart.lunar.day > 15 {
        month += 1;
        if month > 12 {
            month = 1;
        }
    }
    (gz, month, day, chart.time_index % 12)
}

pub(crate) fn cmd_panel(params: &Value) -> Result<Value, String> {
    let started = std::time::Instant::now();
    let store = corpus::global();
    if !store.available() {
        return Err(format!(
            "盘库未就绪：{} 不存在（可用 CORPUS_DIR 指定）",
            std::env::var("CORPUS_DIR").unwrap_or_else(|_| "data/corpus".into())
        ));
    }
    // 两种入口：直接给 key，或给生辰现算农历
    let (key, rec) = if let Some(k) = arg_str(params, "key") {
        let parts: Vec<&str> = k.split('-').collect();
        if parts.len() != 5 {
            return Err("key 格式应为 甲申-12-24-寅-男".into());
        }
        let month: u8 = parts[1].parse().map_err(|_| "key 的月份不合法")?;
        let day: u8 = parts[2].parse().map_err(|_| "key 的日期不合法")?;
        let hour = "子丑寅卯辰巳午未申酉戌亥"
            .chars()
            .position(|c| c.to_string() == parts[3])
            .ok_or("key 的时辰不合法")? as u8;
        let gender = if parts[4] == "女" { "女" } else { "男" };
        let rec = store
            .get(parts[0], month, day, hour, gender)
            .ok_or("盘库里没有这张盘")?;
        (k, rec)
    } else {
        let b = build(params)?;
        let (gz, month, day, hour) = corpus_key_of(&b.chart);
        let gender = if b.chart.gender == Gender::Female { "女" } else { "男" };
        let rec = store
            .get(&gz, month, day, hour, gender)
            .ok_or("盘库里没有这张盘")?;
        (
            format!("{}-{}-{}-{}-{}", gz, month, day, "子丑寅卯辰巳午未申酉戌亥".chars().nth(hour as usize).unwrap(), gender),
            rec,
        )
    };
    let lines = corpus::render_lines(&rec);
    Ok(json!({
        "ok": true,
        "source": "corpus",
        "key": key,
        "ju": rec.get(5).cloned().unwrap_or(Value::Null),
        "lines": lines,
        "record": rec,
        "ms": (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0,
    }))
}



/// 农历转公历（供前端农历输入使用）
pub(crate) fn cmd_lunar2solar(params: &Value) -> Result<Value, String> {
    let ld = params.get("lunarDate").ok_or("缺少 lunarDate")?;
    let y = ld.get("year").and_then(|x| x.as_i64()).ok_or("缺少 year")? as i32;
    let m = ld.get("month").and_then(|x| x.as_i64()).ok_or("缺少 month")? as u8;
    let d = ld.get("day").and_then(|x| x.as_i64()).ok_or("缺少 day")? as u8;
    let leap = ld.get("isLeap").and_then(|x| x.as_bool()).unwrap_or(false);
    match calendar::lunar_to_solar(y, m, d, leap) {
        Some(s) => Ok(json!({
            "ok": true,
            "data": { "solarDate": format!("{:04}-{:02}-{:02}", s.y, s.m, s.d) }
        })),
        None => Err("农历日期不存在（闰月可能不匹配）".into()),
    }
}

/// 八字起运：出生时刻到最近「节」的时距，3 天折 1 年、1 天折 4 月
pub(crate) fn cmd_qiyun(params: &Value) -> Result<Value, String> {
    let chart = cmd_chart(params)?;
    let input = chart.get("meta").and_then(|m| m.get("input")).ok_or("缺少 meta")?;
    let date_str = input.get("effectiveDate").and_then(|x| x.as_str()).ok_or("缺少日期")?;
    let ti = input.get("effectiveTimeIndex").and_then(|x| x.as_i64()).unwrap_or(0) as u8;
    let gender = input.get("gender").and_then(|x| x.as_str()).unwrap_or("男");
    let cd = chart.get("chart").and_then(|c| c.get("chineseDate"))
        .and_then(|x| x.as_str()).unwrap_or("");
    let year_gan = cd.split(' ').next().and_then(|g| g.chars().next()).unwrap_or('甲');
    let yang = matches!(year_gan, '甲' | '丙' | '戊' | '庚' | '壬');
    let male = gender == "男";
    let forward = (yang && male) || (!yang && !male);

    let mut it = date_str.split('-');
    let y: i32 = it.next().unwrap_or("2000").parse().unwrap_or(2000);
    let m: u8 = it.next().unwrap_or("1").parse().unwrap_or(1);
    let d: u8 = it.next().unwrap_or("1").parse().unwrap_or(1);
    let birth_min = Solar::new(y, m, d).minute(calendar::time_hour(ti), 0);

    let mut gz_year = y;
    if let Some(lc) = jie_minute(y, 0) {
        if birth_min < lc {
            gz_year = y - 1;
        }
    }
    let mut jies: Vec<i64> = Vec::new();
    for yy in (gz_year - 2)..=(gz_year + 2) {
        for i in 0..12 {
            if let Some(t) = jie_minute(yy, i) {
                jies.push(t);
            }
        }
    }
    jies.sort();
    let target = if forward {
        jies.iter().find(|t| **t > birth_min).copied()
    } else {
        jies.iter().rev().find(|t| **t < birth_min).copied()
    }
    .ok_or("附近找不到节气")?;

    let days = (target - birth_min).abs() as f64 / 1440.0;
    let years = (days / 3.0).floor() as i64;
    let rem = days - (years as f64) * 3.0;
    let months = (rem * 4.0).floor() as i64;
    let rem2 = rem - (months as f64) / 4.0;
    let dd = (rem2 * 120.0).floor() as i64;

    Ok(json!({
        "ok": true,
        "data": {
            "years": years, "months": months, "days": dd,
            "forward": forward, "totalDays": days,
            "label": format!("出生后 {} 年 {} 月 {} 天 八字起运", years, months, dd),
        }
    }))
}

fn cmd_chart(params: &Value) -> Result<Value, String> {
    let b = build(params)?;
    let body = json::chart_json(&b.chart, &b.chart.solar_text);
    Ok(payload("chart", vec![], Some(&b), body))
}

pub(crate) fn cmd_horoscope(params: &Value) -> Result<Value, String> {
    let birth = params.get("birth").cloned().unwrap_or(Value::Null);
    if !birth.is_object() {
        return Err("缺少 birth".into());
    }
    let b = build(&birth)?;
    let target_str = arg_str(params, "targetDate").unwrap_or_else(|| today().0);
    let target = parse_date(&target_str).ok_or("targetDate 格式不正确")?;
    let target_ti = if let Some(t) = params.get("targetTimeIndex").and_then(|x| x.as_i64()) {
        if !(0..=12).contains(&t) {
            return Err("targetTimeIndex 必须是 0-12".into());
        }
        t as u8
    } else if let Some(h) = params.get("targetHour").and_then(|x| x.as_i64()) {
        hour_to_index(h)
    } else {
        0
    };
    let h = horoscope::build(&b.chart, target, target_ti);
    let scopes: Vec<&str> = ["decadal", "age", "yearly", "monthly", "daily", "hourly"].to_vec();
    let extra = vec![
        ("birth", Value::Object(b.input.clone())),
        ("targetDate", Value::String(target_str)),
        ("targetTimeIndex", Value::from(target_ti)),
        ("scopes", json!(scopes)),
    ];
    Ok(payload("horoscope", extra, None, json::horoscope_json(&h)))
}

pub(crate) fn cmd_timeline(params: &Value) -> Result<Value, String> {
    let birth = params.get("birth").cloned().unwrap_or_else(|| params.clone());
    let b = build(&birth)?;
    let year = params
        .get("year")
        .and_then(|x| x.as_i64())
        .unwrap_or_else(|| today().1 as i64) as i32;
    let tl = timeline::build(&b.chart, year);
    // 把该年所在大限的十年流月一起算好，前端切流年时零请求
    let range = tl
        .decadals
        .iter()
        .find(|d| year >= d.year_range[0] && year <= d.year_range[1])
        .map(|d| d.year_range)
        .unwrap_or([year, year]);
    let mut by_year = Vec::new();
    let mut horoscopes = Vec::new();
    for y in range[0]..=range[1] {
        by_year.push((y, timeline::months_of_year(&b.chart, y)));
        // 与前端一致：取该年 6 月 15 日、未时
        if let Some(target) = parse_date(&format!("{y}-06-15")) {
            let h = horoscope::build(&b.chart, target, 6);
            horoscopes.push((y, json::horoscope_json(&h)));
        }
    }
    let extra = vec![
        ("birth", Value::Object(b.input.clone())),
        ("year", Value::from(year)),
    ];
    Ok(payload("timeline", extra, None, json::timeline_json(&tl, &by_year, &horoscopes)))
}

pub(crate) fn cmd_text(params: &Value) -> Result<Value, String> {
    let birth = params.get("birth").cloned().unwrap_or_else(|| params.clone());
    let b = build(&birth)?;
    let (today_str, _weekday) = today();
    let today_str = arg_str(params, "today").unwrap_or(today_str);
    let t = parse_date(&today_str).ok_or("today 格式不正确")?;
    let hour = params
        .get("hour")
        .and_then(|x| x.as_i64())
        .unwrap_or_else(|| now_fields().3 as i64);
    let h = horoscope::build(&b.chart, t, hour_to_index(hour));
    let tl = timeline::build(&b.chart, t.y);
    let text = text::render(
        &b.chart,
        &text::Today {
            text: today_str,
            weekday: text::weekday_of(t.days()),
        },
        &h,
        &tl,
    );
    Ok(json!({ "ok": true, "chars": text.chars().count(), "text": text }))
}

// ---------------- 本机时间（不引 chrono，开机读一次时区偏移） ----------------

fn tz_offset_minutes() -> i32 {
    static OFF: OnceLock<i32> = OnceLock::new();
    *OFF.get_or_init(|| {
        if let Ok(o) = std::process::Command::new("date").arg("+%z").output() {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if s.len() == 5 {
                let sign = if s.starts_with('-') { -1 } else { 1 };
                if let (Ok(h), Ok(m)) = (s[1..3].parse::<i32>(), s[3..5].parse::<i32>()) {
                    return sign * (h * 60 + m);
                }
            }
        }
        480
    })
}

/// (公历年, 月, 日, 时)
pub(crate) fn now_fields() -> (i32, u8, u8, u8) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let local = secs + tz_offset_minutes() as i64 * 60;
    let days = local.div_euclid(86400);
    let hour = (local.rem_euclid(86400) / 3600) as u8;
    let (y, m, d) = calendar::from_days(days);
    (y, m, d, hour)
}

pub(crate) fn today() -> (String, i32) {
    let (y, m, d, _) = now_fields();
    (format!("{}-{:02}-{:02}", y, m, d), y)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("chart");

    if cmd == "serve" {
        let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
        let port: u16 = std::env::var("PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(8787);
        let public_dir = std::env::var("PUBLIC_DIR").unwrap_or_else(|_| "public".into());
        server::serve(&host, port, std::path::PathBuf::from(public_dir));
        return;
    }

    let dispatch = |name: &str, params: &Value| -> Result<Value, String> {
        match name {
            "chart" | "astrolabe" => cmd_chart(params),
            "horoscope" => cmd_horoscope(params),
            "timeline" => cmd_timeline(params),
            "text" => cmd_text(params),
            "panel" => cmd_panel(params),
            "qiyun" => cmd_qiyun(params),
            "lunar2solar" => cmd_lunar2solar(params),
            other => Err(format!("unknown command: {other}")),
        }
    };

    if cmd == "batch" {
        let mut buf = String::new();
        std::io::stdin().read_to_string(&mut buf).unwrap();
        let mut out = String::new();
        for line in buf.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let req: Value = match serde_json::from_str(line) {
                Ok(v) => v,
                Err(e) => {
                    out.push_str(&format!("{}\n", json!({"ok": false, "message": e.to_string()})));
                    continue;
                }
            };
            let name = req.get("cmd").and_then(|x| x.as_str()).unwrap_or("chart").to_string();
            let params = req.get("params").cloned().unwrap_or(Value::Null);
            match dispatch(&name, &params) {
                Ok(v) => out.push_str(&serde_json::to_string(&v).unwrap()),
                Err(e) => out.push_str(&serde_json::to_string(&json!({"ok": false, "message": e})).unwrap()),
            }
            out.push('\n');
        }
        print!("{out}");
        return;
    }

    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf).unwrap();
    let input: Value = serde_json::from_str(&buf).unwrap_or(Value::Null);
    match dispatch(cmd, &input) {
        Ok(v) => println!("{}", serde_json::to_string(&v).unwrap()),
        Err(e) => {
            println!("{}", serde_json::to_string(&json!({"ok": false, "message": e})).unwrap());
            std::process::exit(1);
        }
    }
}
