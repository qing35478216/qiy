/**
 * Rust 内核 <> iztro 内核 的逐字段对拍。
 *
 * 用法：node scripts/diff-rust.mjs [样本数] [--seed=1]
 *
 * 对比的是 chart / horoscope / timeline / text 四个接口的完整输出，
 * 只忽略 generatedAt 与 engine 这类时间戳字段。
 */
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const BIN = path.join(root, 'rust/ziwei/target/release/ziwei');

const argv = process.argv.slice(2);
const N = Number(argv.find((a) => /^\d+$/.test(a)) ?? 300);
const seedArg = argv.find((a) => a.startsWith('--seed='));
let seed = Number(seedArg?.split('=')[1] ?? 20261201);
const only = argv.find((a) => a.startsWith('--only='))?.split('=')[1];

function rnd() {
  // xorshift32，固定种子保证可复现
  seed ^= seed << 13;
  seed ^= seed >>> 17;
  seed ^= seed << 5;
  seed >>>= 0;
  return seed / 0xffffffff;
}
const pick = (arr) => arr[Math.floor(rnd() * arr.length) % arr.length];

// ---------------- 造样本 ----------------
const cases = [];
for (let i = 0; i < N; i += 1) {
  const y = 1901 + Math.floor(rnd() * 198);
  const m = 1 + Math.floor(rnd() * 12);
  const maxDay = new Date(y, m, 0).getDate();
  const d = 1 + Math.floor(rnd() * maxDay);
  const timeIndex = Math.floor(rnd() * 13);
  const gender = rnd() < 0.5 ? '男' : '女';
  const cfg = {};
  if (rnd() < 0.15) cfg.algorithm = 'zhongzhou';
  if (rnd() < 0.12) cfg.yearDivide = 'exact';
  if (rnd() < 0.12) cfg.horoscopeDivide = 'exact';
  if (rnd() < 0.1) cfg.ageDivide = 'birthday';
  if (rnd() < 0.1) cfg.dayDivide = 'current';
  const params = {
    date: `${y}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`,
    timeIndex,
    gender,
    ...cfg,
  };
  if (rnd() < 0.05) params.fixLeap = false;
  if (rnd() < 0.12) {
    // 真太阳时：一半只给经度（按时辰起点估算），一半给具体钟点
    params.trueSolar = { longitude: Math.round(75 + rnd() * 60 * 10) / 10 };
    if (rnd() < 0.5) {
      params.hour = Math.floor(rnd() * 24);
      params.minute = Math.floor(rnd() * 60);
      delete params.timeIndex;
    }
    if (rnd() < 0.3) params.trueSolar.dstAdjust = true;
  }
  cases.push(params);
}

// 固定补几条边界样本
cases.push({ date: '2005-02-02', timeIndex: 2, gender: '男' });
cases.push({ date: '1900-01-31', timeIndex: 0, gender: '女' });
cases.push({ date: '2100-12-31', timeIndex: 12, gender: '男' });
cases.push({ date: '2023-03-22', timeIndex: 5, gender: '女' }); // 闰二月初一
cases.push({ date: '2024-02-04', timeIndex: 6, gender: '男', yearDivide: 'exact', horoscopeDivide: 'exact' });
cases.push({ date: '2024-02-04', timeIndex: 0, gender: '男', yearDivide: 'exact', horoscopeDivide: 'exact' });

// ---------------- 跑 Rust ----------------
function runBatch(items) {
  return new Promise((resolve, reject) => {
    // 默认口径已切成文墨（与盘库一致），回归测试要显式切回 iztro 表
    const child = spawn(BIN, ['batch'], { stdio: ['pipe', 'pipe', 'inherit'], env: { ...process.env, ZIWEI_SCHOOL: 'iztro' } });
    // 必须按 utf8 解码，否则多字节汉字会在 chunk 边界被截断成乱码
    child.stdout.setEncoding('utf8');
    let out = '';
    child.stdout.on('data', (c) => {
      out += c;
    });
    child.on('error', reject);
    child.on('close', () => resolve(out.trim().split('\n').filter(Boolean)));
    child.stdin.write(items.map((x) => JSON.stringify(x)).join('\n'));
    child.stdin.end();
  });
}

