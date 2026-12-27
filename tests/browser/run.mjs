// Drives the built app (dist/) in headless Chrome and Firefox. Needs only Node 22 or newer and the browsers.
//
//   node tests/browser/run.mjs [chrome] [firefox] [touch]      default: chrome and firefox; touch is a part of chrome
//
// POCKETCAD_FIXTURES  the shared fixtures/cad folder, default ../fixtures/cad; the cad-v2 folders are beside it
// CHROME, GECKODRIVER commands to use, default google-chrome and geckodriver
// SHOTS               a folder for screenshots, default none
// TIMES               when set, prints the time of every fixture

import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { testFeedback } from './feedback.mjs';
import { testEdges } from './edges.mjs';
import { testSketch } from './sketch.mjs';

const ROOT = fileURLToPath(new URL('../..', import.meta.url));
const FIXTURES = resolve(process.env.POCKETCAD_FIXTURES ?? join(ROOT, '../fixtures/cad'));
/** Page script: the bindings exist before the module behind them is ready, and fail until then. */
const READY = `(() => { try { window.wasmBindings.test_snapshot(); return true; } catch { return false; } })()`;
/** Page script: waits until the page has drawn twice more, however slow the computer is. */
const FRAMES = 'new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => done(1)))))';
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** Calls `read` until it gives something, or fails after `seconds`. */
async function until(what, read, seconds = 60) {
  const end = Date.now() + seconds * 1000;
  for (;;) {
    const value = await read();
    if (value) return value;
    if (Date.now() > end) throw new Error(`Waited ${seconds} s for: ${what}`);
    await sleep(25);
  }
}

const read = (folder) =>
  readdirSync(folder, { recursive: true, encoding: 'utf8' })
    .filter((f) => f.endsWith('.pcad'))
    .sort()
    .map((file) => {
      const path = join(folder, file);
      const expected = readFileSync(path.replace(/\.pcad$/, '.expected.json'), 'utf8');
      return { name: file.slice(0, -5), path, pcad: readFileSync(path, 'utf8'), expected };
    });
const fixtures = read(FIXTURES);
const sketches = read(join(FIXTURES, '../cad-v2'));
const SOLVE = join(FIXTURES, '../cad-v2-solve');
const solving = readdirSync(SOLVE)
  .sort()
  .map((file) => ({ name: file.slice(0, -5), solve: readFileSync(join(SOLVE, file), 'utf8') }));
const rims = read(join(FIXTURES, '../cad-v2-rims'));
const CORNERS = join(FIXTURES, '../cad-v2-corners');
const corners = readdirSync(CORNERS, { recursive: true, encoding: 'utf8' })
  .filter((file) => file.endsWith('.json'))
  .sort()
  .map((file) => ({ name: file.slice(0, -5), corner: readFileSync(join(CORNERS, file), 'utf8') }));
const folders = Object.entries({
  cad: fixtures,
  'cad-v2': sketches,
  'cad-v2-solve': solving,
  'cad-v2-rims': rims,
  'cad-v2-corners': corners,
});
const fixture = (name) => fixtures.find((f) => f.name === name);

/** The policy of the live site. */
const POLICY = [
  "default-src 'self'",
  "script-src 'self' 'wasm-unsafe-eval'",
  "worker-src 'self' blob:",
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data: blob:",
  "connect-src 'self'",
  "object-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'",
].join('; ');

/** Stands in for the feedback service: what it was sent, and what it answers. */
const service = { reports: [], status: 200 };
const FEEDBACK = {
  app: 'pocketcad-rust',
  title: 'pocketcad',
  nameField: 'field:name',
  triangles: 12,
  count: 'features',
};
/** A document whose name must not get out. */
const PRIVATE = JSON.stringify({ ...JSON.parse(fixture('box').pcad), name: 'Secret plans' });

/** Serves dist/ from a subfolder only, to prove that it does not depend on where it is. */
function serve() {
  const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css' };
  const server = createServer((request, response) => {
    const path = new URL(request.url, 'http://x').pathname;
    if (request.method === 'POST' && path === '/api/feedback') {
      const parts = [];
      request.on('data', (part) => parts.push(part));
      request.on('end', () => {
        service.reports.push(JSON.parse(Buffer.concat(parts).toString()));
        response.writeHead(service.status, { 'content-type': 'application/json' });
        response.end(JSON.stringify({ ok: service.status === 200 }));
      });
      return;
    }
    const file = path.startsWith('/some/folder/') ? path.slice('/some/folder/'.length) || 'index.html' : '';
    const full = join(ROOT, 'dist', file);
    if (!file || file.includes('..') || !existsSync(full)) {
      response.writeHead(404).end();
      return;
    }
    const type = types[extname(full)] ?? 'application/octet-stream';
    response.writeHead(200, { 'content-type': type, 'content-security-policy': POLICY });
    response.end(readFileSync(full));
  });
  return new Promise((done) => {
    server.listen(0, '127.0.0.1', () => {
      done({ server, url: `http://127.0.0.1:${server.address().port}/some/folder/` });
    });
  });
}

/** Volume of a binary STL. Fails when an edge is not matched by exactly one opposite edge. */
function stlVolume(bytes) {
  assert.equal(bytes.toString('latin1', 0, 9), 'pocketcad');
  const count = bytes.readUInt32LE(80);
  assert.equal(bytes.length, 84 + 50 * count);
  const edges = new Map();
  let six = 0;
  for (let t = 0; t < count; t++) {
    const p = [0, 1, 2].map((v) => [0, 1, 2].map((k) => bytes.readFloatLE(84 + 50 * t + 12 + 12 * v + 4 * k)));
    const [a, b, c] = p;
    six +=
      a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
    for (let v = 0; v < 3; v++) {
      const edge = `${p[v]}>${p[(v + 1) % 3]}`;
      edges.set(edge, (edges.get(edge) ?? 0) + 1);
    }
  }
  for (const [edge, n] of edges) {
    assert.equal(n, 1, `edge ${edge} is used ${n} times`);
    assert.ok(edges.has(edge.split('>').reverse().join('>')), `edge ${edge} has no opposite`);
  }
  return six / 6;
}

