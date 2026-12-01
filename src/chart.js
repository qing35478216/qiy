/**
 * 排盘核心：把 HTTP 参数翻译成 iztro 调用，并对结果做结构化补充。
 */
import { createRequire } from 'node:module';
import { astro } from 'iztro';

// lunar-lite 与 lunar-typescript 是 CJS，ESM 里用 createRequire 引入最稳
const require = createRequire(import.meta.url);
const lunar = require('lunar-lite');
const lunarTs = require('lunar-typescript');
import { badRequest } from './errors.js';
import {
  hourToTimeIndex,
  parseDate,
  timeIndexToStartHour,
  TIME_NAMES,
  TIME_RANGES,
  toTrueSolarTime,
} from './time.js';

const GENDERS = new Set(['男', '女', 'male', 'female', 'm', 'f']);
const LANGUAGES = new Set(['zh-CN', 'zh-TW', 'en-US', 'ja-JP', 'ko-KR', 'vi-VN']);
const CONFIG_KEYS = new Set(['algorithm', 'yearDivide', 'horoscopeDivide', 'ageDivide', 'dayDivide']);
const CONFIG_ENUMS = {
  algorithm: ['default', 'zhongzhou'],
  yearDivide: ['normal', 'exact'],
  horoscopeDivide: ['normal', 'exact'],
  ageDivide: ['normal', 'birthday'],
  dayDivide: ['current', 'forward'],
};

/** 流派预设，直接可用 */
export const PRESETS = {
  /** 文墨天机 / 主流通行软件的默认口径 */
  wenmo: { algorithm: 'default', yearDivide: 'normal', horoscopeDivide: 'normal', ageDivide: 'normal', dayDivide: 'forward' },
  /** 中州派安星法 */
  zhongzhou: { algorithm: 'zhongzhou', yearDivide: 'normal', horoscopeDivide: 'normal', ageDivide: 'normal', dayDivide: 'forward' },
  /** 以立春为年分界 */
  lichun: { algorithm: 'default', yearDivide: 'exact', horoscopeDivide: 'exact', ageDivide: 'normal', dayDivide: 'forward' },
};

const EXTRA_KEYS = ['preset', 'trueSolar', 'hour', 'minute', ...CONFIG_KEYS];

function assertKnownKeys(params, allowed, where) {
  const unknown = Object.keys(params).filter((k) => !allowed.includes(k));
  if (unknown.length) {
    throw badRequest(`${where} 不支持字段：${unknown.join(', ')}`, { allowed });
  }
}

/**
 * 规范化并校验排盘输入。
 */
function normalizeInput(params) {
  if (!params || typeof params !== 'object' || Array.isArray(params)) {
    throw badRequest('请求体必须是 JSON 对象');
  }
  assertKnownKeys(
    params,
    ['type', 'date', 'lunarDate', 'timeIndex', 'gender', 'isLeapMonth', 'fixLeap', 'language', ...EXTRA_KEYS],
    '排盘参数',
  );

  const type = params.type === 'lunar' ? 'lunar' : 'solar';
  const rawDate = params.date ?? params.lunarDate;
  if (!rawDate) throw badRequest('缺少 date（出生日期，格式 YYYY-MM-DD）');
  try {
    parseDate(rawDate); // 提前校验格式与日期合法性
  } catch (err) {
    throw badRequest(err.message);
  }

  if (!params.gender) throw badRequest('缺少 gender（男 / 女）');
  if (!GENDERS.has(String(params.gender).toLowerCase()) && !GENDERS.has(String(params.gender))) {
    throw badRequest(`gender 取值不支持：${params.gender}，可用：男 / 女`);
  }

  let timeIndex = params.timeIndex;
  if (timeIndex === undefined) {
    if (params.hour === undefined) throw badRequest('缺少 timeIndex（0-12）或 hour（0-23）');
    if (!Number.isInteger(params.hour)) throw badRequest('hour 必须是整数');
    timeIndex = hourToTimeIndex(params.hour);
  }
  if (!Number.isInteger(timeIndex) || timeIndex < 0 || timeIndex > 12) {
    throw badRequest(`timeIndex 必须是 0-12 的整数，收到 ${timeIndex}`);
  }

  const language = params.language ?? 'zh-CN';
  if (!LANGUAGES.has(language)) {
    throw badRequest(`language 不支持：${language}`, { supported: [...LANGUAGES] });
  }

  return {
    type,
    dateStr: rawDate,
    timeIndex,
    gender: params.gender,
    isLeapMonth: params.isLeapMonth === true,
    fixLeap: params.fixLeap !== false,
    language,
  };
}

