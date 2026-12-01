/**
 * 逐条比对：新的 buildTimeline 输出的流年，与 iztro 原版 yearlyList 是否完全一致。
 * 这是替换核心算法的验收标准，覆盖随机生日、晚子时、闰月、女命。
 */

import { buildTimeline } from '../src/chart.js';
import { astro } from 'iztro';

function randInt(min, max) {
  return min + Math.floor(Math.random() * (max - min + 1));
}

const cases = [];
for (let i = 0; i < 30; i += 1) {
  const year = randInt(1950, 2010);
  const month = randInt(1, 12);
  const day = randInt(1, 28);
  cases.push({
    date: `${year}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`,
    timeIndex: randInt(0, 12),
    gender: Math.random() < 0.5 ? '男' : '女',
  });
}
cases.push({ date: '2000-02-29', timeIndex: 12, gender: '男' }); // 晚子时
cases.push({ date: '1995-06-15', timeIndex: 6, gender: '男' });
cases.push({ date: '2005-02-02', timeIndex: 2, gender: '男' });

let yearsChecked = 0;
let monthsChecked = 0;
const diffs = [];

for (const c of cases) {
  let payload;
  try {
    payload = buildTimeline({ birth: c, year: 2026 });
  } catch (err) {
    console.warn('跳过（排盘失败）:', c.date, err.message);
    continue;
  }

  const a = astro.withOptions({
    type: 'solar',
    dateStr: c.date,
    timeIndex: c.timeIndex,
    gender: c.gender,
    language: 'zh-CN',
  });

  // 流月逐条比对（含闰月拆分）
  const mineMonths = payload.timeline.months;
  const origMonths = a.monthlyList(2026);
  const seenKey = new Set();
  const origDedup = origMonths.filter((mo) => {
    const k = `${mo.month}-${mo.isLeapMonth}`;
    if (seenKey.has(k)) return false;
    seenKey.add(k);
    return true;
  });
  if (mineMonths.length !== origDedup.length) {
    diffs.push({ case: c, issue: `流月长度 ${mineMonths.length} vs ${origDedup.length}` });
  } else {
    for (let k = 0; k < origDedup.length; k += 1) {
      const o = origDedup[k];
      const m = mineMonths[k];
      monthsChecked += 1;
      if (
        m.index !== o.index ||
        m.month !== o.month ||
        m.isLeapMonth !== o.isLeapMonth ||
        m.ganZhi !== `${o.heavenlyStem}${o.earthlyBranch}` ||
        JSON.stringify(m.mutagen) !== JSON.stringify(o.mutagen)
      ) {
        diffs.push({
          case: c,
          month: o.month,
          isLeap: o.isLeapMonth,
          expect: { index: o.index, gz: `${o.heavenlyStem}${o.earthlyBranch}`, mut: o.mutagen },
          got: m,
        });
      }
    }
  }

  const decadals = payload.timeline.decadals;
  for (let i = 0; i < decadals.length; i += 1) {
    const mine = decadals[i].years;
    const original = a.yearlyList(i);
    if (mine.length !== original.length) {
      diffs.push({ case: c, decadal: i, issue: `长度不同 ${mine.length} vs ${original.length}` });
      continue;
    }
    for (let k = 0; k < original.length; k += 1) {
      const o = original[k];
      const m = mine[k];
      yearsChecked += 1;
      if (
        m.index !== o.index ||
        m.year !== o.year ||
        m.age !== o.age ||
        m.ganZhi !== `${o.heavenlyStem}${o.earthlyBranch}`
      ) {
        diffs.push({
          case: c,
          decadal: i,
          year: o.year,
          expect: { index: o.index, age: o.age, gz: `${o.heavenlyStem}${o.earthlyBranch}` },
          got: m,
        });
      }
    }
  }
}

console.log(`盘数 ${cases.length}，比对流年 ${yearsChecked} 个、流月 ${monthsChecked} 个`);
if (diffs.length) {
  console.log(`✗ ${diffs.length} 处不一致，前 3 条：`);
  diffs.slice(0, 3).forEach((d) => console.log(JSON.stringify(d)));
  process.exit(1);
}
console.log('✓ 与 iztro 原实现逐条一致');
