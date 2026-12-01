//! 极简 HTTP/1.1 服务：只依赖 std。
//!
//! 支持的接口与 Node 版一一对应，静态页面直接读 public/ 下的文件。

use crate::chart::{self, Gender};
use crate::json as jmod;
use crate::{cmd_chart, cmd_horoscope, cmd_lunar2solar, cmd_panel, cmd_qiyun, cmd_text, cmd_timeline, today};
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

pub struct Server {
    pub public_dir: PathBuf,
}

#[derive(Debug)]
struct Request {
    method: String,
    path: String,
    query: Map<String, Value>,
    body: Vec<u8>,
    keep_alive: bool,
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                if let (Some(h), Some(l)) = (hi, lo) {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                    continue;
                }
                out.push(bytes[i]);
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_query(q: &str) -> Map<String, Value> {
    let mut m = Map::new();
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let mut it = pair.splitn(2, '=');
        let k = url_decode(it.next().unwrap_or(""));
        let v = url_decode(it.next().unwrap_or(""));
        if k.is_empty() {
            continue;
        }
        m.insert(k, Value::String(v));
    }
    m
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Option<Request> {
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut parts = line.trim_end().split(' ');
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    // 丢掉 HTTP 版本

    let mut content_length = 0usize;
    let mut keep_alive = true;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).ok()? == 0 {
            return None;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if key == "content-length" {
                content_length = val.parse().unwrap_or(0);
            } else if key == "connection" {
                keep_alive = !val.eq_ignore_ascii_case("close");
            }
        }
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body).ok()?;
    }

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), parse_query(q)),
        None => (target, Map::new()),
    };
    Some(Request {
        method,
        path,
        query,
        body,
        keep_alive,
    })
}

fn mime_of(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn json_body(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap_or_else(|_| b"{\"ok\":false}".to_vec())
}

impl Server {
    fn respond(&self, req: &Request) -> (u16, &'static str, Vec<u8>) {
        let body_json = || -> Value {
            if req.body.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&req.body).unwrap_or(Value::Null)
            }
        };
        if req.method == "OPTIONS" {
            return (204, "text/plain; charset=utf-8", Vec::new());
        }
        let q_value = Value::Object(coerce_query(&req.query));

        match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/api/v1/health") => (
                200,
                "application/json; charset=utf-8",
                json_body(&json!({
                    "ok": true,
                    "status": "healthy",
                    "engine": "iztro-rs",
                    "uptimeSeconds": uptime_seconds(),
                    "now": now_iso(),
                    "corpus": {
                        "available": crate::corpus::global().available(),
                        "shards": crate::corpus::global().shard_count(),
                    },
                })),
            ),
            ("GET", "/api/v1/meta") => (200, "application/json; charset=utf-8", json_body(&meta_json())),
            ("POST", "/api/v1/astrolabe") | ("POST", "/api/v1/chart") => {
                reply(cmd_chart(&body_json()))
            }
            ("GET", "/api/v1/astrolabe") => reply(cmd_chart(&q_value)),
            ("GET", "/api/v1/chart") => match cmd_chart(&q_value) {
                Ok(v) => {
                    let html = crate::render::render_chart_html(&v["chart"]);
                    (200, "text/html; charset=utf-8", html.into_bytes())
                }
                Err(e) => reply(Err(e)),
            },
            ("POST", "/api/v1/horoscope") => reply(cmd_horoscope(&body_json())),
            ("POST", "/api/v1/qiyun") => reply(cmd_qiyun(&body_json())),
            ("POST", "/api/v1/lunar2solar") => reply(cmd_lunar2solar(&body_json())),
            // 一次往返把本命盘与运限都给前端：省掉两次请求与重复的排盘计算。
            ("POST", "/api/v1/view") => {
                let p = body_json();
                let birth = p.get("birth").cloned().unwrap_or_else(|| {
                    json!({
                        "date": p.get("date").cloned().unwrap_or(Value::Null),
                        "timeIndex": p.get("timeIndex").cloned().unwrap_or(json!(0)),
                        "gender": p.get("gender").cloned().unwrap_or(json!("男")),
                    })
                });
                let target = p.get("targetDate").cloned().unwrap_or_else(|| json!(today()));
                let ti = p.get("targetTimeIndex").cloned().unwrap_or(json!(0));
                let chart = match cmd_chart(&birth) {
                    Ok(v) => v.get("chart").cloned().unwrap_or(Value::Null),
                    Err(e) => return reply(Err(e)),
                };
                let horo = cmd_horoscope(&json!({
                    "birth": birth,
                    "targetDate": target,
                    "targetTimeIndex": ti,
                }))
                .ok()
                .and_then(|h| h.get("horoscope").cloned())
                .unwrap_or(Value::Null);
                let qy = cmd_qiyun(&p).ok().and_then(|v| v.get("data").cloned());
                reply(Ok(json!({ "ok": true, "chart": chart, "horoscope": horo, "qiyun": qy })))
            }
            ("POST", "/api/v1/timeline") => reply(cmd_timeline(&body_json())),
            ("POST", "/api/v1/text") => reply(cmd_text(&body_json())),
            ("GET", "/api/v1/text") => reply(cmd_text(&json!({ "birth": q_value }))),
            ("POST", "/api/v1/compact") => reply(cmd_compact(&body_json())),
            ("POST", "/api/v1/panel") => reply(cmd_panel(&body_json())),
            ("GET", "/api/v1/panel") => reply(cmd_panel(&q_value)),
            ("GET", "/api/v1/sihua") => {
                let stem = req
                    .query
                    .get("stem")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let idx = crate::calendar::STEMS.iter().position(|s| *s == stem);
                match idx {
                    Some(i) => {
                        let m = chart::mutagens_of(i as u8);
                        (
                            200,
                            "application/json; charset=utf-8",
                            json_body(&json!({
                                "ok": true,
                                "stem": stem,
                                "mutagens": {
                                    "禄": chart::t(m[0]),
                                    "权": chart::t(m[1]),
                                    "科": chart::t(m[2]),
                                    "忌": chart::t(m[3]),
                                }
                            })),
                        )
                    }
                    None => (
                        400,
                        "application/json; charset=utf-8",
                        json_body(&json!({"ok": false, "code": "BAD_REQUEST", "message": "stem 必须是十天干之一"})),
                    ),
                }
            }
            _ => {
                if req.method == "GET" || req.method == "HEAD" {
                    if let Some(res) = self.static_file(&req.path) {
                        return res;
                    }
                }
                (
                    404,
                    "application/json; charset=utf-8",
                    json_body(&json!({"ok": false, "code": "NOT_FOUND", "message": format!("接口不存在：{} {}", req.method, req.path)})),
                )
            }
        }
    }

    fn static_file(&self, path: &str) -> Option<(u16, &'static str, Vec<u8>)> {
        let mut rel = path.trim_start_matches('/');
        if rel.is_empty() {
            rel = "index.html";
        }
        // 防目录穿越
        if rel.contains("..") {
            return None;
        }
        let mut file = self.public_dir.join(rel);
        if !file.is_file() {
            let with_html = self.public_dir.join(format!("{rel}.html"));
            if with_html.is_file() {
                file = with_html;
            } else {
                return None;
            }
        }
        let bytes = std::fs::read(&file).ok()?;
        Some((200, mime_of(&file), bytes))
    }
}

