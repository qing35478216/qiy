/**
 * 从 iztro / lunar-typescript 抽取静态数据，生成 Rust 侧的数据表。
 *
 * 为什么用生成而不是手抄：
 * - 农历月长、闰月、节气时刻这些数据一旦抄错，排盘结果就会和现在的内核分叉，
 *   而这种错在测试里极难定位（差一天就差一个宫位）。
 * - 直接调用现在的内核把表导出，等于让两套实现共用同一份事实来源。
 *
 * 产物：rust/ziwei/src/data_gen.rs
 */
import { createRequire } from 'node:module';
import { writeFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';

const require = createRequire(import.meta.url);
const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const req = (p) => require(path.join(root, 'node_modules', p));

const { STARS_INFO } = req('iztro/lib/data/stars.js');
const { heavenlyStems } = req('iztro/lib/data/heavenlyStems.js');
const zhCN = req('iztro/lib/i18n/locales/zh-CN/index.js').default;
const { Solar, Lunar, LunarYear } = require(path.join(root, 'node_modules/lunar-typescript'));

const Y0 = 1900;
const Y1 = 2100;

// ---------------- 农历年表 ----------------
// 每年：正月初一的公历日期 + 该年所有月（月份、是否闰月、天数）
const yearStart = [];
const monthFlat = [];
const monthOff = [0];

for (let y = Y0; y <= Y1; y += 1) {
  const months = LunarYear.fromYear(y).getMonthsInYear();
  const first = Lunar.fromYmd(y, 1, 1).getSolar();
  yearStart.push([first.getYear(), first.getMonth(), first.getDay()]);
  for (const m of months) {
    const raw = m.getMonth();
    monthFlat.push([Math.abs(raw), raw < 0 ? 1 : 0, m.getDayCount()]);
  }
  monthOff.push(monthFlat.length);
}
if (yearStart.length !== Y1 - Y0 + 1) throw new Error('year table size mismatch');

// ---------------- 十二节（用于立春/节气分界） ----------------
const JIE = [
  ['立春', 2], ['惊蛰', 3], ['清明', 4], ['立夏', 5], ['芒种', 6], ['小暑', 7],
  ['立秋', 8], ['白露', 9], ['寒露', 10], ['立冬', 11], ['大雪', 0], ['小寒', 1],
];

// 把 1899~2101 各农历年的节气表全并起来，按「节气名-公历年」建索引
const jieMap = new Map();
for (let y = Y0 - 2; y <= Y1 + 1; y += 1) {
  const table = Lunar.fromYmd(y, 6, 1).getJieQiTable();
  for (const [name, solar] of Object.entries(table)) {
    if (!JIE.some(([n]) => n === name)) continue;
    jieMap.set(`${name}-${solar.getYear()}`, solar);
  }
}

const jieRows = [];
for (let y = Y0; y <= Y1; y += 1) {
  for (const [name] of JIE) {
    // 小寒落在次年 1 月
    const targetYear = name === '小寒' ? y + 1 : y;
    const solar = jieMap.get(`${name}-${targetYear}`);
    if (!solar) throw new Error(`missing jieqi ${name} ${targetYear}`);
    jieRows.push([
      solar.getYear(), solar.getMonth(), solar.getDay(),
      solar.getHour(), solar.getMinute(),
    ]);
  }
}

// ---------------- 名称表 ----------------
const names = Object.entries(zhCN).filter(([, v]) => typeof v === 'string');
names.sort((a, b) => (a[0] < b[0] ? -1 : 1));

// 亮度表：STARS_INFO 里的英文档位换成中文，'' 保持 ''
const BRIGHT_ZH = { miao: '庙', wang: '旺', de: '得', li: '利', ping: '平', bu: '不', xian: '陷', '': '' };
const bright = [];
for (const [star, info] of Object.entries(STARS_INFO)) {
  if (!info.brightness) continue;
  bright.push([star, info.brightness.map((b) => BRIGHT_ZH[b] ?? b)]);
}

// 十天干四化
const mutagen = Object.entries(heavenlyStems).map(([stem, info]) => [stem, info.mutagen]);

// ---------------- 输出 Rust ----------------
const q = (s) => JSON.stringify(s).replace(/\\u([0-9a-fA-F]{4})/g, (_, h) => String.fromCharCode(parseInt(h, 16)));
const out = [];
out.push('// 本文件由 scripts/gen-rust-data.mjs 生成，勿手改。');
out.push(`// 数据源：iztro@${req('iztro/package.json').version} / lunar-typescript@${req('lunar-typescript/package.json').version}`);
out.push('');
out.push(`pub const YEAR_MIN: i32 = ${Y0};`);
out.push(`pub const YEAR_MAX: i32 = ${Y1};`);
out.push('');
out.push('/// 农历年正月初一（公历年、月、日），下标 = 农历年 - YEAR_MIN');
out.push('pub static YEAR_START: [[i16; 3]; ' + yearStart.length + '] = [');
for (const r of yearStart) out.push(`    [${r.join(', ')}],`);
out.push('];');
out.push('');
out.push('/// 月表：(月序, 是否闰月, 天数)，按年顺序平铺');
out.push('pub static MONTHS: [[u8; 3]; ' + monthFlat.length + '] = [');
for (const r of monthFlat) out.push(`    [${r.join(', ')}],`);
out.push('];');
out.push('');
out.push('/// 每年的月表在 MONTHS 中的起止下标');
out.push('pub static MONTH_OFF: [u16; ' + monthOff.length + '] = [');
out.push('    ' + monthOff.join(', '));
out.push('];');
out.push('');
out.push('/// 十二节：干支年 Y 的 寅~丑 月起始时刻 (年, 月, 日, 时, 分)，下标 = (Y - YEAR_MIN) * 12 + i');
out.push('pub static JIE: [[i16; 5]; ' + jieRows.length + '] = [');
for (const r of jieRows) out.push(`    [${r.join(', ')}],`);
out.push('];');
out.push('');
out.push('/// 节气名 -> 月支序号（寅=0）');
out.push('pub static JIE_BRANCH: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];');
out.push('');
out.push('/// 星曜亮度（从寅宫起 12 宫）');
out.push('pub static BRIGHTNESS: &[(&str, [&str; 12])] = &[');
for (const [star, arr] of bright) out.push(`    (${q(star)}, [${arr.map(q).join(', ')}]),`);
out.push('];');
out.push('');
out.push('/// 十天干四化（禄权科忌）');
out.push('pub static MUTAGEN: &[(&str, [&str; 4])] = &[');
for (const [stem, arr] of mutagen) out.push(`    (${q(stem)}, [${arr.map(q).join(', ')}]),`);
out.push('];');
out.push('');
out.push('/// zh-CN 词表');
out.push('pub static NAMES: &[(&str, &str)] = &[');
for (const [k, v] of names) out.push(`    (${q(k)}, ${q(v)}),`);
out.push('];');
out.push('');

const dir = path.join(root, 'rust/ziwei/src');
mkdirSync(dir, { recursive: true });
writeFileSync(path.join(dir, 'data_gen.rs'), out.join('\n'));
console.log(`data_gen.rs: years=${yearStart.length} months=${monthFlat.length} jie=${jieRows.length} names=${names.length} bright=${bright.length}`);
console.log('立春 2026 =', jieRows[(2026 - Y0) * 12].join('-'));
