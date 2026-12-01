/**
 * 内核 <> 盘库 对拍：以 data/corpus 为准，逐宫比主星/辅星/小星（含庙旺、生年四化）。
 *
 * 用法：node scripts/diff-corpus.mjs [样本数]
 */
import { readFileSync, existsSync } from 'node:fs';
import { gunzipSync } from 'node:zlib';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const CORPUS = process.env.CORPUS_DIR ?? path.join(root, 'data/corpus');
const BASE = process.env.BASE ?? 'http://127.0.0.1:8787';
const N = Number(process.argv[2] ?? 200);

const Z = '子丑寅卯辰巳午未申酉戌亥';
const G = '甲乙丙丁戊己庚辛壬癸';

if (!existsSync(CORPUS)) {
  console.error(`盘库不存在：${CORPUS}`);
  process.exit(1);
}

let seed = 20261201;
const rnd = () => {
  seed ^= seed << 13;
  seed ^= seed >>> 17;
  seed ^= seed << 5;
  seed >>>= 0;
  return seed / 0xffffffff;
};

const shards = new Map();
function shard(gz, gender) {
  const k = `${gz}_${gender}`;
  if (!shards.has(k)) {
    const raw = gunzipSync(readFileSync(path.join(CORPUS, `${k}.jsonl.gz`))).toString('utf8');
    shards.set(k, raw.split('\n').filter(Boolean).map((l) => JSON.parse(l)));
  }
  return shards.get(k);
}

const strip = (s) => s.replace(/\[[↓↑][禄权科忌]\]/g, '');
function starSet(s) {
  if (!s || s === '无') return new Set();
  return new Set(strip(s).split(',').filter(Boolean));
}
const JU = { 水二局: 2, 木三局: 3, 金四局: 4, 土五局: 5, 火六局: 6 };

async function post(url, body) {
  const r = await fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  return r.json();
}

let n = 0;
let okAll = 0;
const misses = { major: 0, aux: 0, minor: 0, ju: 0 };
const samples = [];

for (let i = 0; i < N; i += 1) {
  const y = 1955 + Math.floor(rnd() * 90);
  const m = 1 + Math.floor(rnd() * 12);
  const d = 1 + Math.floor(rnd() * 28);
  const ti = Math.floor(rnd() * 12);
  const gender = rnd() < 0.5 ? '男' : '女';
  const date = `${y}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`;

  const api = await post(`${BASE}/api/v1/astrolabe`, { date, timeIndex: ti, gender });
  if (!api.ok) continue;
  const c = api.chart;
  const L = c.rawDates.lunarDate;
  const gz = G[(L.lunarYear - 4) % 10] + Z[(L.lunarYear - 4) % 12];
  // 闰月后半月按下月算
  let month = L.lunarMonth;
  if (L.isLeap && L.lunarDay > 15) month = (month % 12) + 1;
  const idx = ((month - 1) * 30 + (L.lunarDay - 1)) * 12 + ti;
  const rec = shard(gz, gender)[idx];
  if (!rec) continue;
  n += 1;

  const byZhi = {};
  for (const p of c.palaces) byZhi[p.earthlyBranch] = p;

  if (JU[c.fiveElementsClass] !== rec[5]) misses.ju += 1;
  let bad = 0;
  for (let z = 0; z < 12; z += 1) {
    const ours = byZhi[Z[z]];
    const theirs = rec[6][z];
    const fmt = (list) =>
      new Set(
        list.map((s) => {
          let t = s.name;
          if (s.brightness) t += `[${s.brightness}]`;
          if (s.mutagen) t += `[生年${s.mutagen}]`;
          return t;
        }),
      );
    const eq = (a, b) => a.size === b.size && [...a].every((x) => b.has(x));
    if (!eq(fmt(ours.majorStars), starSet(theirs[3]))) {
      misses.major += 1;
      bad += 1;
      if (samples.length < 4)
        samples.push({ date, zhi: Z[z], kind: 'major', ours: [...fmt(ours.majorStars)], theirs: [...starSet(theirs[3])] });
    }
    if (!eq(fmt(ours.minorStars), starSet(theirs[4]))) {
      misses.aux += 1;
      bad += 1;
      if (samples.length < 4)
        samples.push({ date, zhi: Z[z], kind: 'aux', ours: [...fmt(ours.minorStars)], theirs: [...starSet(theirs[4])] });
    }
    if (!eq(fmt(ours.adjectiveStars), starSet(theirs[5]))) {
      misses.minor += 1;
      bad += 1;
      if (samples.length < 4)
        samples.push({
          date,
          zhi: Z[z],
          kind: 'minor',
          ours: [...fmt(ours.adjectiveStars)],
          theirs: [...starSet(theirs[5])],
        });
    }
  }
  if (!bad && JU[c.fiveElementsClass] === rec[5]) okAll += 1;
}

console.log(`样本 ${n}｜完全一致 ${okAll}/${n}（${((okAll / n) * 100).toFixed(1)}%）`);
console.log(`宫位差异：主星 ${misses.major}｜辅星 ${misses.aux}｜小星 ${misses.minor}｜五行局 ${misses.ju}`);
for (const s of samples) {
  console.log(`\n${s.date} ${s.zhi}宫 ${s.kind}\n  内核: ${s.ours.join(',')}\n  盘库: ${s.theirs.join(',')}`);
}
if (okAll === n) console.log('\n全部一致');
else process.exitCode = 1;