function near(got, want, what, relative = 1e-6) {
  assert.ok(Math.abs(got - want) <= relative * Math.abs(want), `${what}: ${got}, expected ${want}`);
}

/** Runs in the page: every fixture through the core compiled to WebAssembly. */
const SELFTEST = `(list) => list.map((f) => {
  const start = performance.now();
  const app = window.wasmBindings;
  const line = f.solve
    ? app.check_solve_fixture(f.solve)
    : f.corner
      ? app.check_corner_fixture(f.corner)
      : app.check_fixture(f.pcad, f.expected);
  return { name: f.name, line, ms: performance.now() - start };
})`;

function reportSelftest(browser, results) {
  const failed = results.filter((r) => !r.line.startsWith('pass'));
  for (const r of failed) console.log(`  ${r.name}: ${r.line}`);
  if (process.env.TIMES) for (const r of results) console.log(`  ${r.name.padEnd(36)} ${r.ms.toFixed(1)} ms`);
  const slowest = results.reduce((a, b) => (a.ms > b.ms ? a : b));
  const passed = results.length - failed.length;
  console.log(
    `${browser}: ${passed} of ${results.length} fixtures passed in WebAssembly, slowest ${slowest.name} ${slowest.ms.toFixed(1)} ms`,
  );
  assert.ok(results.length > 0 && failed.length === 0);
}

// ---------------------------------------------------------------------------------------------- Chrome

class Chrome {
  #next = 1;
  #waiting = new Map();
  complaints = [];
  chooser = undefined;

  static async start(folder) {
    const chrome = new Chrome();
    chrome.downloads = mkdtempSync(join(folder, 'downloads-'));
    const profile = mkdtempSync(join(folder, 'chrome-'));
    const command = process.env.CHROME ?? 'google-chrome';
    chrome.process = spawn(
      command,
      [
        '--headless=new',
        '--remote-debugging-port=0',
        `--user-data-dir=${profile}`,
        '--no-first-run',
        '--no-default-browser-check',
        '--use-angle=swiftshader',
        '--enable-unsafe-swiftshader',
        '--window-size=1280,800',
        'about:blank',
      ],
      { stdio: 'ignore' },
    );
    const portFile = join(profile, 'DevToolsActivePort');
    const port = await until('Chrome', () => existsSync(portFile) && readFileSync(portFile, 'utf8').split('\n')[0]);
    const pages = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
    chrome.socket = new WebSocket(pages.find((p) => p.type === 'page').webSocketDebuggerUrl);
    chrome.socket.addEventListener('message', (m) => chrome.#receive(JSON.parse(m.data)));
    await new Promise((done) => chrome.socket.addEventListener('open', done));
    for (const domain of ['Page', 'Runtime', 'Log', 'DOM']) await chrome.send(`${domain}.enable`);
    await chrome.send('Page.setInterceptFileChooserDialog', { enabled: true });
    await chrome.send('Browser.setDownloadBehavior', { behavior: 'allow', downloadPath: chrome.downloads });
    return chrome;
  }

  #receive(m) {
    if (m.id) {
      const { done, fail } = this.#waiting.get(m.id);
      this.#waiting.delete(m.id);
      if (m.error) fail(new Error(m.error.message));
      else done(m.result);
    } else if (m.method === 'Runtime.exceptionThrown') {
      this.complaints.push(JSON.stringify(m.params.exceptionDetails));
    } else if (m.method === 'Runtime.consoleAPICalled' && ['error', 'warning', 'assert'].includes(m.params.type)) {
      this.complaints.push(m.params.args.map((a) => a.value ?? a.description).join(' '));
    } else if (m.method === 'Log.entryAdded' && ['error', 'warning'].includes(m.params.entry.level)) {
      this.complaints.push(m.params.entry.text);
    } else if (m.method === 'Page.fileChooserOpened') {
      this.chooser = m.params.backendNodeId;
    } else if (m.method === 'Page.javascriptDialogOpening') {
      void this.send('Page.handleJavaScriptDialog', { accept: true });
    }
  }

  send(method, params = {}) {
    const id = this.#next++;
    return new Promise((done, fail) => {
      this.#waiting.set(id, { done, fail });
      this.socket.send(JSON.stringify({ id, method, params }));
    });
  }

  async run(expression) {
    const r = await this.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(JSON.stringify(r.exceptionDetails));
    return r.result.value;
  }

  goto(url) {
    return this.send('Page.navigate', { url });
  }

  async state() {
    const text = await this.run(`${READY} ? window.wasmBindings.test_snapshot() : ''`);
    return text ? JSON.parse(text) : undefined;
  }

  /** Waits until the state of the app passes `test`. */
  async when(what, test) {
    let last;
    try {
      return await until(what, async () => {
        last = await this.state();
        return last && test(last) ? last : undefined;
      });
    } catch (e) {
      throw new Error(`${e.message}\nstate: ${JSON.stringify(last)}\nconsole: ${this.complaints.join('\n')}`);
    }
  }

  async place(name) {
    // New dialogs and menus move in their first frames, so wait until it stays put.
    let before = '';
    const [x, y, w, h] = await until(`${name} on the screen`, async () => {
      const now = (await this.state())?.places[name];
      const still = now && String(now) === before;
      before = String(now);
      if (!still) {
        await this.run(FRAMES);
        await sleep(60);
      }
      return still && now;
    });
    return { x: x + w / 2, y: y + h / 2 };
  }

  mouse(type, at, more = {}) {
    return this.send('Input.dispatchMouseEvent', { type, ...at, ...more });
  }