/**
 * 解析流派配置：preset + 单字段覆盖。
 */
function resolveConfig(params) {
  const config = {};
  if (params.preset) {
    const preset = PRESETS[params.preset];
    if (!preset) {
      throw badRequest(`未知 preset：${params.preset}`, { supported: Object.keys(PRESETS) });
    }
    Object.assign(config, preset);
  }
  for (const key of Object.keys(CONFIG_ENUMS)) {
    if (params[key] === undefined) continue;
    if (!CONFIG_ENUMS[key].includes(params[key])) {
      throw badRequest(`config.${key} 取值不支持：${params[key]}`, { supported: CONFIG_ENUMS[key] });
    }
    config[key] = params[key];
  }
  return config;
}

/**
 * 应用真太阳时校正，返回实际用于排盘的日期、时辰与校正明细。
 *
 * 传了 hour 就按精确钟点算；只传 timeIndex 时按该时辰起点估算，
 * 若估算结果跨到另一个时辰，标记 warning 由调用方提示用户补具体时间。
 */
function applyTrueSolarTime(params, base) {
  if (!params.trueSolar || params.trueSolar.enabled === false) {
    return { dateStr: base.dateStr, timeIndex: base.timeIndex, info: null };
  }
  if (typeof params.trueSolar !== 'object' || Array.isArray(params.trueSolar)) {
    throw badRequest('trueSolar 必须是对象，例如 {"longitude": 116.4}');
  }
  const { longitude, standardMeridian = 120, dstAdjust = false } = params.trueSolar;
  if (longitude === undefined) {
    throw badRequest('trueSolar.longitude 必填（出生地经度，东经为正）');
  }
  if (typeof standardMeridian !== 'number') {
    throw badRequest('trueSolar.standardMeridian 必须是数字（默认 120）');
  }

  const hasExactHour = Number.isInteger(params.hour);
  const startHour = hasExactHour
    ? params.hour
    : (base.timeIndex === 12 ? 23 : timeIndexToStartHour(base.timeIndex));
  const minute = hasExactHour && Number.isInteger(params.minute) ? params.minute : 0;

  let adjusted;
  try {
    adjusted = toTrueSolarTime({
      longitude,
      standardMeridian,
      dstAdjust,
      dateStr: base.dateStr,
      hour: startHour,
      minute,
    });
  } catch (err) {
    throw badRequest(`真太阳时校正失败：${err.message}`, { trueSolar: params.trueSolar });
  }

  const timeIndex = hourToTimeIndex(adjusted.hour);
  const crossedHour = timeIndex !== base.timeIndex;
  const estimated = !hasExactHour;

  return {
    dateStr: adjusted.dateStr,
    timeIndex,
    info: {
      applied: true,
      longitude,
      standardMeridian,
      dstAdjust,
      totalOffsetMinutes: adjusted.totalOffsetMinutes,
      breakdown: adjusted.breakdown,
      originalDate: base.dateStr,
      originalHour: `${String(startHour).padStart(2, '0')}:${String(minute).padStart(2, '0')}`,
      originalTimeIndex: base.timeIndex,
      adjustedDate: adjusted.dateStr,
      adjustedTime: `${String(adjusted.hour).padStart(2, '0')}:${String(adjusted.minute).padStart(2, '0')}`,
      adjustedTimeIndex: timeIndex,
      adjustedTimeName: TIME_NAMES[timeIndex],
      crossedDay: adjusted.crossedDay,
      crossedHour,
      estimated,
      warning: estimated && crossedHour
        ? `按${TIME_NAMES[base.timeIndex]}起点估算，校正后落到${TIME_NAMES[timeIndex]}，时辰已被改写；填上具体出生钟点才能定准`
        : null,
    },
  };
}

/** 收集本命盘的四化分布 */
function collectMutagens(palaces) {
  const result = { 禄: [], 权: [], 科: [], 忌: [] };
  for (const palace of palaces) {
    const stars = [...(palace.majorStars ?? []), ...(palace.minorStars ?? [])];
    for (const star of stars) {
      if (!star.mutagen) continue;
      const bucket = result[star.mutagen];
      if (!bucket) continue;
      bucket.push({
        star: star.name,
        palace: palace.name,
        branch: palace.earthlyBranch,
        brightness: star.brightness || null,
      });
    }
  }
  return result;
}

/** 三方四正：本宫、三合两宫、对宫 */
function trineAndOpposite(index) {
  return [index, (index + 4) % 12, (index + 8) % 12, (index + 6) % 12];
}

/**
 * 排盘主函数。
 * @param {object} params HTTP 请求参数
 */
