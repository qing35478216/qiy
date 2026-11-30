#!/usr/bin/env node
/**
 * 盘面文本格式自检。
 *
 * 这份文本是「复制盘面」按钮和 AI 工具共用的唯一来源，缺一段模型就答不出来，
 * 所以逐项断言结构，而不是只看字数。
 */

import assert from 'node:assert/strict';
import { buildChartText } from '../src/text.js';

const BIRTH = { date: '2005-02-02', hour: 4, gender: '男' };
const TODAY = '2026-11-30';

let checks = 0;
const ok = (cond, msg) => {
  checks += 1;
  assert.ok(cond, msg);
};

const { ok: success, chars, text } = buildChartText({ birth: BIRTH, today: TODAY });
const lines = text.split('\n');

console.log('字数:', chars, '行数:', lines.length);
console.log('--- 头部 ---');
console.log(lines.slice(0, 10).join('\n'));

ok(success === true, '应返回 ok');
ok(chars === text.length, 'chars 应与文本长度一致');
ok(chars > 4000, `字数应超过 4000，实际 ${chars}`);

// 结构分段齐全
for (const section of [
  '├符号定义',
  '├当前时间',
  '├基本信息',
  '├命盘十二宫',
  '├大限一览',
  '├提示',
]) {
  ok(text.includes(section), `缺少段落：${section}`);
}

// 当前时间必须能定位到流月，否则问「这个月」无从答起
ok(/│ ├今天 : 2026-11-30 周/.test(text), '缺少今天日期');
ok(text.includes('│ ├流月 :'), '缺少当前流月');
ok(text.includes('│ ├流日 :'), '缺少当前流日');
ok(text.includes('│ └小限 :'), '缺少小限');
ok(text.includes('（十月）'), '当前流月应带农历月名');

// 十二宫：神煞、限流、自化
ok((text.match(/岁前星=/g) || []).length === 12, '十二宫应各有一组岁前星');
ok((text.match(/将前星=/g) || []).length === 12, '十二宫应各有一组将前星');
ok((text.match(/│ │ └限流 : 限·/g) || []).length === 12, '十二宫应各有叠宫信息');
ok(/[↓↑]/.test(text), '缺少自化标记');

// 运限明细
ok(text.includes('的流月（按农历）'), '缺少十二流月段');
ok((text.match(/流月命宫/g) || []).length === 12, '流月应为 12 条');
ok(text.includes('←当前'), '当前月应带标记');
ok((text.match(/流年命宫/g) || []).length >= 10, '当前大限应有十年流年');
ok((text.match(/大限四化/g) || []).length === 12, '大限一览应为 12 条');

// 参数校验
assert.throws(
  () => buildChartText({ birth: BIRTH, today: '2026/11/30' }),
  /today 必须是 YYYY-MM-DD/,
);
checks += 1;

console.log(`\n✓ 盘面文本自检通过（${checks} 项断言）`);