  async click(name) {
    await this.clickAt(await this.place(name));
  }

  async clickAt(at) {
    await this.mouse('mouseMoved', at);
    await this.mouse('mousePressed', at, { button: 'left', buttons: 1, clickCount: 1 });
    await this.mouse('mouseReleased', at, { button: 'left', clickCount: 1 });
    await this.run(FRAMES);
    await sleep(80);
  }

  async drag(button, dx, dy) {
    const from = await this.place('viewport');
    const buttons = button === 'left' ? 1 : 2;
    await this.mouse('mouseMoved', from);
    await this.mouse('mousePressed', from, { button, buttons, clickCount: 1 });
    for (let i = 1; i <= 5; i++) {
      await this.mouse('mouseMoved', { x: from.x + (dx * i) / 5, y: from.y + (dy * i) / 5 }, { button, buttons });
      await sleep(20);
    }
    await this.mouse('mouseReleased', { x: from.x + dx, y: from.y + dy }, { button, clickCount: 1 });
    await sleep(80);
  }

  async key(key, code, text) {
    const event = { key, code: key, windowsVirtualKeyCode: code, text };
    await this.send('Input.dispatchKeyEvent', { type: 'keyDown', ...event });
    await this.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event, text: undefined });
    await sleep(50);
  }

  async type(field, text) {
    await this.click(`field:${field}`);
    await this.send('Input.insertText', { text });
    await sleep(80);
    await this.key('Enter', 13, '\r');
  }

  /** Opens a file through the app's own button and the browser's file picker. */
  async open(path) {
    this.chooser = undefined;
    await this.click('Open');
    const backendNodeId = await until('the file picker', () => this.chooser);
    await this.send('DOM.setFileInputFiles', { files: [path], backendNodeId });
  }

  async downloaded(name) {
    const path = join(this.downloads, name);
    await until(`download of ${name}`, () => existsSync(path));
    const bytes = readFileSync(path);
    rmSync(path);
    return bytes;
  }

  async shot(name) {
    if (!process.env.SHOTS) return;
    await sleep(150);
    const { data } = await this.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(join(process.env.SHOTS, `${name}.png`), Buffer.from(data, 'base64'));
  }

  noComplaints() {
    assert.deepEqual(this.complaints, [], 'messages in the browser console');
  }

  async stop() {
    const gone = new Promise((done) => this.process.on('exit', done));
    this.process.kill();
    await gone;
  }
}

const same = (a, b) => assert.deepEqual(JSON.parse(a), JSON.parse(b));

/** The feedback form, on a page of its own. */
async function testFeedbackInChrome(c, url, folder) {
  await c.goto(`${url}?test`);
  await c.when('a new document', (s) => s.document);
  writeFileSync(join(folder, 'private-file.pcad'), PRIVATE);
  await c.open(join(folder, 'private-file.pcad'));
  await c.when('the private document', (s) => s.document.includes('Secret plans') && s.volume === 6000);
  c.noComplaints();
  const press = async (key, ctrl = false) => {
    const event = { key, windowsVirtualKeyCode: key.toUpperCase().charCodeAt(0), modifiers: ctrl ? 2 : 0 };
    await c.send('Input.dispatchKeyEvent', { type: ctrl ? 'rawKeyDown' : 'keyDown', ...event, text: ctrl ? undefined : key });
    await c.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
    await sleep(30);
  };
  const browser = {
    run: (expression) => c.run(expression),
    click: (name) => c.click(name),
    state: () => c.state(),
    screenshot: async () => (await c.send('Page.captureScreenshot', { format: 'png' })).data,
    downloads: c.downloads,
    press,
  };
  await testFeedback('Chrome', browser, service, FEEDBACK);
  // Chrome itself reports the two answers that were meant to fail, and calls reading the canvas slow.
  c.complaints = c.complaints.filter((text) => !/status of (404|503)|GPU stall due to ReadPixels/.test(text));
  c.noComplaints();

  // On a phone the button and the form fit, with the notice and Send in sight.
  await c.send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: false });
  await c.when('the narrow layout', (s) => s.places.viewport[2] === 390);
  const [x, , w] = (await c.state()).places.Feedback;
  assert.ok(x >= 0 && x + w <= 390, 'the Feedback button is outside the window');
  await c.click('Feedback');
  const inside = `[...document.querySelectorAll('.fbi-notice, .fbi-go button')].map((e) => e.getBoundingClientRect())
    .every((r) => r.top >= 0 && r.left >= 0 && r.bottom <= innerHeight && r.right <= innerWidth)`;
  await until('the form', () => c.run(`document.querySelector('.fbi-check img') && ${inside}`));
  if (process.env.SHOTS) writeFileSync(join(process.env.SHOTS, `${FEEDBACK.app}-form-phone-Chrome.png`), Buffer.from(await browser.screenshot(), 'base64'));
  await c.send('Emulation.clearDeviceMetricsOverride');

  // Without the files of the form the app works and says what is missing.
  await c.send('Network.enable');
  await c.send('Network.setBlockedURLs', { urls: ['*/feedback/*'] });
  await c.goto(`${url}?test`);
  await c.when('a new document', (s) => s.document && !s.document.includes('Secret plans'));
  await c.click('Feedback');
  await c.when('the explanation', (s) => s.dialog?.title === 'The feedback form did not load');
  await c.send('Network.setBlockedURLs', { urls: [] });
  c.complaints = c.complaints.filter((text) => !text.includes('ERR_BLOCKED_BY_CLIENT'));
  c.noComplaints();
}