export function buildAstrolabe(params) {
  const input = normalizeInput(params);
  const config = resolveConfig(params);
  const solar = applyTrueSolarTime(params, input);

  const option = {
    type: input.type,
    dateStr: solar.dateStr,
    timeIndex: solar.timeIndex,
    gender: input.gender,
    isLeapMonth: input.isLeapMonth,
    fixLeap: input.fixLeap,
    language: input.language,
  };
  if (Object.keys(config).length) option.config = config;

  let astrolabe;
  try {
    astrolabe = astro.withOptions(option);
  } catch (err) {
    throw badRequest(`排盘失败：${err.message}`, { input: option });
  }

  const chart = JSON.parse(JSON.stringify(astrolabe));
  const soulPalace = chart.palaces.find((p) => p.name === '命宫');
  const bodyPalace = chart.palaces.find((p) => p.isBodyPalace);

  chart.palaces = chart.palaces.map((palace) => ({
    ...palace,
    isSoulPalace: palace.index === soulPalace?.index,
    trineAndOpposite: trineAndOpposite(palace.index).map((i) => chart.palaces[i]?.earthlyBranch).filter(Boolean),
  }));

  const effectiveConfig = astro.getConfig();
  const mergedConfig = { ...effectiveConfig, ...config };

  chart.summary = {
    solarDate: chart.solarDate,
    lunarDate: chart.lunarDate,
    chineseDate: chart.chineseDate,
    zodiac: chart.zodiac,
    sign: chart.sign,
    time: chart.time,
    timeRange: chart.timeRange,
    soulPalace: soulPalace ? { name: soulPalace.name, branch: soulPalace.earthlyBranch, stem: soulPalace.heavenlyStem } : null,
    bodyPalace: bodyPalace ? { name: bodyPalace.name, branch: bodyPalace.earthlyBranch } : null,
    soulBranchOfBodyPalace: chart.earthlyBranchOfBodyPalace,
    soulBranchOfSoulPalace: chart.earthlyBranchOfSoulPalace,
    fiveElementsClass: chart.fiveElementsClass,
    soul: chart.soul,
    body: chart.body,
    gender: chart.gender,
    mutagens: collectMutagens(chart.palaces),
  };

  return {
    ok: true,
    meta: {
      engine: 'iztro@2.6.3',
      generatedAt: new Date().toISOString(),
      input: {
        ...input,
        effectiveDate: solar.dateStr,
        effectiveTimeIndex: solar.timeIndex,
        effectiveTimeName: TIME_NAMES[solar.timeIndex],
        effectiveTimeRange: TIME_RANGES[solar.timeIndex],
      },
      config: {
        algorithm: mergedConfig.algorithm,
        yearDivide: mergedConfig.yearDivide,
        horoscopeDivide: mergedConfig.horoscopeDivide,
        ageDivide: mergedConfig.ageDivide,
        dayDivide: mergedConfig.dayDivide,
      },
      trueSolar: solar.info,
    },
    chart,
  };
}

/**
 * 运限时间轴：一次取回十二大限、每个大限下的十个流年，以及指定年份的十二流月。
 * 供底部运限条点选使用。
 */
/** 键序无关的序列化，用于缓存 key（否则 {a,b} 和 {b,a} 会算两次）。 */
function stableKey(value) {
  if (value === null || typeof value !== 'object') return JSON.stringify(value);
  if (Array.isArray(value)) return `[${value.map(stableKey).join(',')}]`;
  const keys = Object.keys(value).sort();
  return `{${keys.map((k) => `${k}:${stableKey(value[k])}`).join(',')}}`;
}

// 时间轴要算 12 个大限 × 10 年 + 12 个月，单次约 6 秒。
// 缓存下沉到这一层，路由和文本接口（/api/v1/text）才能共用同一份结果。
const TIMELINE_CACHE_MAX = 40;
const timelineCache = new Map();

// 流年不需要重排盘：干支由年份定，命宫由太岁地支定，四化由年干定。
// iztro 的 yearlyList 对每一年都调一次 horoscope()（重排整盘），
// 10 年就是 10 次，12 个大限共 120 次，实测 1 秒；这里改成纯查表。
const STEMS = '甲乙丙丁戊己庚辛壬癸';
const BRANCHES = '子丑寅卯辰巳午未申酉戌亥';

/** 公元年 -> 干支（公元 4 年为甲子，故减 4 取模） */
function ganZhiOf(year) {
  return {
    stem: STEMS[(((year - 4) % 10) + 10) % 10],
    branch: BRANCHES[(((year - 4) % 12) + 12) % 12],
  };
}

