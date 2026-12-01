//! 全量盘库（518,400 张本命盘）只读查表。
//!
//! 库在 `data/corpus/`：120 个分片 = 60 甲子 × 2 性别，每片 4320 条，
//! 按 (月, 日, 时辰) 升序排好，所以下标可以直接算：
//! `idx = ((月-1)*30 + (日-1))*12 + 时辰`
//!
//! 分片是 gzip 的 JSONL，单条约 1.6 KB。解压一次约 7 MB，
//! 这里按 LRU 缓存最近几个分片，命中后就是一次数组下标。

use flate2::read::GzDecoder;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// 同时缓存的分数（每片解压后约 7 MB，6 片 ≈ 42 MB）
const CACHE_SHARDS: usize = 6;

pub struct Corpus {
    dir: PathBuf,
    cache: Mutex<Cache>,
}

struct Cache {
    order: Vec<String>,
    lines: HashMap<String, Arc<Vec<String>>>,
}

impl Corpus {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Corpus {
            dir: dir.into(),
            cache: Mutex::new(Cache {
                order: Vec::new(),
                lines: HashMap::new(),
            }),
        }
    }

    pub fn path_for(&self, ganzhi: &str, gender: &str) -> PathBuf {
        self.dir.join(format!("{ganzhi}_{gender}.jsonl.gz"))
    }

    pub fn available(&self) -> bool {
        self.dir.is_dir()
    }

    fn shard(&self, ganzhi: &str, gender: &str) -> Option<Arc<Vec<String>>> {
        let key = format!("{ganzhi}_{gender}");
        {
            let c = self.cache.lock().ok()?;
            if let Some(lines) = c.lines.get(&key) {
                return Some(Arc::clone(lines));
            }
        }
        let path = self.path_for(ganzhi, gender);
        let mut raw = Vec::new();
        let file = std::fs::File::open(&path).ok()?;
        GzDecoder::new(file).read_to_end(&mut raw).ok()?;
        let text = String::from_utf8(raw).ok()?;
        let lines: Vec<String> = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.to_string())
            .collect();
        let arc = Arc::new(lines);

        let mut c = self.cache.lock().ok()?;
        c.order.push(key.clone());
        c.lines.insert(key, Arc::clone(&arc));
        while c.order.len() > CACHE_SHARDS {
            let old = c.order.remove(0);
            c.lines.remove(&old);
        }
        Some(arc)
    }

    /// 按（年干支, 农历月, 农历日, 时辰序号 0=子, 性别）取一条
    pub fn get(&self, ganzhi: &str, month: u8, day: u8, hour: u8, gender: &str) -> Option<Value> {
        if !(1..=12).contains(&month) || !(1..=30).contains(&day) || hour > 11 {
            return None;
        }
        let lines = self.shard(ganzhi, gender)?;
        let idx = (((month - 1) as usize) * 30 + (day - 1) as usize) * 12 + hour as usize;
        let line = lines.get(idx)?;
        let line: &String = line;
        serde_json::from_str(line).ok()
    }

    /// 库里实际有多少分片（给健康检查用）
    pub fn shard_count(&self) -> usize {
        std::fs::read_dir(&self.dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_name().to_string_lossy().ends_with(".jsonl.gz"))
                    .count()
            })
            .unwrap_or(0)
    }
}

pub fn global() -> &'static Corpus {
    static C: OnceLock<Corpus> = OnceLock::new();
    C.get_or_init(|| {
        let dir = std::env::var("CORPUS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| Path::new("data/corpus").to_path_buf());
        Corpus::new(dir)
    })
}

/// 把一条紧凑记录渲染成人/AI 都好读的几行
pub fn render_lines(rec: &Value) -> Vec<String> {
    const Z: [&str; 12] = [
        "子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥",
    ];
    const JU: [&str; 7] = ["", "", "水二局", "木三局", "金四局", "土五局", "火六局"];
    let mut out = Vec::new();
    let arr = match rec.as_array() {
        Some(a) => a,
        None => return out,
    };
    let ju = arr.get(5).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    out.push(format!(
        "{}年 {}月 {}日 {}时 {} · {}",
        arr[0].as_str().unwrap_or(""),
        arr[1].as_u64().unwrap_or(0),
        arr[2].as_u64().unwrap_or(0),
        Z[arr[3].as_u64().unwrap_or(0) as usize],
        arr[4].as_str().unwrap_or(""),
        JU.get(ju).copied().unwrap_or("")
    ));
    if let Some(palaces) = arr.get(6).and_then(|v| v.as_array()) {
        for (i, p) in palaces.iter().enumerate() {
            let f = |n: usize| p.get(n).and_then(|x| x.as_str()).unwrap_or("");
            out.push(format!(
                "{}宫 {:<2} {} 主:{} 辅:{} 小:{} | {}/{}/{}/{}",
                Z[i],
                f(0),
                if f(2).is_empty() {
                    " ".to_string()
                } else {
                    format!("[{}]", f(2))
                },
                f(3),
                f(4),
                f(5),
                f(6),
                f(7),
                f(8),
                f(9)
            ));
        }
    }
    out
}