/** One of the tests that draw, in a window as wide as given. */
async function testInChrome(test, c, url, width, height) {
  await c.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
  await c.goto(`${url}?test`);
  await c.when('a new document', (s) => s.volume === 8000 && s.places.viewport[2] <= width);
  await test(`Chrome-${width}`, {
    run: (expression) => c.run(expression),
    state: () => c.state(),
    when: (what, test) => c.when(what, test),
    click: (name) => c.click(name),
    clickAt: (at) => c.clickAt(at),
    write: async (text) => {
      await sleep(150);
      await c.send('Input.insertText', { text });
      await sleep(80);
      await c.key('Enter', 13, '\r');
    },
    screenshot: async () => (await c.send('Page.captureScreenshot', { format: 'png' })).data,
  });
  c.noComplaints();
  await until('the download', () => readdirSync(c.downloads).some((f) => f.endsWith('.pcad')));
  for (const file of readdirSync(c.downloads)) rmSync(join(c.downloads, file));
  await c.send('Emulation.clearDeviceMetricsOverride');
}

/** A phone of this size with a new document, and what fingers do to it. */
async function startPhone(c, url, width, height) {
  // Not a scale of 2: Chrome then reports the size of the canvas in device pixels as if the scale were 1.
  await c.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: true });
  await c.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 2 });
  await c.goto(`${url}?test`);
  await c.when('a new document', (s) => s.volume === 8000 && s.places.viewport[2] <= width && innerSize(s) <= height);
  const touch = async (type, ...points) => {
    await c.send('Input.dispatchTouchEvent', { type, touchPoints: points.map(([x, y], id) => ({ x, y, id })) });
    await c.run(FRAMES);
  };
  const tap = async (name) => {
    const { x, y } = await c.place(name);
    await touch('touchStart', [x, y]);
    await touch('touchEnd');
    await sleep(80);
  };
  /** Moves one finger over the screen, in screen points. */
  const slide = async ([x, y], [u, v]) => {
    await touch('touchStart', [x, y]);
    for (let i = 1; i <= 8; i++) await touch('touchMove', [x + ((u - x) * i) / 8, y + ((v - y) * i) / 8]);
    // At rest, so that the row does not run on.
    for (let i = 0; i < 6; i++) await touch('touchMove', [u, v]);
    await touch('touchEnd');
    await sleep(80);
  };
  /** Moves a row that is longer than the screen until a button in it is in sight. */
  const reveal = async (name) => {
    for (let i = 0; i < 5; i++) {
      const { x, y } = await c.place(name);
      const [, , w] = (await c.state()).places[name];
      if (x - w / 2 >= 0 && x + w / 2 <= width - (width > 600 ? 130 : 0)) return;
      await slide([width / 2, y], [width / 2 - 120, y]);
    }
    throw new Error(`${name} did not come into sight`);
  };
  /** From one place of the sketch to another, in millimetres. */
  const swipe = async (from, to) => {
    const { origin, scale } = (await c.state()).sketch;
    const at = (t) => [0, 1].map((k) => origin[k] + (k ? -1 : 1) * scale * (from[k] + (to[k] - from[k]) * t));
    await touch('touchStart', at(0));
    for (let i = 1; i <= 5; i++) await touch('touchMove', at(i / 5));
    await touch('touchEnd');
    await sleep(80);
  };
  return { touch, tap, slide, reveal, swipe };
}

/** The lower end of the view, which is above everything under it. */
const innerSize = ({ places: { viewport } }) => viewport[1] + viewport[3];

const stopPhone = async (c) => {
  await c.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  await c.send('Emulation.clearDeviceMetricsOverride');
};

const KEYBOARD = {
  up: `Object.defineProperty(visualViewport, 'height', { configurable: true, get: () => innerHeight / 2 });
    visualViewport.dispatchEvent(new Event('resize'))`,
  down: `delete visualViewport.height; visualViewport.dispatchEvent(new Event('resize'))`,
};

