//! 运限：大限 / 小限 / 流年 / 流月 / 流日 / 流时。

use crate::calendar::{pillars, solar_to_lunar, GanZhi, Solar, BRANCHES, STEMS};
use crate::chart::{
    fix12, mutagens_of, palace_names, pe, t, yearly12, AgeDivide, Chart, Config, Star, PALACES,
};

#[derive(Clone, Debug)]
pub struct ScopeInfo {
    pub index: i32,
    pub name: &'static str,
    /// 未起运 / 算不出时原库保留未翻译的 'jia' / 'zi'，这里原样透出
    pub stem_raw: Option<&'static str>,
    pub branch_raw: Option<&'static str>,
    pub heavenly_stem: u8,
    pub earthly_branch: u8,
    pub palace_names: [&'static str; 12],
    pub mutagen: [&'static str; 4],
    pub stars: Vec<Vec<Star>>,
}

#[derive(Clone, Debug)]
pub struct Horoscope {
    pub lunar_date: String,
    pub solar_date: String,
    pub nominal_age: i32,
    pub decadal: ScopeInfo,
    pub age: ScopeInfo,
    pub yearly: ScopeInfo,
    pub monthly: ScopeInfo,
    pub daily: ScopeInfo,
    pub hourly: ScopeInfo,
    /// 流年岁前 / 将前十二神
    pub yearly_dec: ([&'static str; 12], [&'static str; 12]),
}

/// 流耀：按 scope 取不同前缀的星名
fn horoscope_stars(stem: u8, branch: u8, scope: &'static str, _alg: crate::chart::Alg) -> Vec<Vec<Star>> {
    let mut out: Vec<Vec<Star>> = vec![Vec::new(); 12];
    let (kui, yue) = crate::chart::kui_yue(stem);
    let (chang, qu) = crate::chart::chang_qu_by_stem(stem);
    let lm = crate::chart::lu_yang_tuo_ma(stem, branch);
    let (hl, tx) = crate::chart::luan_xi(branch);

    let prefix = match scope {
        "decadal" => "yun",
        "yearly" => "liu",
        "monthly" => "yue",
        "daily" => "ri",
        _ => "shi",
    };
    let key = |suffix: &str| -> &'static str {
        // 前缀 + 后缀拼出来的 key 都是词表里存在的固定串，这里手工展开以保持 'static
        match (prefix, suffix) {
            ("yun", "kui") => "yunkui",
            ("yun", "yue") => "yunyue",
            ("yun", "chang") => "yunchang",
            ("yun", "qu") => "yunqu",
            ("yun", "lu") => "yunlu",
            ("yun", "yang") => "yunyang",
            ("yun", "tuo") => "yuntuo",
            ("yun", "ma") => "yunma",
            ("yun", "luan") => "yunluan",
            ("yun", "xi") => "yunxi",
            ("liu", "kui") => "liukui",
            ("liu", "yue") => "liuyue",
            ("liu", "chang") => "liuchang",
            ("liu", "qu") => "liuqu",
            ("liu", "lu") => "liulu",
            ("liu", "yang") => "liuyang",
            ("liu", "tuo") => "liutuo",
            ("liu", "ma") => "liuma",
            ("liu", "luan") => "liuluan",
            ("liu", "xi") => "liuxi",
            ("yue", "kui") => "yuekui",
            ("yue", "yue") => "yueyue",
            ("yue", "chang") => "yuechang",
            ("yue", "qu") => "yuequ",
            ("yue", "lu") => "yuelu",
            ("yue", "yang") => "yueyang",
            ("yue", "tuo") => "yuetuo",
            ("yue", "ma") => "yuema",
            ("yue", "luan") => "yueluan",
            ("yue", "xi") => "yuexi",
            ("ri", "kui") => "rikui",
            ("ri", "yue") => "riyue",
            ("ri", "chang") => "richang",
            ("ri", "qu") => "riqu",
            ("ri", "lu") => "rilu",
            ("ri", "yang") => "riyang",
            ("ri", "tuo") => "rituo",
            ("ri", "ma") => "rima",
            ("ri", "luan") => "riluan",
            ("ri", "xi") => "rixi",
            ("shi", "kui") => "shikui",
            ("shi", "yue") => "shiyue",
            ("shi", "chang") => "shichang",
            ("shi", "qu") => "shiqu",
            ("shi", "lu") => "shilu",
            ("shi", "yang") => "shiyang",
            ("shi", "tuo") => "shituo",
            ("shi", "ma") => "shima",
            ("shi", "luan") => "shiluan",
            _ => "shixi",
        }
    };

    if scope == "yearly" {
        out[fix12(crate::chart::nianjie(branch))].push(Star {
            key: "nianjie",
            kind: "helper",
            scope: "yearly",
            brightness: None,
            mutagen: None,
        });
    }
    let mut put = |idx: i32, suffix: &str, kind: &'static str| {
        out[fix12(idx)].push(Star {
            key: key(suffix),
            kind,
            scope,
            brightness: None,
            mutagen: None,
        });
    };
    put(kui, "kui", "soft");
    put(yue, "yue", "soft");
    put(chang, "chang", "soft");
    put(qu, "qu", "soft");
    put(lm.lu, "lu", "lucun");
    put(lm.yang, "yang", "tough");
    put(lm.tuo, "tuo", "tough");
    put(lm.ma, "ma", "tianma");
    put(hl, "luan", "flower");
    put(tx, "xi", "flower");
    out
}

