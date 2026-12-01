/**
 * 验证「不重排盘也能算出流年」这个规格是否成立。
 * 如果与 iztro 的 yearlyList 完全一致，就把这套规则交给 Rust 实现。
 */

const { astro } = require('iztro');

const STEMS = '甲乙丙丁戊己庚辛壬癸';
const BRANCHES = '子丑寅卯辰巳午未申酉戌亥';
const PALACES = ['命宫', '父母', '福德', '田宅', '官禄', '仆役', '迁移', '疾厄', '财帛', '子女', '夫妻', '兄弟'];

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

/** 不重排盘，直接由年份 + 盘面地支推出流年 */
function directYearly(chart, year) {
  const stem = STEMS[(((year - 4) % 10) + 10) % 10];
  const branch = BRANCHES[(((year - 4) % 12) + 12) % 12];
  const host = chart.palaces.find((p) => p.earthlyBranch === branch);
  if (!host) throw new Error('找不到流年地支对应宫位: ' + branch);
  const palaceNames = Array.from({ length: 12 }, (_, i) => PALACES[(((i - host.index) % 12) + 12) % 12]);
  return { index: host.index, heavenlyStem: stem, earthlyBranch: branch, palaceNames, mutagen: SIHUA[stem] };
}

const CASES = [
  { date: '1995-06-15', timeIndex: 6, gender: '男' },
  { date: '2005-02-02', timeIndex: 2, gender: '男' },
  { date: '1990-06-15', timeIndex: 6, gender: '男' },
  { date: '1988-11-03', timeIndex: 4, gender: '女' },
  { date: '2000-01-01', timeIndex: 0, gender: '女' },
  { date: '1976-08-20', timeIndex: 9, gender: '男' },
];

let checked = 0;
const diffs = [];

for (const c of CASES) {
  const a = astro.withOptions({ type: 'solar', dateStr: c.date.replace(/-/g, '-'), ...c, language: 'zh-CN' });
  const decadals = a.decadalList();
  for (let i = 0; i < decadals.length; i += 1) {
    for (const y of a.yearlyList(i)) {
      const mine = directYearly(a, y.year);
      checked += 1;
      if (
        mine.index !== y.index ||
        mine.heavenlyStem !== y.heavenlyStem ||
        mine.earthlyBranch !== y.earthlyBranch ||
        JSON.stringify(mine.palaceNames) !== JSON.stringify(y.palaceNames) ||
        JSON.stringify(mine.mutagen) !== JSON.stringify(y.mutagen)
      ) {
        diffs.push({
          case: c.date,
          year: y.year,
          expect: { index: y.index, gz: y.heavenlyStem + y.earthlyBranch, mut: y.mutagen },
          got: { index: mine.index, gz: mine.heavenlyStem + mine.earthlyBranch, mut: mine.mutagen },
        });
      }
    }
  }
}

console.log(`对比 ${CASES.length} 张盘，共 ${checked} 个流年`);
if (diffs.length === 0) {
  console.log('✓ 全部一致：流年可由「年份 → 干支 → 太岁宫」直接推出，无需重排盘');
} else {
  console.log(`✗ ${diffs.length} 处不一致，前 5 条：`);
  diffs.slice(0, 5).forEach((d) => console.log(JSON.stringify(d)));
}

// 性能对比：直接算 vs iztro
const a = astro.withOptions({ type: 'solar', dateStr: '1995-6-15', timeIndex: 6, gender: '男', language: 'zh-CN' });
const t0 = Date.now();
for (let i = 0; i < 12; i += 1) a.yearlyList(i);
console.log(`iztro yearlyList 12 限 × 10 年: ${Date.now() - t0}ms`);

const t1 = Date.now();
for (let round = 0; round < 10; round += 1) {
  for (let year = 2001; year <= 2120; year += 1) directYearly(a, year);
}
console.log(`直接算 1200 个流年: ${Date.now() - t1}ms`);
