/**
 * 验证「流月不重排盘也能算」：用 index 公式 + lunar-lite 月柱，与 iztro 的 monthlyList 对比。
 */

const { astro } = require('iztro');
const lunar = require('lunar-lite');
const { LunarYear } = require('lunar-typescript');

const BRANCHES_CN = '子丑寅卯辰巳午未申酉戌亥';
const PALACES = ['命宫', '父母', '福德', '田宅', '官禄', '仆役', '迁移', '疾厄', '财帛', '子女', '夫妻', '兄弟'];
const SIHUA = {
  甲: ['廉贞', '破军', '武曲', '太阳'], 乙: ['天机', '天梁', '紫微', '太阴'],
  丙: ['天同', '天机', '文昌', '廉贞'], 丁: ['太阴', '天同', '天机', '巨门'],
  戊: ['贪狼', '太阴', '右弼', '天机'], 己: ['武曲', '贪狼', '天梁', '文曲'],
  庚: ['太阳', '武曲', '太阴', '天同'], 辛: ['巨门', '太阳', '文曲', '文昌'],
  壬: ['天梁', '紫微', '左辅', '武曲'], 癸: ['破军', '巨门', '太阴', '贪狼'],
};

const fix = (i) => ((i % 12) + 12) % 12;

function directMonthly(chart, year) {
  const birth = chart.rawDates.lunarDate;
  const birthHourBranch = chart.rawDates.chineseDate.hourly[1];
  const hourIndex = BRANCHES_CN.indexOf(birthHourBranch);
  const leapAdd = birth.isLeap && birth.lunarDay > 15 ? 1 : 0;

  // 流年地支 -> 流年命宫 index
  const yearStem = '甲乙丙丁戊己庚辛壬癸'[(((year - 4) % 10) + 10) % 10];
  const yearBranch = BRANCHES_CN[(((year - 4) % 12) + 12) % 12];
  const yearlyIndex = chart.palaces.find((p) => p.earthlyBranch === yearBranch).index;

  const months = LunarYear.fromYear(year).getMonthsInYear();
  const periods = [];
  for (const m of months) {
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
    const targetDate = lunar.lunar2solar(`${year}-${p.month}-${targetDay}`, p.isLeap).toString();
    // iztro 默认 horoscopeDivide='normal'：年/月都按农历，不按节气
    const gz = lunar.getHeavenlyStemAndEarthlyBranchBySolarDate(targetDate, hourIndex, {
      year: 'normal',
      month: 'normal',
    });
    const date = lunar.solar2lunar(targetDate);
    const dateLeapAdd = date.isLeap && date.lunarDay > 15 ? 1 : 0;
    const index = fix(
      yearlyIndex - (birth.lunarMonth + leapAdd) + hourIndex + (date.lunarMonth + dateLeapAdd),
    );
    return {
      index,
      month: p.month,
      isLeapMonth: p.isLeap,
      part: p.part,
      dayRange: p.dayRange,
      ganZhi: gz.monthly[0] + gz.monthly[1],
      palaceNames: Array.from({ length: 12 }, (_, i) => PALACES[fix(i - index)]),
      mutagen: SIHUA[gz.monthly[0]],
    };
  });
}

const CASES = [
  { date: '1995-06-15', timeIndex: 6, gender: '男' },
  { date: '2005-02-02', timeIndex: 2, gender: '男' },
  { date: '1990-06-15', timeIndex: 6, gender: '男' },
  { date: '1988-11-03', timeIndex: 4, gender: '女' },
  { date: '2000-01-01', timeIndex: 0, gender: '女' },
  { date: '1976-08-20', timeIndex: 9, gender: '男' },
  { date: '2010-05-05', timeIndex: 5, gender: '女' },
];

const YEARS = [2020, 2023, 2025, 2026, 2028]; // 2023 闰二月、2025 闰六月

let checked = 0;
const diffs = [];

for (const c of CASES) {
  const a = astro.withOptions({ type: 'solar', dateStr: c.date, timeIndex: c.timeIndex, gender: c.gender, language: 'zh-CN' });
  for (const year of YEARS) {
    const mine = directMonthly(a, year);
    const original = a.monthlyList(year);
    if (mine.length !== original.length) {
      diffs.push({ case: c.date, year, issue: `长度 ${mine.length} vs ${original.length}` });
      continue;
    }
    for (let k = 0; k < original.length; k += 1) {
      const o = original[k];
      const m = mine[k];
      checked += 1;
      const bad = [];
      if (m.index !== o.index) bad.push(`index ${m.index} vs ${o.index}`);
      if (m.ganZhi !== `${o.heavenlyStem}${o.earthlyBranch}`) bad.push(`gz ${m.ganZhi} vs ${o.heavenlyStem}${o.earthlyBranch}`);
      if (JSON.stringify(m.mutagen) !== JSON.stringify(o.mutagen)) bad.push(`mut ${m.mutagen} vs ${o.mutagen}`);
      if (JSON.stringify(m.palaceNames) !== JSON.stringify(o.palaceNames)) bad.push('palaceNames');
      if (bad.length) diffs.push({ case: c.date, year, month: o.month, isLeap: o.isLeapMonth, bad });
    }
  }
}

console.log(`比对 ${CASES.length} 盘 × ${YEARS.length} 年，共 ${checked} 个流月`);
if (diffs.length) {
  console.log(`✗ ${diffs.length} 处不一致，前 5 条：`);
  diffs.slice(0, 5).forEach((d) => console.log(JSON.stringify(d)));
  process.exit(1);
}
console.log('✓ 与 iztro 原实现逐条一致');

const a = astro.withOptions({ type: 'solar', dateStr: '1995-6-15', timeIndex: 6, gender: '男', language: 'zh-CN' });
const t0 = Date.now();
for (const y of YEARS) a.monthlyList(y);
console.log(`iztro monthlyList 5 年: ${Date.now() - t0}ms`);
const t1 = Date.now();
for (let r = 0; r < 20; r += 1) for (const y of YEARS) directMonthly(a, y);
console.log(`直接算 100 年: ${Date.now() - t1}ms`);