/** 某个大限下的十个流年，等价于 iztro 的 yearlyList 但不算星曜 */
function yearsOfRange(ageRange, birthYear, branchToIndex) {
  const out = [];
  for (let age = ageRange[0]; age <= ageRange[1]; age += 1) {
    const year = birthYear + age - 1;
    const { stem, branch } = ganZhiOf(year);
    out.push({
      index: branchToIndex.get(branch),
      year,
      age,
      ganZhi: `${stem}${branch}`,
    });
  }
  return out;
}

const CN_BRANCHES = '子丑寅卯辰巳午未申酉戌亥';
const PALACE_ORDER = [
  '命宫', '父母', '福德', '田宅', '官禄', '仆役',
  '迁移', '疾厄', '财帛', '子女', '夫妻', '兄弟',
];
const MONTH_SIHUA = {
  甲: ['廉贞', '破军', '武曲', '太阳'],
  乙: ['天机', '天梁', '紫微', '太阴'],
  丙: ['天同', '天机', '文昌', '廉贞'],
  丁: ['太阴', '天同', '天机', '巨门'],
  戊: ['贪狼', '太阴', '右弼', '天机'],
  己: ['武曲', '贪狼', '天梁', '文曲'],
  庚: ['太阳', '武曲', '太阴', '天同'],
  辛: ['巨门', '太阳', '文曲', '文昌'],
  壬: ['天梁', '紫微', '左辅', '武曲'],
  癸: ['破军', '巨门', '太阴', '贪狼'],
};

const fixIndex = (i) => ((i % 12) + 12) % 12;

/**
 * 一年的十二（或十三）个流月。
 *
 * 等价于 iztro 的 monthlyList，但不调 horoscope()：
 * iztro 每个月都重排一次盘，14 个月就是 14 次；这里只做查表。
 * 命宫公式见 iztro 注释：「流年地支逆数到生月，再从该宫顺数到生时，为正月所在宫，
 * 之后每月一宫」；干支用 lunar-lite 按农历口径（iztro 默认 horoscopeDivide='normal'）。
 */
function monthsOfYear(chart, year, branchToIndex) {
  const birth = chart.rawDates.lunarDate;
  const hourIndex = CN_BRANCHES.indexOf(chart.rawDates.chineseDate.hourly[1]);
  const leapAdd = birth.isLeap && birth.lunarDay > 15 ? 1 : 0;

  const yearBranch = CN_BRANCHES[(((year - 4) % 12) + 12) % 12];
  const yearlyIndex = branchToIndex.get(yearBranch);
  if (yearlyIndex === undefined) return [];

  const { LunarYear } = lunarTs;
  const periods = [];
  for (const m of LunarYear.fromYear(year).getMonthsInYear()) {
    const raw = m.getMonth();
    const month = Math.abs(raw);
    const isLeap = raw < 0;
    const lastDay = m.getDayCount();
    if (isLeap) {
      periods.push({ month, isLeap, part: 'first', dayRange: [1, 15] });
      periods.push({ month, isLeap, part: 'second', dayRange: [16, lastDay] });
    } else {
      periods.push({ month, isLeap, part: 'normal', dayRange: [1, lastDay] });
    }
  }

  return periods.map((p) => {
    const targetDay = p.part === 'second' ? 16 : 1;
    const targetDate = lunar
      .lunar2solar(`${year}-${p.month}-${targetDay}`, p.isLeap)
      .toString();
    const gz = lunar.getHeavenlyStemAndEarthlyBranchBySolarDate(targetDate, hourIndex, {
      year: 'normal',
      month: 'normal',
    });
    const date = lunar.solar2lunar(targetDate);
    const dateLeapAdd = date.isLeap && date.lunarDay > 15 ? 1 : 0;
    const index = fixIndex(
      yearlyIndex - (birth.lunarMonth + leapAdd) + hourIndex + (date.lunarMonth + dateLeapAdd),
    );
    return {
      index,
      month: p.month,
      isLeapMonth: p.isLeap,
      ganZhi: `${gz.monthly[0]}${gz.monthly[1]}`,
      dayRange: p.dayRange,
      mutagen: MONTH_SIHUA[gz.monthly[0]] || [],
    };
  });
}