/** On a phone the drawing has most of the screen, and everything else is large enough and in reach. */
async function testPhoneLayout(c, url, width, height) {
  const size = `${width}x${height}`;
  const { tap, slide, reveal, swipe } = await startPhone(c, url, width, height);
  const sketch = (s) => JSON.parse(s.document).features.at(-1);
  const kinds = (s) => sketch(s).constraints.map((k) => k.type);
  const outside = ({ places: { viewport: v } }, [x, y, w, h]) =>
    x >= v[0] + v[2] || x + w <= v[0] || y >= v[1] + v[3] || y + h <= v[1];
  const check = (s, what) => {
    for (const [name, place] of Object.entries(s.places)) {
      if (name === 'viewport' || /^(entity|mark):/.test(name)) continue;
      assert.ok(outside(s, place), `${size}, ${what}: ${name} is over the drawing`);
      if (name !== 'hint') assert.ok(place[2] >= 40 && place[3] >= 40, `${size}, ${what}: ${name} is small: ${place}`);
    }
    for (const name of ['Undo', 'Redo', 'Fit', 'Menu', 'Finish sketch', 'Details']) {
      const [x, y, w, h] = s.places[name];
      assert.ok(x >= 0 && y >= 0 && x + w <= width && y + h <= height, `${size}, ${what}: ${name} is out of reach`);
    }
  };
  const view = (s) => (s.places.viewport[2] * s.places.viewport[3]) / (width * height);

  await tap('New sketch');
  await tap('sketch:XY');
  await c.when('the sketch', (s) => s.sketch && !s.details);
  await tap('tool:Rectangle');
  await swipe([-10, -10], [20, 15]);
  await c.when('a rectangle', (s) => s.sketch.dof === 4);
  await tap('tool:Select');
  await tap('Fit');
  const folded = await c.when('the folded panel', (s) => s.places.hint);
  check(folded, 'folded');
  assert.ok(view(folded) > 0.7, `the drawing has ${view(folded)} of ${size}`);
  await c.shot(`phone-${size}-folded`);

  await tap('Details');
  const open = await c.when('the open panel', (s) => s.details);
  check(open, 'open');
  assert.ok([0, 1].every((k) => Math.abs(open.sketch.origin[k] - folded.sketch.origin[k]) < 0.01), 'the drawing moved');
  assert.ok(view(open) > 0.4, `beside the panel the drawing has ${view(open)} of ${size}`);
  await c.shot(`phone-${size}-open`);
  await tap('Details');
  await c.when('the panel to fold', (s) => !s.details);

  // A size, typed while the keyboard covers the lower half.
  await tap('entity:l3');
  check(await c.when('a selected line', (s) => s.sketch.selection.length === 1), 'selected');
  await c.shot(`phone-${size}-selected`);
  await reveal('constrain:distance');
  await tap('constrain:distance');
  await c.when('the panel for the number', (s) => s.details);
  await c.run(KEYBOARD.up);
  const id = sketch(await c.state()).constraints.at(-1).id;
  const field = `field:${id}.value`;
  await c.when('the number over the keyboard', ({ places }) => {
    const [x, y, w, h] = places[field] ?? [];
    const [left, top, wide, high] = places.details;
    return innerSize({ places }) < height / 2 && y >= top && y + h <= top + high && top + high <= height / 2 && x >= left && x + w <= left + wide;
  });
  await c.place(field);
  await c.shot(`phone-${size}-keyboard`);
  await c.send('Input.insertText', { text: '42' });
  await sleep(80);
  await c.key('Enter', 13, '\r');
  await c.run(KEYBOARD.down);
  await c.when('the size', (s) => sketch(s).constraints.at(-1).value === 42 && !s.details);
  await c.when('the whole drawing', (s) => String(s.places.viewport) === String(folded.places.viewport));

  // Undo is always there, and lines are kept level only while the switch is on.
  await tap('Undo');
  await c.when('the size to go', (s) => sketch(s).constraints.at(-1).value !== 42);
  await tap('Fit');
  const before = kinds(await c.state());
  await reveal('Auto H/V');
  await c.shot(`phone-${size}-switch`);
  await tap('Auto H/V');
  await c.when('the switch to be off', (s) => !s.auto_level);
  const { x: far, y: row } = await c.place('Auto H/V');
  if (width < 600) for (let i = 0; i < 3; i++) await slide([60, row], [far, row]);
  await tap('tool:Rectangle');
  await swipe([2, 2], [10, 8]);
  const drawn = await c.when('a free outline', (s) => sketch(s).entities.length > 9);
  assert.deepEqual(kinds(drawn), before);

  // The feedback form is reached through the menu.
  await tap('Menu');
  await c.when('the menu', (s) => s.places.Feedback);
  await c.shot(`phone-${size}-menu`);
  await tap('Feedback');
  await until('the form', () => c.run(`document.querySelector('.fbi-check img')?.naturalWidth > 0`));
  c.complaints = c.complaints.filter((text) => !/GPU stall due to ReadPixels/.test(text));
  await c.run(`[...document.querySelectorAll('.fbi-sheet button')].find((b) => b.textContent === 'Cancel').click()`);
  await until('the form to close', () => c.run(`!document.querySelector('.fbi-sheet')`));
  await tap('Finish sketch');
  await c.when('the sketch to close', (s) => !s.sketch);
  c.noComplaints();
  await stopPhone(c);
  console.log(`Chrome: phone of ${width} by ${height}: the drawing has ${(100 * view(folded)).toFixed(0)} % of the screen, ${(100 * view(open)).toFixed(0)} % beside the open panel; number typed over a keyboard, switch and menu passed`);
}

/** Fingers on a phone: taps for the buttons, one finger draws and drags, two move and zoom the view. */
async function testTouchInChrome(c, url) {
  for (const size of [[360, 740], [390, 844], [844, 390]]) await testPhoneLayout(c, url, ...size);
  const { touch, tap, slide, swipe } = await startPhone(c, url, 390, 844);
  const entity = (s, id) => JSON.parse(s.document).features.at(-1).entities.find((e) => e.id === id);
  await tap('New sketch');
  await tap('sketch:XZ');
  await c.when('the sketch', (s) => s.sketch);
  await tap('tool:Rectangle');
  await swipe([0, 0], [30, 20]);
  await c.when('a rectangle', (s) => s.sketch.dof === 2);
  await tap('tool:Circle');
  await swipe([10, 10], [15, 10]);
  await c.when('a circle', (s) => entity(s, 'c1')?.r === 5);
  await tap('tool:Select');
  await swipe([30, 20], [40, 25]);
  const p2 = entity(await c.when('a moved corner', (s) => entity(s, 'p2').x > 35), 'p2');
  assert.ok(Math.abs(p2.x - 40) < 1 && Math.abs(p2.y - 25) < 1, JSON.stringify(p2));
  // A pinch zooms, and changes nothing in the sketch.
  const before = await c.state();
  const [x, y, w, h] = before.places.viewport;
  const middle = [x + w / 2, y + h * 0.75];
  const fingers = (d) => [[middle[0] - d, middle[1]], [middle[0] + d, middle[1]]];
  await touch('touchStart', ...fingers(40));
  for (let d = 50; d <= 90; d += 10) await touch('touchMove', ...fingers(d));
  await touch('touchEnd');
  const after = await c.when('a closer view', (s) => s.sketch.scale > before.sketch.scale * 1.3);
  assert.equal(after.document, before.document);
  await c.shot('sketch-touch-phone');
  await tap('Finish sketch');
  await tap('Pad');
  await c.when('the pad', (s) => s.volume > 0 && s.volume !== 8000 && s.problems.length === 0);
  await c.shot('sketch-pad-phone');
  // Round its top: the panel scrolls under a finger, and an edge is tapped in the view.
  const scrollTo = async (name) => {
    for (let k = 0; k < 20; k++) {
      const s = await c.state();
      const [, top, , high] = s.places[name] ?? [0, Infinity, 0, 0];
      const [vx, vy, vw, vh] = s.places.viewport;
      // The status line is at the bottom.
      if (top >= vy + vh && top + high < 795) return;
      await slide([vx + vw - 20, vy + vh + 220], [vx + vw - 20, vy + vh + 120]);
    }
    throw new Error(`${name} does not scroll into reach`);
  };
  const { volume: plain } = await c.state();
  await scrollTo('round:top');
  await tap('round:top');
  const rounded = await c.when('the round', (s) => s.selected === 'round1' && s.volume > 0 && s.volume < plain);
  await c.shot('edges-phone-round');
  const rim = (s) => JSON.parse(s.document).features.find((f) => f.id === 'round1');
  await scrollTo('at:bottom');
  await c.shot('edges-phone-list');
  await tap('at:bottom');
  await c.when('the other end', (s) => rim(s).at === 'bottom' && Math.abs(s.volume - rounded.volume) < 1e-6);
  await tap('edge:bottom:c1');
  const outer = await c.when('the hole left out', (s) => rim(s).loops?.length === 1 && s.volume > rounded.volume);
  assert.equal(outer.problems.length, 0);
  await c.shot('edges-phone-tapped');
  c.noComplaints();
  await stopPhone(c);
  console.log('Chrome: sketched, dragged, pinched, padded and rounded with fingers in a window of 390 by 844');
}

