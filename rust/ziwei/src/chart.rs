//! 排盘内核：按 iztro 的安星规则逐条复刻。
//!
//! 内部一律用「宫位索引 / 天干序号 / 地支序号」计算，只在输出时才翻译成中文，
//! 这样就不必依赖 i18n 反查（原库的 `kot()`），也不会因为译名撞车算错。

use crate::calendar::{
    lunar_month_days, pillars, solar_to_lunar, xingzuo, year_pillar, Divide, Lunar, Pillars, Solar,
    BRANCHES, TIGER,
};
use crate::data_gen::{BRIGHTNESS, MUTAGEN, NAMES};
use crate::miao_gen::{MIAO, MIAO_MINOR};
use std::collections::HashMap;
use std::sync::OnceLock;

// ---------------- 基础工具 ----------------

fn names() -> &'static HashMap<&'static str, &'static str> {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| NAMES.iter().copied().collect())
}

/// 词条翻译：查不到就原样返回（与原库 `t()` 的行为一致，空串返回空串）
pub fn t(key: &'static str) -> &'static str {
    if key.is_empty() {
        return "";
    }
    // 原项目里多出来的两颗（盘库有、iztro 没有）
    for (k, v) in [("fujie", "副截"), ("fuxun", "副旬")] {
        if k == key {
            return v;
        }
    }
    names().get(key).copied().unwrap_or(key)
}

pub fn fix12(i: i32) -> usize {
    i.rem_euclid(12) as usize
}
pub fn fix10(i: i32) -> usize {
    i.rem_euclid(10) as usize
}

/// 地支序号（子=0）。同时接受中文与 iztro 的拼音键。
pub fn eb(name: &str) -> i32 {
    match name {
        "子" | "zi" => 0,
        "丑" | "chou" => 1,
        "寅" | "yin" => 2,
        "卯" | "mao" => 3,
        "辰" | "chen" => 4,
        "巳" | "si" => 5,
        "午" | "wu" | "woo" => 6,
        "未" | "wei" => 7,
        "申" | "shen" => 8,
        "酉" | "you" => 9,
        "戌" | "xu" => 10,
        "亥" | "hai" => 11,
        _ => -1,
    }
}

/// 地支名 -> 宫位索引（寅=0）。
///
/// 原库的安星表里混着拼错的 'woo'（本意是午），靠 i18n 反查恰好落到「午」；
/// 这里显式归一，免得靠巧合。
pub fn pe(name: &str) -> i32 {
    fix12(eb(name) - 2) as i32
}

pub const PALACES: [&str; 12] = [
    "soulPalace",
    "parentsPalace",
    "spiritPalace",
    "propertyPalace",
    "careerPalace",
    "friendsPalace",
    "surfacePalace",
    "healthPalace",
    "wealthPalace",
    "childrenPalace",
    "spousePalace",
    "siblingsPalace",
];

pub const SIHUA: [&str; 4] = ["sihuaLu", "sihuaQuan", "sihuaKe", "sihuaJi"];

const FIVE_NAMES: [&str; 5] = ["wood3rd", "metal4th", "water2nd", "fire6th", "earth5th"];
const FIVE_VALUES: [u8; 5] = [3, 4, 2, 6, 5];

/// 安星口径。Wenmo = 盘库/文墨天机那套，Iztro = 原来的 iztro 表。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum School {
    Wenmo,
    Iztro,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alg {
    Default,
    Zhongzhou,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AgeDivide {
    Normal,
    Birthday,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DayDivide {
    Current,
    Forward,
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub school: School,
    pub algorithm: Alg,
    pub year_divide: Divide,
    pub horoscope_divide: Divide,
    pub age_divide: AgeDivide,
    pub day_divide: DayDivide,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            school: School::Wenmo,
            algorithm: Alg::Default,
            year_divide: Divide::Normal,
            horoscope_divide: Divide::Normal,
            age_divide: AgeDivide::Normal,
            day_divide: DayDivide::Forward,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gender {
    Male,
    Female,
}

impl Gender {
    fn yang(self) -> bool {
        matches!(self, Gender::Male)
    }
}

// ---------------- 星 ----------------

#[derive(Clone, Debug)]
pub struct Star {
    pub key: &'static str,
    pub kind: &'static str,
    pub scope: &'static str,
    pub brightness: Option<&'static str>,
    pub mutagen: Option<&'static str>,
}

impl Star {
    fn new(key: &'static str, kind: &'static str, scope: &'static str) -> Self {
        Star {
            key,
            kind,
            scope,
            brightness: None,
            mutagen: None,
        }
    }
    fn with_bright(mut self, palace: usize, school: School) -> Self {
        self.brightness = Some(brightness(self.key, palace, school));
        self
    }
    fn with_mutagen(mut self, year_stem: u8) -> Self {
        self.mutagen = Some(mutagen(self.key, year_stem));
        self
    }
}

pub fn brightness(star: &'static str, palace: usize, school: School) -> &'static str {
    match school {
        School::Iztro => {
            for (key, arr) in BRIGHTNESS {
                if *key == star {
                    return arr[fix12(palace as i32)];
                }
            }
            ""
        }
        School::Wenmo => {
            // 文墨/盘库口径：表按「星名 + 宫位」，小星只填观测到的格子
            let zh = t(star);
            if let Some((_, arr)) = MIAO.iter().find(|(name, _)| *name == zh) {
                return arr[fix12(palace as i32)];
            }
            if let Some((_, cells)) = MIAO_MINOR.iter().find(|(name, _)| *name == zh) {
                let idx = fix12(palace as i32) as u8;
                return cells
                    .iter()
                    .find(|(i, _)| *i == idx)
                    .map(|(_, v)| *v)
                    .unwrap_or("");
            }
            ""
        }
    }
}

pub fn mutagen(star: &str, year_stem: u8) -> &'static str {
    let mutager = &MUTAGEN[year_stem as usize].1;
    match mutager.iter().position(|s| *s == star) {
        Some(i) => SIHUA[i],
        None => "",
    }
}

/// 四化名（天干 -> [禄,权,科,忌] 的星曜 key）
pub fn mutagens_of(stem: u8) -> [&'static str; 4] {
    MUTAGEN[stem as usize].1
}

// ---------------- 盘面结构 ----------------

#[derive(Clone, Copy, Debug)]
pub struct Decadal {
    pub start: u16,
    pub end: u16,
    pub stem: u8,
    pub branch: u8,
}

#[derive(Clone, Debug)]
pub struct Palace {
    pub index: usize,
    pub name: &'static str,
    pub is_body: bool,
    pub is_original: bool,
    pub stem: u8,
    pub branch: u8,
    pub major: Vec<Star>,
    pub minor: Vec<Star>,
    pub adj: Vec<Star>,
    pub changsheng: &'static str,
    pub boshi: &'static str,
    pub jiangqian: &'static str,
    pub suiqian: &'static str,
    pub decadal: Decadal,
    pub ages: [u16; 10],
}

#[derive(Clone, Debug)]
pub struct Chart {
    pub gender: Gender,
    pub solar: Solar,
    /// 调用方传入的原始日期串，输出时原样回填（与 Node 版一致）
    pub solar_text: String,
    pub lunar: Lunar,
    pub pillars: Pillars,
    pub time_index: u8,
    pub sign: &'static str,
    pub zodiac: &'static str,
    pub soul_branch: u8,
    pub body_branch: u8,
    pub soul_star: &'static str,
    pub body_star: &'static str,
    pub five_elements: &'static str,
    pub palaces: Vec<Palace>,
    pub config: Config,
}

impl Chart {
    pub fn soul_index(&self) -> usize {
        self.palaces
            .iter()
            .find(|p| p.name == "soulPalace")
            .map(|p| p.index)
            .unwrap_or(0)
    }
    pub fn body_index(&self) -> usize {
        self.palaces
            .iter()
            .find(|p| p.is_body)
            .map(|p| p.index)
            .unwrap_or(0)
    }
    pub fn palace_by_name(&self, name: &str) -> Option<&Palace> {
        self.palaces.iter().find(|p| p.name == name)
    }
    pub fn palace(&self, idx: usize) -> &Palace {
        &self.palaces[idx]
    }
}

// ---------------- 安星 ----------------

struct SoulBody {
    soul: i32,
    body: i32,
    soul_stem: u8,
    soul_branch: u8,
}

fn fix_lunar_month_index(solar: Solar, time_index: u8, fix_leap: bool) -> i32 {
    let lunar = solar_to_lunar(solar).unwrap();
    let need = lunar.leap && fix_leap && lunar.day > 15 && time_index != 12;
    fix12(lunar.month as i32 - 1 + if need { 1 } else { 0 }) as i32
}

fn soul_and_body(solar: Solar, time_index: u8, fix_leap: bool, cfg: &Config) -> SoulBody {
    let p = pillars(solar, time_index, cfg.year_divide, cfg.horoscope_divide);
    let hour_branch = p.hourly.branch as i32;
    let month_index = fix_lunar_month_index(solar, time_index, fix_leap);
    let soul = fix12(month_index - hour_branch) as i32;
    let body = fix12(month_index + hour_branch) as i32;
    let start_stem = TIGER[p.yearly.stem as usize];
    SoulBody {
        soul,
        body,
        soul_stem: fix10(start_stem as i32 + soul) as u8,
        soul_branch: fix12(soul + 2) as u8,
    }
}

pub fn five_elements_of(stem: u8, branch: u8) -> &'static str {
    let hs = stem as i32 / 2 + 1;
    let bs = fix12(branch as i32) as i32 % 6 / 2 + 1;
    let mut idx = hs + bs;
    while idx > 5 {
        idx -= 5;
    }
    FIVE_NAMES[(idx - 1) as usize]
}

fn five_value(name: &str) -> u8 {
    match name {
        "wood3rd" => 3,
        "metal4th" => 4,
        "water2nd" => 2,
        "fire6th" => 6,
        _ => 5,
    }
}

pub fn palace_names(from: i32) -> [&'static str; 12] {
    let mut out = [""; 12];
    for i in 0..12 {
        out[i] = PALACES[fix12(i as i32 - from)];
    }
    out
}

struct StartIndex {
    ziwei: i32,
    tianfu: i32,
}

fn start_index(solar: Solar, time_index: u8, _fix_leap: bool, cfg: &Config, sb: &SoulBody) -> StartIndex {
    let lunar = solar_to_lunar(solar).unwrap();
    let five = five_value(five_elements_of(sb.soul_stem, sb.soul_branch));
    let max_days = lunar_month_days(lunar.year, lunar.month, lunar.leap) as i32;
    let mut day = lunar.day as i32;
    if time_index == 12 && cfg.day_divide != DayDivide::Current {
        day += 1;
    }
    if day > max_days {
        day -= max_days;
    }
    let mut offset = 0i32;
    let mut quotient;
    loop {
        let divisor = day + offset;
        quotient = divisor / five as i32;
        if divisor % five as i32 == 0 {
            break;
        }
        offset += 1;
    }
    quotient %= 12;
    let mut ziwei = quotient - 1;
    if offset % 2 == 0 {
        ziwei += offset;
    } else {
        ziwei -= offset;
    }
    let ziwei = fix12(ziwei) as i32;
    StartIndex {
        ziwei,
        tianfu: fix12(12 - ziwei) as i32,
    }
}

pub struct LuMa {
    pub lu: i32,
    pub ma: i32,
    pub yang: i32,
    pub tuo: i32,
}

pub fn lu_yang_tuo_ma(stem: u8, branch: u8) -> LuMa {
    let ma = match branch {
        2 | 6 | 10 => pe("shen"),
        8 | 0 | 4 => pe("yin"),
        5 | 9 | 1 => pe("hai"),
        _ => pe("si"),
    };
    let lu = match stem {
        0 => pe("yin"),
        1 => pe("mao"),
        2 | 4 => pe("si"),
        3 | 5 => pe("woo"),
        6 => pe("shen"),
        7 => pe("you"),
        8 => pe("hai"),
        _ => pe("zi"),
    };
    LuMa {
        lu,
        ma,
        yang: fix12(lu + 1) as i32,
        tuo: fix12(lu - 1) as i32,
    }
}

pub fn kui_yue(stem: u8) -> (i32, i32) {
    match stem {
        0 | 4 | 6 => (pe("chou"), pe("wei")),
        1 | 5 => (pe("zi"), pe("shen")),
        7 => (pe("woo"), pe("yin")),
        2 | 3 => (pe("hai"), pe("you")),
        _ => (pe("mao"), pe("si")),
    }
}

fn zuo_you(month: u8) -> (i32, i32) {
    (
        fix12(pe("chen") + month as i32 - 1) as i32,
        fix12(pe("xu") - (month as i32 - 1)) as i32,
    )
}

fn chang_qu(time_index: u8) -> (i32, i32) {
    (
        fix12(pe("xu") - time_index as i32) as i32,
        fix12(pe("chen") + time_index as i32) as i32,
    )
}

pub fn chang_qu_by_stem(stem: u8) -> (i32, i32) {
    match stem {
        0 => (pe("si"), pe("you")),
        1 => (pe("woo"), pe("shen")),
        2 | 4 => (pe("shen"), pe("woo")),
        3 | 5 => (pe("you"), pe("si")),
        6 => (pe("hai"), pe("mao")),
        7 => (pe("zi"), pe("yin")),
        8 => (pe("yin"), pe("zi")),
        _ => (pe("mao"), pe("hai")),
    }
}

fn huo_ling(branch: u8, time_index: u8) -> (i32, i32) {
    let t = fix12(time_index as i32) as i32;
    let (h, l) = match branch {
        2 | 6 | 10 => (pe("chou"), pe("mao")),
        8 | 0 | 4 => (pe("yin"), pe("xu")),
        5 | 9 | 1 => (pe("mao"), pe("xu")),
        _ => (pe("you"), pe("xu")),
    };
    (fix12(h + t) as i32, fix12(l + t) as i32)
}

fn kong_jie(time_index: u8) -> (i32, i32) {
    let t = fix12(time_index as i32) as i32;
    let hai = pe("hai");
    (fix12(hai - t) as i32, fix12(hai + t) as i32)
}

pub fn luan_xi(branch: u8) -> (i32, i32) {
    let hl = fix12(pe("mao") - branch as i32) as i32;
    (hl, fix12(hl + 6) as i32)
}

struct YearlyIndex {
    xianchi: i32,
    huagai: i32,
    guchen: i32,
    guasu: i32,
    tiancai: i32,
    tianshou: i32,
    tianchu: i32,
    posui: i32,
    feilian: i32,
    longchi: i32,
    fengge: i32,
    tianku: i32,
    tianxu: i32,
    tianguan: i32,
    tianfu: i32,
    tiande: i32,
    yuede: i32,
    tiankong: i32,
    jielu: i32,
    kongwang: i32,
    xunkong: i32,
    tianshi: i32,
    tianshang: i32,
    jiekong: i32,
    jiesha_adj: i32,
    nianjie: i32,
    dahao_adj: i32,
}

fn huagai_xianchi(branch: u8) -> (i32, i32) {
    match branch {
        2 | 6 | 10 => (pe("xu"), pe("mao")),
        8 | 0 | 4 => (pe("chen"), pe("you")),
        5 | 9 | 1 => (pe("chou"), pe("woo")),
        _ => (pe("wei"), pe("zi")),
    }
}

fn gu_gua(branch: u8) -> (i32, i32) {
    match branch {
        2 | 3 | 4 => (pe("si"), pe("chou")),
        5 | 6 | 7 => (pe("shen"), pe("chen")),
        8 | 9 | 10 => (pe("hai"), pe("wei")),
        _ => (pe("yin"), pe("xu")),
    }
}

fn jiesha_adj(branch: u8) -> i32 {
    match branch {
        8 | 0 | 4 => 3,
        11 | 3 | 7 => 6,
        2 | 6 | 10 => 9,
        _ => 0,
    }
}

fn dahao_adj(branch: u8) -> i32 {
    const MATCHED: [&str; 12] = [
        "weiEarthly",
        "wuEarthly",
        "youEarthly",
        "shenEarthly",
        "haiEarthly",
        "xuEarthly",
        "chouEarthly",
        "ziEarthly",
        "maoEarthly",
        "yinEarthly",
        "siEarthly",
        "chenEarthly",
    ];
    let name = MATCHED[branch as usize];
    let short = match name {
        "weiEarthly" => "wei",
        "wuEarthly" => "woo",
        "youEarthly" => "you",
        "shenEarthly" => "shen",
        "haiEarthly" => "hai",
        "xuEarthly" => "xu",
        "chouEarthly" => "chou",
        "ziEarthly" => "zi",
        "maoEarthly" => "mao",
        "yinEarthly" => "yin",
        "siEarthly" => "si",
        _ => "chen",
    };
    pe(short)
}

pub fn nianjie(branch: u8) -> i32 {
    const T: [&str; 12] = ["xu", "you", "shen", "wei", "woo", "si", "chen", "mao", "yin", "chou", "zi", "hai"];
    pe(T[branch as usize])
}

fn tianshi_tianshang(gender: Gender, branch: u8, soul: i32, alg: Alg) -> (i32, i32) {
    let yinyang = branch as i32 % 2;
    let same = (yinyang == 0) == gender.yang();
    let mut tianshang = fix12(5 + soul) as i32; // friendsPalace = 5
    let mut tianshi = fix12(7 + soul) as i32; // healthPalace = 7
    if alg == Alg::Zhongzhou && !same {
        std::mem::swap(&mut tianshi, &mut tianshang);
    }
    (tianshi, tianshang)
}

fn yearly_index(solar: Solar, time_index: u8, gender: Gender, _fix_leap: bool, cfg: &Config, sb: &SoulBody) -> YearlyIndex {
    // 年系杂曜按 horoscopeDivide 取年干支（原库 behavior，与主星用的 yearDivide 不同）
    let yp = year_pillar(solar, time_index, cfg.horoscope_divide);
    let stem = yp.stem;
    let branch = yp.branch;
    let (huagai, xianchi) = huagai_xianchi(branch);
    let (guchen, guasu) = gu_gua(branch);
    let tiancai = fix12(sb.soul + branch as i32) as i32;
    let tianshou = fix12(sb.body + branch as i32) as i32;
    const TIANCHU: [&str; 10] = ["si", "woo", "zi", "si", "woo", "shen", "yin", "woo", "you", "hai"];
    let tianchu = pe(TIANCHU[stem as usize]);
    const POSUI: [&str; 3] = ["si", "chou", "you"];
    let posui = pe(POSUI[branch as usize % 3]);
    const FEILIAN: [&str; 12] = ["shen", "you", "xu", "si", "woo", "wei", "yin", "mao", "chen", "hai", "zi", "chou"];
    let feilian = pe(FEILIAN[branch as usize]);
    let longchi = fix12(pe("chen") + branch as i32) as i32;
    let fengge = fix12(pe("xu") - branch as i32) as i32;
    let tianku = fix12(pe("woo") - branch as i32) as i32;
    let tianxu = fix12(pe("woo") + branch as i32) as i32;
    const TIANGUAN: [&str; 10] = ["wei", "chen", "si", "yin", "mao", "you", "hai", "you", "xu", "woo"];
    let tianguan = pe(TIANGUAN[stem as usize]);
    const TIANFU: [&str; 10] = ["you", "shen", "zi", "hai", "mao", "yin", "woo", "si", "woo", "si"];
    let tianfu = pe(TIANFU[stem as usize]);
    let tiande = fix12(pe("you") + branch as i32) as i32;
    let yuede = fix12(pe("si") + branch as i32) as i32;
    let tiankong = fix12(pe(BRANCHES[branch as usize]) + 1) as i32;
    const JIELU: [&str; 5] = ["shen", "woo", "chen", "yin", "zi"];
    let jielu = pe(JIELU[stem as usize % 5]);
    const KONGWANG: [&str; 5] = ["you", "wei", "si", "mao", "chou"];
    let kongwang = pe(KONGWANG[stem as usize % 5]);
    let mut xunkong = fix12(pe(BRANCHES[branch as usize]) + 9 - stem as i32 + 1) as i32;
    let yinyang = branch as i32 % 2;
    if yinyang != xunkong % 2 {
        xunkong = fix12(xunkong + 1) as i32;
    }
    let jiekong = if yinyang == 0 { jielu } else { kongwang };
    let (tianshi, tianshang) = tianshi_tianshang(gender, branch, sb.soul, cfg.algorithm);
    YearlyIndex {
        xianchi,
        huagai,
        guchen,
        guasu,
        tiancai,
        tianshou,
        tianchu,
        posui,
        feilian,
        longchi,
        fengge,
        tianku,
        tianxu,
        tianguan,
        tianfu,
        tiande,
        yuede,
        tiankong,
        jielu,
        kongwang,
        xunkong,
        tianshi,
        tianshang,
        jiekong,
        jiesha_adj: jiesha_adj(branch),
        nianjie: nianjie(branch),
        dahao_adj: dahao_adj(branch),
    }
}

struct MonthlyIndex {
    yuejie: i32,
    tianyao: i32,
    tianxing: i32,
    yinsha: i32,
    tianyue: i32,
    tianwu: i32,
}

fn monthly_index(month_index: i32) -> MonthlyIndex {
    const JIESHEN: [&str; 6] = ["shen", "xu", "zi", "yin", "chen", "woo"];
    const YINSHA: [&str; 6] = ["yin", "zi", "xu", "shen", "woo", "chen"];
    const TIANYUE: [&str; 12] = ["xu", "si", "chen", "yin", "wei", "mao", "hai", "wei", "yin", "woo", "xu", "yin"];
    const TIANWU: [&str; 4] = ["si", "shen", "yin", "hai"];
    MonthlyIndex {
        yuejie: pe(JIESHEN[(month_index / 2) as usize]),
        tianyao: fix12(pe("chou") + month_index) as i32,
        tianxing: fix12(pe("you") + month_index) as i32,
        yinsha: pe(YINSHA[(month_index % 6) as usize]),
        tianyue: pe(TIANYUE[month_index as usize]),
        tianwu: pe(TIANWU[(month_index % 4) as usize]),
    }
}

/// 年系 12 神（岁前 / 将前）
pub fn yearly12(branch: u8, alg: Alg) -> ([&'static str; 12], [&'static str; 12]) {
    let mut suiqian = [""; 12];
    let ts: [&'static str; 12] = if alg == Alg::Zhongzhou {
        [
            "suijian", "huiqi", "sangmen", "guansuo", "gwanfu", "xiaohao", "suipo", "longde", "baihu",
            "tiande", "diaoke", "bingfu",
        ]
    } else {
        [
            "suijian", "huiqi", "sangmen", "guansuo", "gwanfu", "xiaohao", "dahao", "longde", "baihu",
            "tiande", "diaoke", "bingfu",
        ]
    };
    for (i, key) in ts.iter().enumerate() {
        suiqian[fix12(pe(BRANCHES[branch as usize]) + i as i32)] = key;
    }
    let mut jiangqian = [""; 12];
    let jq: [&'static str; 12] = [
        "jiangxing", "panan", "suiyi", "xiishen", "huagai", "jiesha", "zhaisha", "tiansha", "zhibei",
        "xianchi", "yuesha", "wangshen",
    ];
    let start = match branch {
        2 | 6 | 10 => pe("woo"),
        8 | 0 | 4 => pe("zi"),
        5 | 9 | 1 => pe("you"),
        _ => pe("mao"),
    };
    for (i, key) in jq.iter().enumerate() {
        jiangqian[fix12(start + i as i32)] = key;
    }
    (suiqian, jiangqian)
}

fn changsheng12(sb: &SoulBody, gender: Gender, year_branch: u8) -> [&'static str; 12] {
    let five = five_value(five_elements_of(sb.soul_stem, sb.soul_branch));
    let start = match five {
        2 => pe("shen"),
        3 => pe("hai"),
        4 => pe("si"),
        5 => pe("shen"),
        _ => pe("yin"),
    };
    const S: [&str; 12] = [
        "changsheng", "muyu", "guandai", "linguan", "diwang", "shuai", "bing", "si", "mu", "jue", "tai",
        "yang",
    ];
    let forward = (year_branch as i32 % 2 == 0) == gender.yang();
    let mut out = [""; 12];
    for (i, key) in S.iter().enumerate() {
        let idx = if forward { start + i as i32 } else { start - i as i32 };
        out[fix12(idx)] = key;
    }
    out
}

fn boshi12(gender: Gender, year_branch: u8, lu: i32) -> [&'static str; 12] {
    const S: [&str; 12] = [
        "boshi", "lishi", "qinglong", "xiaohao", "jiangjun", "zhoushu", "faylian", "xishen", "bingfu",
        "dahao", "fubing", "guanfu",
    ];
    let forward = (year_branch as i32 % 2 == 0) == gender.yang();
    let mut out = [""; 12];
    for (i, key) in S.iter().enumerate() {
        let idx = if forward { lu + i as i32 } else { lu - i as i32 };
        out[fix12(idx)] = key;
    }
    out
}

fn age_index(year_branch: u8) -> i32 {
    match year_branch {
        2 | 6 | 10 => pe("chen"),
        8 | 0 | 4 => pe("xu"),
        5 | 9 | 1 => pe("wei"),
        _ => pe("chou"),
    }
}

// ---------------- 主流程 ----------------

pub fn build(solar: Solar, time_index: u8, gender: Gender, fix_leap: bool, cfg: Config) -> Chart {
    let lunar = solar_to_lunar(solar).expect("date out of supported range");
    let mut ti = time_index;
    if cfg.day_divide == DayDivide::Current && ti >= 12 {
        ti = 0;
    }
    let p = pillars(solar, ti, cfg.year_divide, cfg.horoscope_divide);
    let sb = soul_and_body(solar, ti, fix_leap, &cfg);
    let names = palace_names(sb.soul);
    let year_stem = p.yearly.stem;
    let year_branch = p.yearly.branch;

    let mut major: Vec<Vec<Star>> = vec![Vec::new(); 12];
    let mut minor: Vec<Vec<Star>> = vec![Vec::new(); 12];
    let mut adj: Vec<Vec<Star>> = vec![Vec::new(); 12];

    // --- 主星 ---
    let start = start_index(solar, ti, fix_leap, &cfg, &sb);
    const ZIWEI_GROUP: [&str; 9] = [
        "ziweiMaj", "tianjiMaj", "", "taiyangMaj", "wuquMaj", "tiantongMaj", "", "", "lianzhenMaj",
    ];
    const TIANFU_GROUP: [&str; 11] = [
        "tianfuMaj", "taiyinMaj", "tanlangMaj", "jumenMaj", "tianxiangMaj", "tianliangMaj", "qishaMaj",
        "", "", "", "pojunMaj",
    ];
    for (i, key) in ZIWEI_GROUP.iter().enumerate() {
        if key.is_empty() {
            continue;
        }
        let idx = fix12(start.ziwei - i as i32);
        major[idx].push(Star::new(key, "major", "origin").with_bright(idx, cfg.school).with_mutagen(year_stem));
    }
    for (i, key) in TIANFU_GROUP.iter().enumerate() {
        if key.is_empty() {
            continue;
        }
        let idx = fix12(start.tianfu + i as i32);
        major[idx].push(Star::new(key, "major", "origin").with_bright(idx, cfg.school).with_mutagen(year_stem));
    }

    // --- 辅星 ---
    let month_index = fix_lunar_month_index(solar, ti, fix_leap);
    let (zuo, you) = zuo_you((month_index + 1) as u8);
    let (chang, qu) = chang_qu(ti);
    let (kui, yue) = kui_yue(year_stem);
    let (huo, ling) = huo_ling(year_branch, ti);
    let (kong, jie) = kong_jie(ti);
    let lm = lu_yang_tuo_ma(year_stem, year_branch);

    let simple_minor: [(i32, &'static str, &'static str, bool); 14] = [
        (zuo, "zuofuMin", "soft", true),
        (you, "youbiMin", "soft", true),
        (chang, "wenchangMin", "soft", true),
        (qu, "wenquMin", "soft", true),
        (kui, "tiankuiMin", "soft", false),
        (yue, "tianyueMin", "soft", false),
        (lm.lu, "lucunMin", "lucun", false),
        (lm.ma, "tianmaMin", "tianma", false),
        (kong, "dikongMin", "tough", false),
        (jie, "dijieMin", "tough", false),
        (huo, "huoxingMin", "tough", false),
        (ling, "lingxingMin", "tough", false),
        (lm.yang, "qingyangMin", "tough", false),
        (lm.tuo, "tuoluoMin", "tough", false),
    ];
    for (idx, key, kind, with_mutagen) in simple_minor {
        let i = fix12(idx);
        let mut star = Star::new(key, kind, "origin").with_bright(i, cfg.school);
        if with_mutagen {
            star = star.with_mutagen(year_stem);
        }
        minor[i].push(star);
    }

    // --- 杂曜 ---
    let yi = yearly_index(solar, ti, gender, fix_leap, &cfg, &sb);
    let horo_year = year_pillar(solar, ti, cfg.horoscope_divide);
    let mi = monthly_index(month_index);
    let lunar_day = lunar.day;
    let day_index = if ti >= 12 { lunar_day as i32 } else { lunar_day as i32 - 1 };
    let santai = fix12((zuo + day_index) % 12) as i32;
    let bazuo = fix12((you - day_index) % 12) as i32;
    let enguang = fix12((chang + day_index) % 12 - 1) as i32;
    let tiangui = fix12((qu + day_index) % 12 - 1) as i32;
    let taifu = fix12(pe("woo") + fix12(ti as i32) as i32) as i32;
    let fenggao = fix12(pe("yin") + fix12(ti as i32) as i32) as i32;
    let (hongluan, tianxi) = luan_xi(year_branch);
    let (suiqian, jiangqian) = yearly12(horo_year.branch, cfg.algorithm);

    // 文墨口径里这几颗按「年支」安，iztro 按月安，两套都留着
    const JIESHEN_YB: [i32; 12] = [6, 8, 2, 10, 6, 8, 2, 10, 6, 8, 2, 10];
    const YINSHA_YB: [i32; 12] = [4, 1, 2, 10, 4, 1, 2, 10, 4, 1, 2, 10];
    const TIANWU_YB: [i32; 12] = [11, 8, 2, 11, 11, 8, 2, 11, 11, 8, 2, 11];
    const DAHAO_YB: [i32; 12] = [3, 2, 5, 8, 3, 2, 5, 8, 3, 2, 5, 8];
    const JIESHA_YB: [i32; 12] = [5, 2, 11, 8, 5, 2, 11, 8, 5, 2, 11, 8];
    // 年干 -> （截空, 副截），阴干互换
    // 天官：文墨口径与 iztro 表在后四干不同（庚戌 辛申 壬午 癸午）
    const TIANGUAN_WENMO: [i32; 10] = [7, 4, 5, 2, 3, 9, 10, 8, 6, 6];
    const JIEKONG_STEM: [(i32, i32); 10] = [
        (8, 9), (6, 7), (4, 5), (2, 3), (0, 1), (8, 9), (6, 7), (4, 5), (2, 3), (0, 1),
    ];

    let mut adj_list: Vec<(i32, &'static str, &'static str)> = Vec::with_capacity(48);
    let wenmo = cfg.school == School::Wenmo;
    let yb = year_branch as usize;
    // 下面几张表存的是「地支序号（子=0）」，输出要的是「宫位序号（寅=0）」
    let zb = |branch: i32| fix12(branch - 2) as i32;

    // 解神：文墨按年支，iztro 按月解
    let jieshen_idx = if wenmo { zb(JIESHEN_YB[yb]) } else { mi.yuejie };
    let tianwu_idx = if wenmo { zb(TIANWU_YB[yb]) } else { mi.tianwu };
    let yinsha_idx = if wenmo { zb(YINSHA_YB[yb]) } else { mi.yinsha };
    let feilian_idx = if wenmo { zb(8 + yb as i32) } else { yi.feilian };

    adj_list.push((hongluan, "hongluan", "flower"));
    adj_list.push((tianxi, "tianxi", "flower"));
    adj_list.push((mi.tianyao, "tianyao", "flower"));
    adj_list.push((yi.xianchi, "xianchi", "flower"));
    adj_list.push((jieshen_idx, "jieshen", "helper"));
    adj_list.push((santai, "santai", "adjective"));
    adj_list.push((bazuo, "bazuo", "adjective"));
    adj_list.push((enguang, "engguang", "adjective"));
    adj_list.push((tiangui, "tiangui", "adjective"));
    adj_list.push((yi.longchi, "longchi", "adjective"));
    adj_list.push((yi.fengge, "fengge", "adjective"));
    adj_list.push((yi.tiancai, "tiancai", "adjective"));
    adj_list.push((yi.tianshou, "tianshou", "adjective"));
    adj_list.push((taifu, "taifu", "adjective"));
    adj_list.push((fenggao, "fenggao", "adjective"));
    adj_list.push((tianwu_idx, "tianwu", "adjective"));
    adj_list.push((yi.huagai, "huagai", "adjective"));
    adj_list.push((if wenmo { zb(TIANGUAN_WENMO[year_stem as usize]) } else { yi.tianguan }, "tianguan", "adjective"));
    adj_list.push((yi.tianfu, "tianfu", "adjective"));
    adj_list.push((yi.tianchu, "tianchu", "adjective"));
    adj_list.push((mi.tianyue, "tianyue", "adjective"));
    adj_list.push((yi.tiande, "tiande", "adjective"));
    adj_list.push((yi.yuede, "yuede", "adjective"));
    adj_list.push((yi.tiankong, "tiankong", "adjective"));

    if wenmo {
        // 截空 / 副截 / 旬空 / 副旬：阳干顺、阴干逆（与原项目一致）
        let yang = year_stem % 2 == 0;
        let (jk_a, jk_b) = JIEKONG_STEM[year_stem as usize];
        let (jk1, jk2) = if yang { (jk_a, jk_b) } else { (jk_b, jk_a) };
        adj_list.push((zb(jk1), "jiekong", "adjective"));
        adj_list.push((zb(jk2), "fujie", "adjective"));

        // 年干支所在旬的空亡
        let mut gz_index = 0usize;
        for i in 0..60usize {
            if i % 10 == year_stem as usize && i % 12 == year_branch as usize {
                gz_index = i;
                break;
            }
        }
        let head_zhi = (gz_index - gz_index % 10) % 12;
        let (xk_a, xk_b) = (
            fix12(head_zhi as i32 + 10) as i32,
            fix12(head_zhi as i32 + 11) as i32,
        );
        let (xk1, xk2) = if yang { (xk_a, xk_b) } else { (xk_b, xk_a) };
        adj_list.push((zb(xk1), "xunkong", "adjective"));
        adj_list.push((zb(xk2), "fuxun", "adjective"));

        // 这三颗盘库在宫内也会列
        adj_list.push((zb(DAHAO_YB[yb]), "dahao", "adjective"));
        adj_list.push((zb(yb as i32 + 7), "longde", "adjective"));
        adj_list.push((zb(JIESHA_YB[yb]), "jiesha", "adjective"));
    } else {
        adj_list.push((yi.xunkong, "xunkong", "adjective"));
        if cfg.algorithm != Alg::Zhongzhou {
            adj_list.push((yi.jielu, "jielu", "adjective"));
            adj_list.push((yi.kongwang, "kongwang", "adjective"));
        } else {
            if let Some(pos) = suiqian.iter().position(|k| *k == "longde") {
                adj_list.push((pos as i32, "longde", "adjective"));
            }
            adj_list.push((yi.jiekong, "jiekong", "adjective"));
            adj_list.push((yi.jiesha_adj, "jieshaAdj", "adjective"));
            adj_list.push((yi.dahao_adj, "dahao", "adjective"));
        }
    }

    adj_list.push((yi.guchen, "guchen", "adjective"));
    adj_list.push((yi.guasu, "guasu", "adjective"));
    adj_list.push((feilian_idx, "feilian", "adjective"));
    adj_list.push((yi.posui, "posui", "adjective"));
    adj_list.push((mi.tianxing, "tianxing", "adjective"));
    adj_list.push((yinsha_idx, "yinsha", "adjective"));
    adj_list.push((yi.tianku, "tianku", "adjective"));
    adj_list.push((yi.tianxu, "tianxu", "adjective"));
    adj_list.push((yi.tianshi, "tianshi", "adjective"));
    adj_list.push((yi.tianshang, "tianshang", "adjective"));
    adj_list.push((yi.nianjie, "nianjie", "helper"));

    for (idx, key, kind) in adj_list {
        let i = fix12(idx);
        let mut star = Star::new(key, kind, "origin");
        if wenmo {
            // 小星庙旺：只标观测到的格子，没有就不带标签
            let b = brightness(key, i, cfg.school);
            if !b.is_empty() {
                star.brightness = Some(b);
            }
        }
        adj[i].push(star);
    }

    // --- 大限 / 小限 ---
    let five = five_value(five_elements_of(sb.soul_stem, sb.soul_branch));
    let start_stem = TIGER[year_stem as usize];
    let mut decadals = vec![Decadal { start: 0, end: 0, stem: 0, branch: 0 }; 12];
    let forward = (year_branch as i32 % 2 == 0) == gender.yang();
    for i in 0..12i32 {
        let idx = if forward { fix12(sb.soul + i) } else { fix12(sb.soul - i) };
        let s = five as u16 + 10 * i as u16;
        decadals[idx] = Decadal {
            start: s,
            end: s + 9,
            stem: fix10(start_stem as i32 + idx as i32) as u8,
            branch: fix12(2 + idx as i32) as u8,
        };
    }
    let age_start = age_index(year_branch);
    let mut ages = [[0u16; 10]; 12];
    for i in 0..12i32 {
        let mut row = [0u16; 10];
        for (j, slot) in row.iter_mut().enumerate() {
            *slot = (12 * j as i32 + i + 1) as u16;
        }
        let idx = if gender == Gender::Male {
            fix12(age_start + i)
        } else {
            fix12(age_start - i)
        };
        ages[idx] = row;
    }

    let cs = changsheng12(&sb, gender, year_branch);
    let bs = boshi12(gender, year_branch, lm.lu);

    let mut palaces = Vec::with_capacity(12);
    for i in 0..12usize {
        let stem = fix10(start_stem as i32 + i as i32) as u8;
        let branch = fix12(2 + i as i32) as u8;
        palaces.push(Palace {
            index: i,
            name: names[i],
            is_body: sb.body as usize == i,
            is_original: !matches!(branch, 0 | 1) && stem == year_stem,
            stem,
            branch,
            major: std::mem::take(&mut major[i]),
            minor: std::mem::take(&mut minor[i]),
            adj: std::mem::take(&mut adj[i]),
            changsheng: cs[i],
            boshi: bs[i],
            jiangqian: jiangqian[i],
            suiqian: suiqian[i],
            decadal: decadals[i],
            ages: ages[i],
        });
    }

    Chart {
        gender,
        solar,
        solar_text: format!("{}-{}-{}", solar.y, solar.m, solar.d),
        lunar,
        pillars: p,
        time_index,
        sign: xingzuo(solar),
        zodiac: zodiac_of(year_branch),
        soul_branch: sb.soul_branch,
        body_branch: fix12(sb.body + 2) as u8,
        soul_star: soul_star_of(if cfg.algorithm == Alg::Zhongzhou {
            year_branch
        } else {
            sb.soul_branch
        }),
        body_star: body_star_of(year_branch),
        five_elements: five_elements_of(sb.soul_stem, sb.soul_branch),
        palaces,
        config: cfg,
    }
}

fn zodiac_of(branch: u8) -> &'static str {
    const Z: [&str; 12] = [
        "rat", "ox", "tiger", "rabbit", "dragon", "snake", "horse", "sheep", "monkey", "rooster", "dog",
        "pig",
    ];
    Z[branch as usize]
}

fn soul_star_of(branch: u8) -> &'static str {
    const S: [&str; 12] = [
        "tanlangMaj", "jumenMaj", "lucunMin", "wenquMin", "lianzhenMaj", "wuquMaj", "pojunMaj",
        "wuquMaj", "lianzhenMaj", "wenquMin", "lucunMin", "jumenMaj",
    ];
    S[branch as usize]
}

fn body_star_of(branch: u8) -> &'static str {
    const S: [&str; 12] = [
        "huoxingMin", "tianxiangMaj", "tianliangMaj", "tiantongMaj", "wenchangMin", "tianjiMaj",
        "huoxingMin", "tianxiangMaj", "tianliangMaj", "tiantongMaj", "wenchangMin", "tianjiMaj",
    ];
    S[branch as usize]
}