export function buildTimeline(params) {
  if (!params || typeof params !== 'object') throw badRequest('请求体必须是 JSON 对象');
  assertKnownKeys(params, ['birth', 'year'], '时间轴参数');
  const birth = params.birth ?? params;

  const cacheKey = `tl:${stableKey({ birth, year: params.year ?? null })}`;
  const cached = timelineCache.get(cacheKey);
  if (cached) return cached;

  const payload = buildAstrolabe(birth);
  const m = payload.meta.input;

  const chart = astro.withOptions({
    type: m.type,
    dateStr: m.effectiveDate,
    timeIndex: m.effectiveTimeIndex,
    gender: m.gender,
    isLeapMonth: m.isLeapMonth,
    fixLeap: m.fixLeap,
    language: m.language,
    config: payload.meta.config,
  });

  const birthYear = chart.rawDates?.lunarDate?.lunarYear;
  if (!birthYear) throw badRequest('无法确定农历出生年，排不出流年');
  const branchToIndex = new Map(chart.palaces.map((p) => [p.earthlyBranch, p.index]));

  const decadals = chart.decadalList().map((d) => ({
    index: d.index,
    palaceName: d.palaceName,
    ageRange: d.ageRange,
    yearRange: d.yearRange,
    ganZhi: `${d.heavenlyStem}${d.earthlyBranch}`,
    years: yearsOfRange(d.ageRange, birthYear, branchToIndex),
  }));

  const year = Number.isInteger(params.year) ? params.year : new Date().getFullYear();
  let months = [];
  try {
    // iztro 在闰月年份会重复返回同一个闰月，这里按「月份 + 是否闰月」去重
    const seen = new Set();
    months = monthsOfYear(chart, year, branchToIndex).filter((mo) => {
      const key = `${mo.month}-${mo.isLeapMonth}`;
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
  } catch {
    months = [];
  }

  const result = {
    ok: true,
    meta: {
      engine: 'iztro@2.6.3',
      generatedAt: new Date().toISOString(),
      birth: m,
      year,
    },
    timeline: { decadals, months },
  };

  if (timelineCache.size >= TIMELINE_CACHE_MAX) {
    timelineCache.delete(timelineCache.keys().next().value);
  }
  timelineCache.set(cacheKey, result);
  return result;
}

/**
 * 运限查询：大限、小限、流年、流月、流日、流时。
 */
export function buildHoroscope(params) {
  if (!params || typeof params !== 'object') throw badRequest('请求体必须是 JSON 对象');
  assertKnownKeys(params, ['birth', 'targetDate', 'targetTimeIndex', 'targetHour', 'scopes'], '运限参数');
  if (!params.birth) throw badRequest('缺少 birth（出生信息，结构同排盘接口）');
  assertKnownKeys(params.birth, ['type', 'date', 'lunarDate', 'timeIndex', 'gender', 'isLeapMonth', 'fixLeap', 'language', ...EXTRA_KEYS], 'birth');

  const targetDate = params.targetDate ?? new Date().toISOString().slice(0, 10);
  try {
    parseDate(targetDate);
  } catch (err) {
    throw badRequest(err.message);
  }

  let targetTimeIndex = params.targetTimeIndex;
  if (targetTimeIndex === undefined && params.targetHour !== undefined) {
    targetTimeIndex = hourToTimeIndex(params.targetHour);
  }
  if (targetTimeIndex === undefined) targetTimeIndex = 0;
  if (!Number.isInteger(targetTimeIndex) || targetTimeIndex < 0 || targetTimeIndex > 12) {
    throw badRequest('targetTimeIndex 必须是 0-12 的整数');
  }

  const astrolabe = buildAstrolabe(params.birth);
  const chart = astro.withOptions({
    type: astrolabe.meta.input.type,
    dateStr: astrolabe.meta.input.effectiveDate,
    timeIndex: astrolabe.meta.input.effectiveTimeIndex,
    gender: astrolabe.meta.input.gender,
    isLeapMonth: astrolabe.meta.input.isLeapMonth,
    fixLeap: astrolabe.meta.input.fixLeap,
    language: astrolabe.meta.input.language,
    config: astrolabe.meta.config,
  });

  let horoscope;
  try {
    horoscope = chart.horoscope(targetDate, targetTimeIndex);
  } catch (err) {
    throw badRequest(`运限计算失败：${err.message}`, { targetDate, targetTimeIndex });
  }

  const data = JSON.parse(JSON.stringify(horoscope));
  const scopes = Array.isArray(params.scopes) && params.scopes.length
    ? params.scopes.filter((s) => ['decadal', 'age', 'yearly', 'monthly', 'daily', 'hourly'].includes(s))
    : ['decadal', 'age', 'yearly', 'monthly', 'daily', 'hourly'];

  return {
    ok: true,
    meta: {
      engine: 'iztro@2.6.3',
      generatedAt: new Date().toISOString(),
      birth: astrolabe.meta.input,
      targetDate,
      targetTimeIndex,
      scopes,
    },
    horoscope: data,
  };
}
