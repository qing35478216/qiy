/**
 * 完整盘面文本：对齐文墨天机的导出层级，给 AI 读、也给人复制。
 *
 * 与 compact.js 的区别：compact 是压成 JSON 省 token，这里是**保留层级与全部字段**的文本，
 * 包括当前时间锚点、三组神煞、限流叠宫、大限一览、十年流年、十二流月。
 * 缺了「当前时间」和「流月」，模型就没法回答「这个月我在做什么」。
 */

import { buildAstrolabe, buildHoroscope, buildTimeline } from './chart.js';

const SIHUA = {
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

const KINDS = ['禄', '权', '科', '忌'];
const WEEKDAYS = ['周一', '周二', '周三', '周四', '周五', '周六', '周日'];
const CN_MONTHS = [
  '正月', '二月', '三月', '四月', '五月', '六月',
  '七月', '八月', '九月', '十月', '冬月', '腊月',
];

/** 星曜 -> 武曲[旺][生年权][↓禄] */
function starText(star, palace, opposite) {
  const parts = [star.name || ''];
  if (star.brightness) parts.push(`[${star.brightness}]`);
  if (star.mutagen) parts.push(`[生年${star.mutagen}]`);

  const own = SIHUA[palace.heavenlyStem] || [];
  if (own.includes(star.name)) parts.push(`[↓${KINDS[own.indexOf(star.name)]}]`);

  const other = SIHUA[opposite?.heavenlyStem] || [];
  if (other.includes(star.name)) parts.push(`[↑${KINDS[other.indexOf(star.name)]}]`);

  return parts.join('');
}

function palaceOf(chart, index) {
  return (chart.palaces || []).find((p) => p.index === index) || {};
}

function mutagenText(names) {
  return (names || []).map((name, i) => (name ? `${name}${KINDS[i]}` : '')).filter(Boolean).join(' ');
}

function cnMonth(lunarText) {
  const match = /年([闰正二三四五六七八九十冬腊]+月)/.exec(lunarText || '');
  return match ? match[1] : '';
}

function pad2(n) {
  return String(n).padStart(2, '0');
}

function hourToTimeIndex(hour) {
  return hour === 23 ? 12 : Math.floor((hour + 1) / 2);
}

function render(chart, today, horoscope, timeline) {
  const palaces = chart.palaces || [];
  const lunarText = horoscope?.lunarDate || chart.lunarDate || '';
  const nominalAge = horoscope?.age?.nominalAge;
  const lines = ['├符号定义│ ├(↓:离心自化)│ ├(↑:向心自化，从对宫化入)'];

  // ---- 当前时间 ----
  lines.push('├当前时间（问「现在/今年/这个月」必须以本段为准，不要自己推算）');
  lines.push(`│ ├今天 : ${today.text} ${today.weekday} · 农历${lunarText || '未知'}`);
  if (nominalAge !== undefined) lines.push(`│ ├虚岁 : ${nominalAge}`);
  if (horoscope) {
    for (const [key, label] of [
      ['decadal', '大限'],
      ['yearly', '流年'],
      ['monthly', '流月'],
      ['daily', '流日'],
      ['hourly', '流时'],
    ]) {
      const item = horoscope[key] || {};
      const host = palaceOf(chart, item.index);
      const extra = key === 'monthly' && cnMonth(lunarText) ? `（${cnMonth(lunarText)}）` : '';
      lines.push(
        `│ ├${label} : ${item.heavenlyStem || ''}${item.earthlyBranch || ''}${extra} · `
        + `落本命${host.name || ''}宫 · 四化 ${mutagenText(item.mutagen) || '无'}`,
      );
    }
    const small = horoscope.age || {};
    const smallHost = palaceOf(chart, small.index);
    lines.push(
      `│ └小限 : ${small.heavenlyStem || ''}${small.earthlyBranch || ''} · 落本命${smallHost.name || ''}宫`,
    );
  }

  // ---- 基本信息 ----
  lines.push('├基本信息');
  lines.push(`│ ├性别 : ${chart.gender || ''}`);
  lines.push(`│ ├阳历 : ${chart.solarDate || ''} ${chart.time || ''} ${chart.timeRange || ''}`);
  lines.push(`│ ├农历时间 : ${chart.lunarDate || ''} ${chart.time || ''}`);
  lines.push(`│ ├四柱 : ${chart.chineseDate || ''}`);
  lines.push(`│ ├五行局数 : ${chart.fiveElementsClass || ''}`);
  const bodyPalace = palaces.find((p) => p.isBodyPalace) || {};
  const soulPalace = palaces.find((p) => p.isSoulPalace) || {};
  lines.push(
    `│ ├命主 : ${chart.soul || ''} · 身主 : ${chart.body || ''} · 身宫 : ${bodyPalace.name || ''}`,
  );
  const samePalace = bodyPalace.name && bodyPalace.name === soulPalace.name ? '（身宫同宫）' : '';
  lines.push(
    `│ └命宫 : ${soulPalace.heavenlyStem || ''}${soulPalace.earthlyBranch || ''}${samePalace}`,
  );

  // ---- 十二宫 ----
  lines.push('├命盘十二宫');
  const decNames = horoscope?.decadal?.palaceNames || [];
  const yearNames = horoscope?.yearly?.palaceNames || [];
  const monthNames = horoscope?.monthly?.palaceNames || [];

  palaces.forEach((palace, i) => {
    const last = i === palaces.length - 1;
    const index = palace.index ?? i;
    const opposite = palaceOf(chart, (index + 6) % 12);
    const tag = palace.isBodyPalace ? '[身宫]' : '';
    lines.push(`│ ${last ? '└' : '├'}${palace.name || ''}[${palace.heavenlyStem || ''}${palace.earthlyBranch || ''}]${tag}`);

    const majors = (palace.majorStars || []).map((s) => starText(s, palace, opposite));
    const minors = (palace.minorStars || []).map((s) => starText(s, palace, opposite));
    const adjs = (palace.adjectiveStars || []).map(
      (s) => `${s.name || ''}${s.brightness ? `[${s.brightness}]` : ''}`,
    );
    const span = palace.decadal?.range || [];
    const ages = palace.ages || [];

    lines.push(`│ │ ├主星 : ${majors.join(',') || '无'}`);
    lines.push(`│ │ ├辅星 : ${minors.join(',') || '无'}`);
    lines.push(`│ │ ├小星 : ${adjs.join(',') || '无'}`);
    lines.push(
      `│ │ ├神煞 : 岁前星=${palace.suiqian12 || '无'} · 将前星=${palace.jiangqian12 || '无'} · `
      + `十二长生=${palace.changsheng12 || '无'} · 博士=${palace.boshi12 || '无'}`,
    );
    lines.push(`│ │ ├大限 : ${span[0] ?? ''}-${span[1] ?? ''}虚岁`);
    lines.push(`│ │ ├流年 : ${ages.slice(0, 6).map((a) => `${a}岁`).join(',') || '无'}`);
    lines.push(
      `│ │ └限流 : 限·${decNames[index] || '—'} / 年·${yearNames[index] || '—'} / 月·${monthNames[index] || '—'}`,
    );
  });

  // ---- 大限一览 ----
  const decadals = timeline?.decadals || [];
  if (decadals.length) {
    lines.push('├大限一览');
    for (const item of decadals) {
      const ageRange = item.ageRange || [0, 0];
      const yearRange = item.yearRange || [0, 0];
      const ganZhi = item.ganZhi || '';
      lines.push(
        `│ ├${ganZhi} · 本命${item.palaceName || ''}宫 · ${yearRange[0]}-${yearRange[1]}年`
        + `（${ageRange[0]}-${ageRange[1]}虚岁）· 大限四化 ${mutagenText(SIHUA[ganZhi[0]]) || '无'}`,
      );
    }
  }

  // ---- 当前大限的十年流年 ----
  if (horoscope) {
    const dec = horoscope.decadal || {};
    const current = decadals.find((d) => d.index === dec.index);
    if (current) {
      const ageRange = current.ageRange || [0, 0];
      lines.push(`├当前大限 ${current.ganZhi || ''}（${ageRange[0]}-${ageRange[1]}虚岁）的流年`);
      for (const year of current.years || []) {
        const host = palaceOf(chart, year.index);
        lines.push(
          `│ ├${year.year}年 ${year.ganZhi || ''} · ${year.age}虚岁 · `
          + `流年命宫${host.heavenlyStem || ''}${host.earthlyBranch || ''}（本命${host.name || ''}宫）`,
        );
      }
    }
  }

  // ---- 当前流年的十二流月 ----
  const months = timeline?.months || [];
  if (months.length && horoscope) {
    const y = horoscope.yearly || {};
    lines.push(`├当前流年 ${y.heavenlyStem || ''}${y.earthlyBranch || ''} 的流月（按农历）`);
    const currentMonth = cnMonth(lunarText);
    for (const month of months) {
      const host = palaceOf(chart, month.index);
      const number = month.month || 1;
      const base = number >= 1 && number <= 12 ? CN_MONTHS[number - 1] : `${number}月`;
      const name = `${month.isLeapMonth ? '闰' : ''}${base}`;
      const mark = currentMonth && name === currentMonth ? ' ←当前' : '';
      lines.push(
        `│ ├${name} · ${month.ganZhi || ''} · 流月命宫${host.heavenlyStem || ''}${host.earthlyBranch || ''}`
        + `（本命${host.name || ''}宫） · 四化 ${mutagenText(month.mutagen) || '无'}${mark}`,
      );
    }
  }

  lines.push('├提示 : 运限须结合本命盘看；问「这个月」用流月段，问「今年」用流年段');
  return lines.join('\n');
}

/**
 * 生成完整盘面文本。
 *
 * @param {object} params { birth, today?, hour? }
 *   today 用于测试固定日期（YYYY-MM-DD），默认取本机今天。
 */
export function buildChartText(params) {
  const body = params ?? {};
  const birth = body.birth ?? body;

  const now = new Date();
  let todayStr = body.today;
  if (todayStr) {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(todayStr)) {
      const err = new Error('today 必须是 YYYY-MM-DD');
      err.status = 400;
      throw err;
    }
  } else {
    todayStr = `${now.getFullYear()}-${pad2(now.getMonth() + 1)}-${pad2(now.getDate())}`;
  }
  const [yy, mm, dd] = todayStr.split('-').map(Number);
  const todayDate = new Date(yy, mm - 1, dd);
  const today = {
    text: todayStr,
    weekday: WEEKDAYS[(todayDate.getDay() + 6) % 7],
  };

  const payload = buildAstrolabe(birth);

  let horoscope = null;
  try {
    const result = buildHoroscope({
      birth,
      targetDate: todayStr,
      targetTimeIndex: hourToTimeIndex(typeof body.hour === 'number' ? body.hour : now.getHours()),
    });
    if (result?.ok) horoscope = result.horoscope;
  } catch {
    horoscope = null;
  }

  let timeline = null;
  try {
    const result = buildTimeline({ birth, year: yy });
    if (result?.ok) timeline = result.timeline;
  } catch {
    timeline = null;
  }

  const text = render(payload.chart, today, horoscope, timeline);
  return { ok: true, chars: text.length, text };
}