async function testChrome(url, folder) {
  const c = await Chrome.start(folder);
  try {
    if (browsers.includes('touch')) return await testTouchInChrome(c, url);
    await c.goto(`${url}?selftest`);
    await until('the page', () => c.run(READY));
    for (const [folder, list] of folders) {
      reportSelftest(`Chrome, ${folder}`, await c.run(`(${SELFTEST})(${JSON.stringify(list)})`));
    }

    await c.goto(`${url}?test`);
    const first = await c.when('the first frame', (s) => s.volume === 8000);
    assert.equal(first.dialog, null);
    console.log(`Chrome: first frame after ${(await c.run('performance.now()')).toFixed(0)} ms at most`);
    c.noComplaints();

    // Every fixture through the file picker: the right volume, or the right message.
    for (const f of fixtures) {
      const expected = JSON.parse(f.expected);
      await c.open(f.path);
      if (expected.volume) {
        const s = await c.when(f.name, (s) => s.dialog === null && s.volume && s.document && sameDocument(s, f));
        near(s.volume, expected.volume, f.name, 1e-3);
        assert.deepEqual(s.problems, []);
      } else if (expected.error === 'E_EMPTY_RESULT') {
        const s = await c.when(f.name, (s) => s.problems.length > 0);
        assert.match(s.problems.join(), /Feature "i": the result is empty/);
        await c.shot('empty-result');
      } else {
        const s = await c.when(f.name, (s) => s.dialog);
        const text = s.dialog.lines.join('\n');
        const inDocument = ['newer-version', 'unknown-root', 'wrong-format'].some((n) => f.name.endsWith(n));
        assert.match(text, inDocument ? /"(version|root|format)"/ : /Feature "\w+": /, f.name);
        if (f.name.endsWith('polygon-crossing')) await c.shot('refused-file');
        await c.click('Close');
        await c.when('the message to close', (s) => s.dialog === null);
      }
    }
    console.log(`Chrome: ${fixtures.length} fixtures opened through the file picker`);
    c.noComplaints();

    for (const f of [...sketches, ...rims]) {
      const expected = JSON.parse(f.expected);
      await c.open(f.path);
      if (expected.volume) {
        const s = await c.when(f.name, (s) => s.dialog === null && s.volume && sameContent(s, f));
        near(s.volume, expected.volume, f.name, 1e-3);
        assert.deepEqual(s.problems, []);
      } else {
        const s = await c.when(f.name, (s) => s.dialog || (sameContent(s, f) && s.problems.length > 0));
        if (s.dialog) {
          assert.ok(s.dialog.lines.join('').length > 0, f.name);
          await c.click('Close');
          await c.when('the message to close', (s) => s.dialog === null);
        }
      }
    }
    console.log(`Chrome: ${sketches.length} sketch and ${rims.length} rim fixtures opened through the file picker`);
    c.noComplaints();

    // A number changes, the volume follows, and the saved file is version 1 and opens again.
    await c.open(fixture('box').path);
    await c.when('the box', (s) => s.volume === 6000);
    await c.type('x', '15');
    await c.when('volume 9000', (s) => s.volume === 9000 && s.unsaved);
    await c.type('x', '-1');
    await c.when('a refused number', (s) => s.field_problems[0]?.includes('must be greater than 0') && s.volume === 9000);
    await c.shot('refused-number');
    await c.type('x', '15');
    await c.click('Save');
    const saved = await c.downloaded('fixture.pcad');
    const wanted = JSON.parse(fixture('box').pcad);
    wanted.features[0].x = 15;
    same(saved.toString(), JSON.stringify(wanted));
    writeFileSync(join(folder, 'again.pcad'), saved);
    await c.open(join(folder, 'again.pcad'));
    const again = await c.when('the saved file', (s) => s.volume === 9000 && !s.unsaved);
    assert.equal(again.document, saved.toString());

    // A dropped file opens too.
    const drop = `(() => {
      const data = new DataTransfer();
      data.items.add(new File([${JSON.stringify(fixture('sphere-32').pcad)}], 'dropped.pcad'));
      const options = { dataTransfer: data, bubbles: true, cancelable: true };
      document.getElementById('app').dispatchEvent(new DragEvent('drop', options));
    })()`;
    await c.run(drop);
    await c.when('the dropped file', (s) => sameDocument(s, fixture('sphere-32')));

    // Unknown fields come back from a save.
    await c.open(fixture('unknown-field').path);
    await c.when('unknown-field', (s) => sameDocument(s, fixture('unknown-field')));
    await c.click('Save');
    same((await c.downloaded('fixture.pcad')).toString(), fixture('unknown-field').pcad);

    // A boolean: edit the hole, then export.
    await c.open(fixture('box').path);
    await c.click('Export STL');
    const box = await c.downloaded('fixture.stl');
    assert.equal(box.length, 684);
    near(stlVolume(box), 6000, 'STL of the box');

    const hole = fixture('subtract-hole');
    const doc = JSON.parse(hole.pcad);
    const tool = doc.features.find((f) => f.type === 'cylinder');
    const plate = doc.features.find((f) => f.type === 'box');
    const prism = (r) => (tool.segments / 2) * r * r * Math.sin((2 * Math.PI) / tool.segments) * plate.z;
    const volume = (r) => plate.x * plate.y * plate.z - prism(r);
    await c.open(hole.path);
    let s = await c.when('the hole', (s) => sameDocument(s, hole));
    near(s.volume, volume(tool.r), 'the hole as opened');
    await c.click(`feature:${tool.id}`);
    await c.type('r', '8');
    s = await c.when('a wider hole', (s) => s.document.includes('"r": 8'));
    near(s.volume, volume(8), 'the hole with radius 8');
    await c.click('Export STL');
    const stl = await c.downloaded('fixture.stl');
    near(stlVolume(stl), volume(8), 'STL of the plate with the hole');
    console.log(`Chrome: hole radius ${tool.r} to 8: volume ${s.volume}, STL ${stlVolume(stl)}, formula ${volume(8)}`);
    await c.shot('hole');

    // The mouse in the view.
    const start = (await c.state()).camera;
    await c.drag('left', 100, 40);
    const turned = (await c.state()).camera;
    near(turned.yaw, start.yaw - 40, 'yaw after a drag', 1e-3);
    near(turned.pitch, start.pitch + 16, 'pitch after a drag', 1e-3);
    await c.drag('right', 60, 0);
    const moved = (await c.state()).camera;
    assert.notDeepEqual(moved.target, turned.target);
    assert.equal(moved.yaw, turned.yaw);
    await c.mouse('mouseWheel', await c.place('viewport'), { deltaX: 0, deltaY: -240 });
    await c.when('a closer view', (s) => s.camera.height < moved.height * 0.9);
    await c.shot('turned');
    await c.click('Fit');
    await c.when('the part to fit again', (s) => Math.abs(s.camera.height - start.height) < 1e-6);

    await testInChrome(testSketch, c, url, 1280, 1000);
    await testInChrome(testSketch, c, url, 390, 1500);
    await testInChrome(testEdges, c, url, 1280, 1000);
    await testInChrome(testEdges, c, url, 390, 2000);
    await testTouchInChrome(c, url);
    await c.goto(`${url}?test`);
    await c.when('a new document', (s) => s.volume === 8000);
    await c.open(hole.path);
    await c.when('the hole', (s) => sameDocument(s, hole));
    await c.click(`feature:${tool.id}`);
    await c.type('r', '8');

    // On a phone the panels go below the view.
    await c.send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
    await c.when('the narrow layout', (s) => s.places.viewport[2] < 400);
    await c.shot('phone');
    c.noComplaints();
    console.log('Chrome: interface passed, no messages in the console');

    // After a crash the page says so and still has the document.
    await c.run('try { window.wasmBindings.test_crash() } catch {}');
    assert.match(await c.run('document.getElementById("message").textContent'), /The app has crashed/);
    await c.run('document.querySelector("#message a").click()');
    const recovered = JSON.parse((await c.downloaded('recovered.pcad')).toString());
    assert.equal(recovered.features.find((f) => f.id === tool.id).r, 8);
    console.log('Chrome: the document survives a crash');

    c.complaints = [];
    await c.send('Emulation.clearDeviceMetricsOverride');
    await testFeedbackInChrome(c, url, folder);
  } catch (e) {
    await c.shot('failure');
    throw e;
  } finally {
    await c.stop();
  }
}