fn reply(r: Result<Value, String>) -> (u16, &'static str, Vec<u8>) {
    match r {
        Ok(v) => (200, "application/json; charset=utf-8", json_body(&v)),
        Err(e) => (
            400,
            "application/json; charset=utf-8",
            json_body(&json!({"ok": false, "code": "BAD_REQUEST", "message": e})),
        ),
    }
}

fn coerce_query(q: &Map<String, Value>) -> Map<String, Value> {
    let mut out = q.clone();
    for key in [
        "timeIndex",
        "hour",
        "minute",
        "targetTimeIndex",
        "targetHour",
        "longitude",
        "standardMeridian",
        "year",
    ] {
        if let Some(v) = out.get(key).and_then(|x| x.as_str()) {
            if let Ok(n) = v.parse::<i64>() {
                out.insert(key.to_string(), Value::from(n));
            }
        }
    }
    for key in ["isLeapMonth", "fixLeap", "dstAdjust"] {
        if let Some(v) = out.get(key).and_then(|x| x.as_str()) {
            out.insert(key.to_string(), Value::Bool(v == "true" || v == "1"));
        }
    }
    out
}

fn meta_json() -> Value {
    let time: Vec<Value> = (0..13)
        .map(|i| {
            json!({
                "timeIndex": i,
                "name": jmod::TIME_NAMES[i],
                "range": jmod::TIME_RANGES[i],
            })
        })
        .collect();
    json!({
        "ok": true,
        "engine": { "name": "ziwei-rs", "version": "1.0.0" },
        "languages": ["zh-CN"],
        "timeIndex": time,
        "config": {
            "defaults": {
                "algorithm": "default",
                "yearDivide": "normal",
                "horoscopeDivide": "normal",
                "ageDivide": "normal",
                "dayDivide": "forward",
            },
            "presets": {
                "wenmo": { "algorithm": "default", "yearDivide": "normal", "horoscopeDivide": "normal", "ageDivide": "normal", "dayDivide": "forward" },
                "zhongzhou": { "algorithm": "zhongzhou", "yearDivide": "normal", "horoscopeDivide": "normal", "ageDivide": "normal", "dayDivide": "forward" },
                "lichun": { "algorithm": "default", "yearDivide": "exact", "horoscopeDivide": "exact", "ageDivide": "normal", "dayDivide": "forward" },
            },
        },
        "endpoints": [
            { "method": "GET", "path": "/api/v1/health", "desc": "健康检查" },
            { "method": "POST", "path": "/api/v1/astrolabe", "desc": "排盘" },
            { "method": "POST", "path": "/api/v1/view", "desc": "单次返回本命盘与运限" },
            { "method": "POST", "path": "/api/v1/horoscope", "desc": "运限" },
            { "method": "POST", "path": "/api/v1/timeline", "desc": "运限时间轴" },
            { "method": "POST", "path": "/api/v1/text", "desc": "完整盘面文本" },
            { "method": "POST", "path": "/api/v1/compact", "desc": "精简盘面" },
        ],
    })
}

fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (y, m, d) = crate::calendar::from_days(secs.div_euclid(86400));
    let rem = secs.rem_euclid(86400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn uptime_seconds() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs()
}

fn cmd_compact(params: &Value) -> Result<Value, String> {
    let birth = params.get("birth").cloned().unwrap_or_else(|| params.clone());
    let chart_payload = cmd_chart(&birth)?;
    let chart = chart_payload.get("chart").cloned().unwrap_or(Value::Null);
    let year = params
        .get("year")
        .and_then(|x| x.as_i64())
        .unwrap_or_else(|| today().1 as i64) as i32;
    let (ty, tm, td, _) = crate::now_fields();
    let _ = ty;
    let target = format!("{}-{:02}-{:02}", year, tm, td);
    let horo = cmd_horoscope(&json!({ "birth": birth, "targetDate": target, "targetTimeIndex": 6 }))
        .ok()
        .and_then(|v| v.get("horoscope").cloned());

    let compact = compact_of(&chart, horo.as_ref());
    let size = serde_json::to_string(&compact).map(|s| s.chars().count()).unwrap_or(0);
    Ok(json!({ "ok": true, "year": year, "chars": size, "compact": compact }))
}

fn compact_of(chart: &Value, horoscope: Option<&Value>) -> Value {
    let s = chart.get("summary").cloned().unwrap_or(Value::Null);
    let get = |k: &str| s.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();

    let star_token = |star: &Value| -> String {
        let name = star.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let mut bits = Vec::new();
        if let Some(b) = star.get("brightness").and_then(|v| v.as_str()) {
            if !b.is_empty() {
                bits.push(b);
            }
        }
        if let Some(m) = star.get("mutagen").and_then(|v| v.as_str()) {
            if !m.is_empty() {
                bits.push(m);
            }
        }
        if bits.is_empty() {
            name.to_string()
        } else {
            format!("{}({})", name, bits.join("·"))
        }
    };

    let palaces: Vec<Value> = chart
        .get("palaces")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|p| {
                    let mut line = Map::new();
                    line.insert("宫".into(), p.get("name").cloned().unwrap_or(Value::Null));
                    line.insert(
                        "干支".into(),
                        Value::String(format!(
                            "{}{}",
                            p.get("heavenlyStem").and_then(|v| v.as_str()).unwrap_or(""),
                            p.get("earthlyBranch").and_then(|v| v.as_str()).unwrap_or("")
                        )),
                    );
                    let majors: Vec<String> = p
                        .get("majorStars")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().map(&star_token).collect())
                        .unwrap_or_default();
                    line.insert(
                        "主星".into(),
                        Value::String(if majors.is_empty() { "空宫".into() } else { majors.join(" ") }),
                    );
                    let minors: Vec<String> = p
                        .get("minorStars")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().map(&star_token).collect())
                        .unwrap_or_default();
                    if !minors.is_empty() {
                        line.insert("辅星".into(), Value::String(minors.join(" ")));
                    }
                    let adjs: Vec<String> = p
                        .get("adjectiveStars")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .map(|x| x.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string())
                                .collect()
                        })
                        .unwrap_or_default();
                    if !adjs.is_empty() {
                        line.insert("杂曜".into(), Value::String(adjs.join(" ")));
                    }
                    if let Some(r) = p.get("decadal").and_then(|d| d.get("range")).and_then(|r| r.as_array()) {
                        line.insert(
                            "大限".into(),
                            Value::String(format!(
                                "{}-{}",
                                r[0].as_i64().unwrap_or(0),
                                r[1].as_i64().unwrap_or(0)
                            )),
                        );
                    }
                    if p.get("isBodyPalace").and_then(|v| v.as_bool()).unwrap_or(false) {
                        line.insert("身宫".into(), Value::Bool(true));
                    }
                    Value::Object(line)
                })
                .collect()
        })
        .unwrap_or_default();

    let mut out = Map::new();
    let mut base = Map::new();
    base.insert("性别".into(), Value::String(get("gender")));
    base.insert("阳历".into(), Value::String(get("solarDate")));
    base.insert("农历".into(), Value::String(get("lunarDate")));
    base.insert(
        "时辰".into(),
        Value::String(format!("{} {}", get("time"), get("timeRange"))),
    );
    base.insert("四柱".into(), Value::String(get("chineseDate")));
    base.insert("五行局".into(), Value::String(get("fiveElementsClass")));
    base.insert("命主".into(), Value::String(get("soul")));
    base.insert("身主".into(), Value::String(get("body")));
    out.insert("命盘".into(), Value::Object(base));

    let mut sh = Map::new();
    for k in ["禄", "权", "科", "忌"] {
        let items: Vec<String> = s
            .get("mutagens")
            .and_then(|m| m.get(k))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|x| {
                        format!(
                            "{}@{}",
                            x.get("star").and_then(|v| v.as_str()).unwrap_or(""),
                            x.get("palace").and_then(|v| v.as_str()).unwrap_or("")
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        sh.insert(k.to_string(), Value::String(items.join(" ")));
    }
    out.insert("生年四化".into(), Value::Object(sh));
    out.insert("宫位".into(), Value::Array(palaces));

    if let Some(h) = horoscope {
        let host = |idx: i64| -> String {
            chart
                .get("palaces")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter()
                        .find(|p| p.get("index").and_then(|i| i.as_i64()) == Some(idx))
                })
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let gz = |scope: &str| -> String {
            let s = h.get(scope).cloned().unwrap_or(Value::Null);
            format!(
                "{}{}",
                s.get("heavenlyStem").and_then(|v| v.as_str()).unwrap_or(""),
                s.get("earthlyBranch").and_then(|v| v.as_str()).unwrap_or("")
            )
        };
        let idx_of = |scope: &str| -> i64 {
            h.get(scope)
                .and_then(|s| s.get("index"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
        };
        let mutagen: String = h
            .get("yearly")
            .and_then(|y| y.get("mutagen"))
            .and_then(|m| m.as_array())
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .filter_map(|(i, v)| {
                        v.as_str()
                            .filter(|s| !s.is_empty())
                            .map(|s| format!("{}{}", s, ["禄", "权", "科", "忌"][i]))
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let mut yun = Map::new();
        yun.insert(
            "虚岁".into(),
            h.get("age")
                .and_then(|a| a.get("nominalAge"))
                .cloned()
                .unwrap_or(Value::Null),
        );
        yun.insert(
            "大限".into(),
            Value::String(format!("{} · 本命{}", gz("decadal"), host(idx_of("decadal")))),
        );
        yun.insert(
            "流年".into(),
            Value::String(format!("{} · 本命{}", gz("yearly"), host(idx_of("yearly")))),
        );
        yun.insert("流年四化".into(), Value::String(mutagen));
        out.insert("运限".into(), Value::Object(yun));
    }

    Value::Object(out)
}

pub fn serve(host: &str, port: u16, public_dir: PathBuf) {
    let addr = format!("{host}:{port}");
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("端口 {port} 绑定失败: {e}");
            std::process::exit(1);
        }
    };
    println!("紫微斗数排盘服务（Rust）已启动: http://{addr}");
    let server = Arc::new(Server { public_dir });
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let server = Arc::clone(&server);
        std::thread::spawn(move || handle(stream, &server));
    }
}

fn handle(stream: TcpStream, server: &Server) {
    let mut writer = match stream.try_clone() {
        Ok(w) => w,
        Err(_) => return,
    };
    let reader_stream = stream;
    let mut reader = BufReader::new(reader_stream);
    loop {
        let req = match read_request(&mut reader) {
            Some(r) => r,
            None => break,
        };
        let (status, ctype, body) = server.respond(&req);
        let head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: *\r\nAccess-Control-Allow-Methods: GET,POST,OPTIONS\r\nConnection: {}\r\n\r\n",
            status,
            status_text(status),
            ctype,
            body.len(),
            if req.keep_alive { "keep-alive" } else { "close" }
        );
        if writer.write_all(head.as_bytes()).is_err() {
            break;
        }
        if writer.write_all(&body).is_err() {
            break;
        }
        let _ = writer.flush();
        if !req.keep_alive {
            break;
        }
    }
}

fn status_text(code: u16) -> &'static str {
    match code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "OK",
    }
}