fn scope_of(index: i32, name: &'static str, stem: u8, branch: u8, stars: Vec<Vec<Star>>) -> ScopeInfo {
    ScopeInfo {
        index,
        stem_raw: None,
        branch_raw: None,
        name,
        heavenly_stem: stem,
        earthly_branch: branch,
        palace_names: palace_names(index as i32),
        mutagen: mutagens_of(stem),
        stars,
    }
}

pub fn build(chart: &Chart, target: Solar, target_time_index: u8) -> Horoscope {
    let cfg: Config = chart.config;
    let birthday = chart.lunar;
    let date = solar_to_lunar(target).expect("target out of range");
    let mut ti = target_time_index;
    if cfg.day_divide == crate::chart::DayDivide::Current && ti >= 12 {
        ti = 0;
    }
    let p = pillars(target, ti, cfg.horoscope_divide, cfg.horoscope_divide);

    let mut nominal_age = date.year - birthday.year;
    if cfg.age_divide == AgeDivide::Birthday {
        if date.month > birthday.month
            || (date.month == birthday.month && date.day > birthday.day)
        {
            nominal_age += 1;
        }
    } else {
        nominal_age += 1;
    }

    // 大限
    let mut decadal_index: i32 = -1;
    for p2 in &chart.palaces {
        if nominal_age >= p2.decadal.start as i32 && nominal_age <= p2.decadal.end as i32 {
            decadal_index = p2.index as i32;
            break;
        }
    }
    let (mut dec_stem, mut dec_branch, mut is_childhood) = (0u8, 0u8, false);
    let mut stem_raw: Option<&'static str> = Some("jia");
    let dec_idx = if decadal_index >= 0 {
        let p2 = &chart.palaces[decadal_index as usize];
        dec_stem = p2.decadal.stem;
        dec_branch = p2.decadal.branch;
        stem_raw = None;
        decadal_index
    } else {
        // 还没起运：一命二财三疾厄 四岁夫妻五福德 六岁事业为童限
        const CHILD: [&str; 6] = [
            "soulPalace",
            "wealthPalace",
            "healthPalace",
            "spousePalace",
            "spiritPalace",
            "careerPalace",
        ];
        let name = if (1..=6).contains(&nominal_age) {
            Some(CHILD[(nominal_age - 1) as usize])
        } else {
            None
        };
        match name.and_then(|n| chart.palace_by_name(n)) {
            Some(tp) => {
                is_childhood = true;
                dec_stem = tp.stem;
                dec_branch = tp.branch;
                stem_raw = None;
                tp.index as i32
            }
            None => -1,
        }
    };

    // 小限
    let mut age_index: i32 = -1;
    let (mut age_stem, mut age_branch) = (0u8, 0u8);
    for p2 in &chart.palaces {
        if nominal_age >= 0 && p2.ages.contains(&(nominal_age as u16)) {
            age_index = p2.index as i32;
            age_stem = p2.stem;
            age_branch = p2.branch;
            break;
        }
    }

    // 流月
    let leap_add = if birthday.leap && birthday.day > 15 { 1 } else { 0 };
    let date_leap_add = if date.leap && date.day > 15 { 1 } else { 0 };
    let hour_branch = chart.pillars.hourly.branch as i32;
    // fixEarthlyBranchIndex：地支序号减寅，得到宫位序号
    let yearly_index = fix12(p.yearly.branch as i32 - 2) as i32;
    let monthly_index = fix12(
        yearly_index - (birthday.month as i32 + leap_add) + hour_branch
            + (date.month as i32 + date_leap_add),
    ) as i32;
    let daily_index = fix12(monthly_index + date.day as i32 - 1) as i32;
    let hourly_index = fix12(daily_index + p.hourly.branch as i32) as i32;

    let mut decadal = scope_of(
        dec_idx,
        if is_childhood { "childhood" } else { "decadal" },
        dec_stem,
        dec_branch,
        horoscope_stars(dec_stem, dec_branch, "decadal", cfg.algorithm),
    );
    decadal.stem_raw = stem_raw;
    let mut age = scope_of(age_index, "turn", age_stem, age_branch, vec![Vec::new(); 12]);
    if age_index < 0 {
        age.stem_raw = Some("jia");
        age.branch_raw = Some("zi");
    }
    let yearly = scope_of(
        yearly_index,
        "yearly",
        p.yearly.stem,
        p.yearly.branch,
        horoscope_stars(p.yearly.stem, p.yearly.branch, "yearly", cfg.algorithm),
    );
    let monthly = scope_of(
        monthly_index,
        "monthly",
        p.monthly.stem,
        p.monthly.branch,
        horoscope_stars(p.monthly.stem, p.monthly.branch, "monthly", cfg.algorithm),
    );
    let daily = scope_of(
        daily_index,
        "daily",
        p.daily.stem,
        p.daily.branch,
        horoscope_stars(p.daily.stem, p.daily.branch, "daily", cfg.algorithm),
    );
    let hourly = scope_of(
        hourly_index,
        "hourly",
        p.hourly.stem,
        p.hourly.branch,
        horoscope_stars(p.hourly.stem, p.hourly.branch, "hourly", cfg.algorithm),
    );

    Horoscope {
        lunar_date: date.text(),
        solar_date: format!("{}-{}-{}", target.y, target.m, target.d),
        nominal_age,
        decadal,
        age,
        yearly,
        monthly,
        daily,
        hourly,
        yearly_dec: yearly12(p.yearly.branch, cfg.algorithm),
    }
}

// 供 JSON / 文本模块复用的中文名
pub fn scope_names(s: &ScopeInfo) -> Vec<&'static str> {
    s.palace_names.iter().map(|k| t(k)).collect()
}

pub fn gz_of(s: &ScopeInfo) -> String {
    format!("{}{}", STEMS[s.heavenly_stem as usize], BRANCHES[s.earthly_branch as usize])
}

pub fn gz_ganzhi(g: GanZhi) -> String {
    g.text()
}

/// 未使用但保留：宫名列表长度校验
pub fn _sanity() {
    let _ = PALACES.len();
    let _ = pe("yin");
}

impl ScopeInfo {
    pub fn palace_name_at(&self, idx: usize) -> &'static str {
        self.palace_names[idx % 12]
    }
}