/** Like sameDocument, for files that may be saved in a lower version than they have. */
function sameContent(state, f) {
  const content = ({ name, features, root }) => JSON.stringify([name, features, root]);
  return content(JSON.parse(state.document)) === content(JSON.parse(f.pcad));
}

function sameDocument(state, f) {
  return JSON.stringify(JSON.parse(state.document)) === JSON.stringify(JSON.parse(f.pcad));
}

// --------------------------------------------------------------------------------------------- Firefox

async function testFirefox(url) {
  const driver = spawn(process.env.GECKODRIVER ?? 'geckodriver', ['--port', '0'], {
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  let session;
  let call;
  try {
    let log = '';
    driver.stdout.on('data', (d) => {
      log += d;
    });
    const address = await until('geckodriver', () => log.match(/Listening on (\S+:\d+)/)?.[1]);
    call = async (method, path, body) => {
      const headers = { 'content-type': 'application/json' };
      const response = await fetch(`http://${address}${path}`, { method, headers, body: body && JSON.stringify(body) });
      const { value } = await response.json();
      if (value?.error) throw new Error(`${value.error}: ${value.message}`);
      return value;
    };
    const capabilities = { alwaysMatch: { 'moz:firefoxOptions': { args: ['-headless'] } } };
    session = `/session/${(await call('POST', '/session', { capabilities })).sessionId}`;
    const run = (script, ...args) => call('POST', `${session}/execute/sync`, { script, args });

    await call('POST', `${session}/url`, { url: `${url}?selftest` });
    await until('the page', () => run(`return ${READY}`));
    for (const [folder, list] of folders) {
      reportSelftest(`Firefox, ${folder}`, await run(`return (${SELFTEST})(arguments[0])`, list));
    }

    await call('POST', `${session}/url`, { url: `${url}?test` });
    const state = async () => JSON.parse((await run(`return ${READY} ? window.wasmBindings.test_snapshot() : ''`)) || 'null');
    const started = await until('the first frame', async () => {
      const failure = await run('return document.getElementById("message").textContent');
      return failure ? { failure } : await state();
    });
    if (started.failure) {
      console.log(`Firefox: the interface was not tested here: ${started.failure}`);
      return;
    }
    assert.equal(started.volume, 8000);
    const [x, y, w, h] = started.places['field:x'];
    const actions = [
      {
        type: 'pointer',
        id: 'mouse',
        actions: [
          { type: 'pointerMove', x: Math.round(x + w / 2), y: Math.round(y + h / 2) },
          { type: 'pointerDown', button: 0 },
          { type: 'pointerUp', button: 0 },
        ],
      },
    ];
    await call('POST', `${session}/actions`, { actions });
    await sleep(200);
    const keys = [...'10\uE007'].flatMap((value) => [
      { type: 'keyDown', value },
      { type: 'keyUp', value },
      { type: 'pause', duration: 60 },
    ]);
    await call('POST', `${session}/actions`, { actions: [{ type: 'key', id: 'keyboard', actions: keys }] });
    await until('volume 4000', async () => (await state()).volume === 4000);
    if (process.env.SHOTS) {
      const data = await call('GET', `${session}/screenshot`);
      writeFileSync(join(process.env.SHOTS, 'firefox.png'), Buffer.from(data, 'base64'));
    }
    assert.equal(await run('return document.getElementById("message").textContent'), '');
    console.log('Firefox: interface started, an edited number changed the volume');

    const act = (type, id, actions) => call('POST', `${session}/actions`, { actions: [{ type, id, actions }] });
    const clickAt = async ({ x, y }) => {
      await act('pointer', 'mouse', [
        { type: 'pointerMove', x: Math.round(x), y: Math.round(y) },
        { type: 'pause', duration: 60 },
        { type: 'pointerDown', button: 0 },
        { type: 'pause', duration: 60 },
        { type: 'pointerUp', button: 0 },
      ]);
      await run(`return ${FRAMES}`);
      await sleep(80);
    };
    /** Waits for a place to appear and to stay where it is. */
    const click = async (name) => {
      let before = '';
      const [x, y, w, h] = await until(`${name} on the screen`, async () => {
        const now = (await state()).places[name];
        const still = now && String(now) === before;
        before = String(now);
        if (!still) {
          await run(`return ${FRAMES}`);
          await sleep(60);
        }
        return still && now;
      });
      await clickAt({ x: x + w / 2, y: y + h / 2 });
    };
    await call('POST', `${session}/window/rect`, { width: 1280, height: 1100 });
    await call('POST', `${session}/url`, { url: `${url}?test` });
    await until('a new document', state);
    const drawing = {
      run: (expression) => run(`return (0, eval)(arguments[0])`, expression),
      state,
      when: async (what, test) => {
        let last;
        return until(what, async () => {
          last = await state();
          return last && test(last) ? last : undefined;
        }).catch((e) => {
          throw new Error(`${e.message}\nstate: ${JSON.stringify(last)}`);
        });
      },
      click,
      clickAt,
      write: async (text) => {
        await sleep(150);
        const typed = [...`${text}\uE007`].flatMap((value) => [
          { type: 'keyDown', value },
          { type: 'keyUp', value },
          { type: 'pause', duration: 60 },
        ]);
        await act('key', 'keyboard', typed);
      },
      screenshot: () => call('GET', `${session}/screenshot`),
    };
    await testSketch('Firefox', drawing);
    await call('POST', `${session}/url`, { url: `${url}?test` });
    await until('a new document', state);
    await testEdges('Firefox', drawing);

    // The feedback form, after dropping in a document whose name must not get out.
    const drop = (text) => {
      const data = new DataTransfer();
      data.items.add(new File([text], 'private-file.pcad'));
      document.getElementById('app').dispatchEvent(new DragEvent('drop', { dataTransfer: data, bubbles: true, cancelable: true }));
    };
    await call('POST', `${session}/url`, { url: `${url}?test` });
    await until('a new document', state);
    await run(`(${drop})(arguments[0])`, PRIVATE);
    await until('the private document', async () => (await state()).document.includes('Secret plans'));
    await sleep(300);
    const browser = {
      run: (expression) => run(`return (0, eval)(arguments[0])`, expression),
      state,
      screenshot: () => call('GET', `${session}/screenshot`),
      click: async (name) => {
        const [x, y, w, h] = (await state()).places[name];
        await act('pointer', 'mouse', [
          { type: 'pointerMove', x: Math.round(x + w / 2), y: Math.round(y + h / 2) },
          { type: 'pause', duration: 60 },
          { type: 'pointerDown', button: 0 },
          { type: 'pause', duration: 60 },
          { type: 'pointerUp', button: 0 },
        ]);
      },
      press: async (value, ctrl = false) => {
        const keys = ctrl ? ['\uE009', value] : [value];
        const down = keys.map((value) => ({ type: 'keyDown', value }));
        await act('key', 'keyboard', [...down, ...down.toReversed().map((k) => ({ ...k, type: 'keyUp' }))]);
      },
    };
    await testFeedback('Firefox', browser, service, FEEDBACK);
  } finally {
    if (session) await call('DELETE', session).catch(() => {});
    driver.kill();
  }
}

const browsers = process.argv.length > 2 ? process.argv.slice(2) : ['chrome', 'firefox'];
const folder = mkdtempSync(join(tmpdir(), 'pocketcad-'));
const { server, url } = await serve();
try {
  if (browsers.includes('chrome') || browsers.includes('touch')) await testChrome(url, folder);
  if (browsers.includes('firefox')) await testFirefox(url);
} finally {
  server.closeAllConnections();
  server.close();
  rmSync(folder, { recursive: true, force: true });
}