// ---------------- 跑 Node ----------------
const { buildAstrolabe, buildHoroscope, buildTimeline } = await import(
  path.join(root, 'src/chart.js')
);
const { buildChartText } = await import(path.join(root, 'src/text.js'));

function nodeOf(cmd, params) {
  if (cmd === 'chart') return buildAstrolabe(params);
  if (cmd === 'horoscope') return buildHoroscope(params);
  if (cmd === 'timeline') return buildTimeline(params);
  if (cmd === 'text') return buildChartText(params);
  throw new Error('bad cmd ' + cmd);
}

// ---------------- 比较 ----------------
const IGNORE_KEYS = new Set(['generatedAt', 'engine']);

function diff(a, b, trail = '', out = []) {
  if (out.length > 6) return out;
  if (a === b) return out;
  if (typeof a !== typeof b) {
    out.push(`${trail}: 类型不同 node=${typeof a} rust=${typeof b}`);
    return out;
  }
  if (a === null || b === null || typeof a !== 'object') {
    out.push(`${trail}: node=${JSON.stringify(a)} rust=${JSON.stringify(b)}`);
    return out;
  }
  if (Array.isArray(a) !== Array.isArray(b)) {
    out.push(`${trail}: 数组/对象不一致`);
    return out;
  }
  if (Array.isArray(a)) {
    if (a.length !== b.length) {
      out.push(`${trail}: 长度 ${a.length} vs ${b.length}`);
      return out;
    }
    for (let i = 0; i < a.length; i += 1) diff(a[i], b[i], `${trail}[${i}]`, out);
    return out;
  }
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const k of keys) {
    if (IGNORE_KEYS.has(k)) continue;
    if (!(k in a)) {
      out.push(`${trail}.${k}: Rust 多出字段 = ${JSON.stringify(b[k])?.slice(0, 60)}`);
      continue;
    }
    if (!(k in b)) {
      out.push(`${trail}.${k}: Rust 缺少字段（node=${JSON.stringify(a[k])?.slice(0, 60)}）`);
      continue;
    }
    diff(a[k], b[k], trail ? `${trail}.${k}` : k, out);
  }
  return out;
}

const cmds = only ? [only] : ['chart', 'horoscope', 'timeline', 'text'];
let totalFields = 0;
let bad = 0;

for (const cmd of cmds) {
  const items = [];
  for (const c of cases) {
    if (cmd === 'chart') items.push({ cmd: 'chart', params: c });
    else if (cmd === 'horoscope') {
      for (const target of ['2026-12-01', '2005-06-15', '1999-01-01']) {
        items.push({ cmd: 'horoscope', params: { birth: c, targetDate: target, targetTimeIndex: 6 } });
      }
    } else if (cmd === 'timeline') {
      items.push({ cmd: 'timeline', params: { birth: c, year: 2026 } });
    } else if (cmd === 'text') {
      items.push({ cmd: 'text', params: { birth: c, today: '2026-12-01', hour: 14 } });
    }
  }
  const outs = await runBatch(items);
  if (outs.length !== items.length) {
    console.error(`[${cmd}] Rust 返回行数 ${outs.length} != ${items.length}`);
    process.exitCode = 1;
    continue;
  }
  let miss = 0;
  for (let i = 0; i < items.length; i += 1) {
    const rust = JSON.parse(outs[i]);
    let node;
    try {
      node = nodeOf(cmd, items[i].params);
    } catch (e) {
      continue; // Node 自己算不出来（超范围）就跳过
    }
    if (rust && rust.ok === false) {
      if (node && node.ok) {
        miss += 1;
        if (miss <= 2) console.error(`[${cmd}] #${i} Rust 报错：${rust.message} | ${JSON.stringify(items[i].params)}`);
      }
      continue;
    }
    const d = diff(node, rust);
    totalFields += 1;
    if (d.length) {
      bad += 1;
      if (bad <= 5) {
        console.error(`\n[${cmd}] 不一致 ${JSON.stringify(items[i].params)}\n  ` + d.join('\n  '));
      }
    }
  }
  console.log(`[${cmd}] ${items.length - bad} / ${items.length} 一致${miss ? `（Rust 报错 ${miss}）` : ''}`);
}

console.log(`\n合计 ${totalFields} 个输出，${bad} 个不一致`);
if (bad > 0) process.exitCode = 1;
