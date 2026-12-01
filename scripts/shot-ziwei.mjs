/**
 * 用本机 Chrome 的 CDP 打开线上页面，点排盘/流年，截图并量一下流月行的位置。
 * 只用于排查 UI，不进仓库流程。
 */
import { spawn } from 'node:child_process';
import { writeFileSync } from 'node:fs';

const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const PORT = 9333;
const URL_ = process.argv[2] ?? 'https://zhixiao.me/ziwei';

const chrome = spawn(CHROME, [
  '--headless=new',
  `--remote-debugging-port=${PORT}`,
  '--user-data-dir=/tmp/cdp-ziwei-profile',
  '--no-first-run',
  '--disable-gpu',
  'about:blank',
], { stdio: 'ignore' });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function waitVersion() {
  for (let i = 0; i < 40; i += 1) {
    try {
      const r = await fetch(`http://127.0.0.1:${PORT}/json/version`);
      if (r.ok) return r.json();
    } catch { /* 还没起来 */ }
    await sleep(250);
  }
  throw new Error('Chrome 没起来');
}

class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.id = 0;
    this.pending = new Map();
    ws.addEventListener('message', (e) => {
      const msg = JSON.parse(e.data);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        msg.error ? reject(new Error(JSON.stringify(msg.error))) : resolve(msg.result);
      }
    });
  }
  send(method, params = {}) {
    const id = ++this.id;
    this.ws.send(JSON.stringify({ id, method, params }));
    return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }));
  }
}

await waitVersion();
const tab = await (await fetch(`http://127.0.0.1:${PORT}/json/new?about:blank`, { method: 'PUT' })).json();
const ws = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r, { once: true }));
const cdp = new Cdp(ws);

await cdp.send('Page.enable');
await cdp.send('Runtime.enable');
await cdp.send('Emulation.setDeviceMetricsOverride', {
  width: 390, height: 844, deviceScaleFactor: 2, mobile: true,
});
await cdp.send('Page.navigate', { url: URL_ });
await sleep(2500);

const evalJs = async (expr) => {
  const r = await cdp.send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true });
  if (r.exceptionDetails) return { error: r.exceptionDetails.text + ' ' + (r.exceptionDetails.exception?.description ?? '') };
  return r.result.value;
};

const shot = async (name) => {
  const { data } = await cdp.send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
  writeFileSync(`/tmp/${name}.png`, Buffer.from(data, 'base64'));
  console.log('截图 /tmp/' + name + '.png');
};

await shot('ziwei-1-home');

// 点排盘
console.log('点排盘…');
await evalJs(`document.getElementById('btn-cast').click()`);
await sleep(4000);

const metrics = await evalJs(`(() => {
  const rect = (id) => { const e = document.getElementById(id); if (!e) return null; const r = e.getBoundingClientRect();
    return { top: Math.round(r.top), bottom: Math.round(r.bottom), h: Math.round(r.height), w: Math.round(r.width) }; };
  const rows = [...document.querySelectorAll('#tl-wrap .tl-row')].map((r) => {
    const c = r.querySelector('.tl-cells'); const b = r.getBoundingClientRect();
    return { label: r.querySelector('.tl-label')?.textContent.trim(), top: Math.round(b.top), h: Math.round(b.height), cells: c.children.length, scrollW: c.scrollWidth, clientW: c.clientWidth };
  });
  return {
    viewport: { h: window.innerHeight, w: window.innerWidth },
    scrollY: Math.round(window.scrollY),
    tl: rect('tl-wrap'),
    rows,
    tabbar: (() => { const t = document.querySelector('.tabbar'); if (!t) return null; const b = t.getBoundingClientRect(); return { top: Math.round(b.top) }; })(),
  };
})()`);
console.log('布局：', JSON.stringify(metrics, null, 1));

await shot('ziwei-2-result');

// 点一个流年
const clicked = await evalJs(`(() => {
  const cells = [...document.querySelectorAll('#tl-year .tl-cell')];
  const t = cells.find((c) => !c.classList.contains('active'));
  if (!t) return null;
  t.click();
  return t.dataset.y;
})()`);
await sleep(1200);
const after = await evalJs(`(() => {
  const r = document.getElementById('tl-month').getBoundingClientRect();
  return { top: Math.round(r.top), h: Math.round(r.height), cells: document.querySelectorAll('#tl-month .tl-cell').length, scrollY: Math.round(window.scrollY), active: document.querySelector('#tl-year .tl-cell.active')?.textContent?.trim() };
})()`);
console.log('点流年', clicked, '→', JSON.stringify(after));
await shot('ziwei-3-year');

// 把运限条滚进视野再拍一张
await evalJs(`document.getElementById('tl-wrap').scrollIntoView({block:'center'})`);
await sleep(400);
await shot('ziwei-4-tl');

chrome.kill();
process.exit(0);
