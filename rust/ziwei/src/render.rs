//! 服务端渲染一张 4×4 传统布局的命盘 HTML（与 Node 版同款样式）。

use serde_json::Value;

const CSS: &str = r#"
  :root { --ink:#26221c; --paper:#f7f1e6; --line:#c8bba3; --accent:#b5462f; }
  * { box-sizing: border-box; }
  body { margin:0; padding:24px; background:#e9e2d3; color:var(--ink);
         font-family:"Songti SC","STSong","Noto Serif SC",serif; }
  .board { display:grid; grid-template-columns:repeat(4,1fr); grid-template-rows:repeat(4,minmax(158px,auto));
           gap:2px; background:var(--line); border:2px solid var(--line); max-width:1120px; margin:0 auto; }
  .cell { background:var(--paper); padding:8px 10px; display:flex; flex-direction:column; justify-content:space-between; }
  .cell.is-soul { background:#fdf6e4; box-shadow:inset 0 0 0 2px var(--accent); }
  .cell-head { display:flex; justify-content:space-between; align-items:baseline; font-size:12px; }
  .gz { letter-spacing:1px; color:#7c6c52; }
  .pname { font-weight:700; font-size:13px; }
  .tag { display:inline-block; margin-left:4px; padding:0 4px; border-radius:3px; font-size:10px; font-weight:400; color:#fff; }
  .tag.soul { background:var(--accent); }
  .tag.body { background:#7a6a4f; }
  .stars { margin:6px 0; display:flex; flex-wrap:wrap; gap:2px 8px; flex:1; align-content:flex-start; }
  .star { font-size:14px; font-weight:600; }
  .star .b { font-size:10px; margin-left:1px; color:#8a7a5e; font-weight:400; }
  .star .m { font-size:10px; margin-left:2px; padding:0 2px; border-radius:2px; color:#fff; }
  .star.lu .m { background:#2f7a4f; } .star.quan .m { background:#7a4f9c; }
  .star.ke .m { background:#2f5f9c; } .star.ji .m { background:#b5462f; }
  .adjs { display:flex; flex-wrap:wrap; gap:2px 6px; font-size:10px; color:#8a7a5e; }
  .cell-foot { display:flex; justify-content:space-between; font-size:10px; color:#9c8b6e; margin-top:4px; }
  .center { grid-row:2 / span 2; grid-column:2 / span 2; background:#fdf8ec;
            display:flex; flex-direction:column; align-items:center; justify-content:center; gap:5px;
            padding:16px; text-align:center; }
  .center-title { font-size:22px; letter-spacing:8px; color:var(--accent); margin-bottom:6px; }
  .center-row { font-size:13px; color:#4a4133; }
  .center-row b { font-weight:600; }
  .center-row.mono { font-family:ui-monospace,monospace; font-size:11px; color:#8a7a5e; }
  .center-foot { margin-top:8px; font-size:10px; color:#b3a68c; }
  @media (max-width:720px) {
    body { padding:8px; }
    .board { grid-template-rows:repeat(4,minmax(118px,auto)); }
    .star { font-size:12px; } .center-title { font-size:16px; letter-spacing:4px; }
    .center-row { font-size:11px; }
  }
"#;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn s_of(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn grid_pos(branch: &str) -> (usize, usize) {
    match branch {
        "巳" => (0, 0),
        "午" => (0, 1),
        "未" => (0, 2),
        "申" => (0, 3),
        "辰" => (1, 0),
        "酉" => (1, 3),
        "卯" => (2, 0),
        "戌" => (2, 3),
        "寅" => (3, 0),
        "丑" => (3, 1),
        "子" => (3, 2),
        _ => (3, 3),
    }
}

fn star_html(star: &Value) -> String {
    let mutagen = s_of(star, "mutagen");
    let cls = match mutagen.as_str() {
        "禄" => "lu",
        "权" => "quan",
        "科" => "ke",
        "忌" => "ji",
        _ => "",
    };
    let brightness = s_of(star, "brightness");
    let b = if brightness.is_empty() {
        String::new()
    } else {
        format!("<span class=\"b\">{}</span>", esc(&brightness))
    };
    let m = if mutagen.is_empty() {
        String::new()
    } else {
        format!("<span class=\"m\">{}</span>", esc(&mutagen))
    };
    format!(
        "<span class=\"star {}\">{}{}{}</span>",
        cls,
        esc(&s_of(star, "name")),
        b,
        m
    )
}

fn cell_html(p: &Value) -> String {
    let branch = s_of(p, "earthlyBranch");
    let (row, col) = grid_pos(&branch);
    let stars = |key: &str| -> String {
        p.get(key)
            .and_then(|x| x.as_array())
            .map(|a| a.iter().map(star_html).collect::<String>())
            .unwrap_or_default()
    };
    let adjs = p
        .get("adjectiveStars")
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .map(|s| format!("<span class=\"adj\">{}</span>", esc(&s_of(s, "name"))))
                .collect::<String>()
        })
        .unwrap_or_default();
    let is_soul = p.get("isSoulPalace").and_then(|x| x.as_bool()).unwrap_or(false);
    let body_mark = if p.get("isBodyPalace").and_then(|x| x.as_bool()).unwrap_or(false) {
        "<span class=\"tag body\">身</span>"
    } else {
        ""
    };
    let soul_mark = if is_soul { "<span class=\"tag soul\">命</span>" } else { "" };
    let range = p.get("decadal").and_then(|d| d.get("range")).and_then(|r| r.as_array());
    let (a, b) = match range {
        Some(r) => (
            r.first().and_then(|x| x.as_i64()).unwrap_or(0),
            r.get(1).and_then(|x| x.as_i64()).unwrap_or(0),
        ),
        None => (0, 0),
    };

    format!(
        "\n    <div class=\"cell {}\" style=\"grid-row:{};grid-column:{}\">\n      <div class=\"cell-head\">\n        <span class=\"gz\">{}{}</span>\n        <span class=\"pname\">{}{}{}</span>\n      </div>\n      <div class=\"stars\">{}{}</div>\n      <div class=\"adjs\">{}</div>\n      <div class=\"cell-foot\">\n        <span>{}</span>\n        <span>{}-{}</span>\n      </div>\n    </div>",
        if is_soul { "is-soul" } else { "" },
        row + 1,
        col + 1,
        esc(&s_of(p, "heavenlyStem")),
        esc(&branch),
        esc(&s_of(p, "name")),
        soul_mark,
        body_mark,
        stars("majorStars"),
        stars("minorStars"),
        adjs,
        esc(&s_of(p, "changsheng12")),
        a,
        b
    )
}

pub fn render_chart_html(chart: &Value) -> String {
    let s = chart.get("summary").cloned().unwrap_or(Value::Null);
    let cells = chart
        .get("palaces")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().map(cell_html).collect::<String>())
        .unwrap_or_default();
    let center = format!(
        "\n    <div class=\"center\">\n      <div class=\"center-title\">紫微斗數</div>\n      <div class=\"center-row\"><b>{}</b> 阳历</div>\n      <div class=\"center-row\"><b>{}</b> 农历</div>\n      <div class=\"center-row\">{}</div>\n      <div class=\"center-row\">{} · 命主{} · 身主{}</div>\n      <div class=\"center-row\">{}命 · {} · {}</div>\n      <div class=\"center-row mono\">{} {}</div>\n      <div class=\"center-foot\">iztro 排盘引擎</div>\n    </div>",
        esc(&s_of(&s, "solarDate")),
        esc(&s_of(&s, "lunarDate")),
        esc(&s_of(&s, "chineseDate")),
        esc(&s_of(&s, "fiveElementsClass")),
        esc(&s_of(&s, "soul")),
        esc(&s_of(&s, "body")),
        esc(&s_of(&s, "gender")),
        esc(&s_of(&s, "zodiac")),
        esc(&s_of(&s, "sign")),
        esc(&s_of(&s, "time")),
        esc(&s_of(&s, "timeRange")),
    );
    format!(
        "<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>紫微命盘 · {}</title>\n<style>{}</style>\n</head>\n<body>\n  <div class=\"board\">{}{}</div>\n</body>\n</html>",
        esc(&s_of(&s, "solarDate")),
        CSS,
        cells,
        center
    )
}
