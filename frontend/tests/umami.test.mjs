// node --test frontend/tests  (no browser: a tiny fake document)
import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
import vm from 'node:vm';
import { installUmami, hpPage, hpTrack, areaPath, _reset } from '../src/lib/umami.js';

const here = dirname(fileURLToPath(import.meta.url));
const BLOCK = readFileSync(join(here, '..', '..', 'src', 'web', 'hp-umami.js'), 'utf8');

// A window with head.appendChild; scripts load when `load()` is called.
function fakeWindow() {
  const added = [];
  const win = { listeners: {}, addEventListener(t, f) { (win.listeners[t] ||= []).push(f); } };
  win.document = {
    createElement: () => ({ dataset: {} }),
    head: { appendChild: (s) => added.push(s) },
  };
  win.added = added;
  // Runs the building block as the browser would (currentScript = its tag)
  win.runBlock = (tag) => {
    win.document.currentScript = tag;
    vm.runInNewContext(BLOCK, { window: win, globalThis: win });
    win.document.currentScript = null;
  };
  // The Umami tracker: records track calls and passes them through hpSend
  win.sent = [];
  win.runTracker = () => {
    win.umami = {
      track(name, data) {
        const payload = name === undefined
          ? { url: 'https://app.example.com/x?y=1', title: 'Secret', referrer: 'r' }
          : { url: 'https://app.example.com/x', name, data, title: 'T' };
        const out = win.hpSend('event', payload);
        if (out) win.sent.push(JSON.parse(JSON.stringify(out)));
      },
    };
  };
  return win;
}

const U = { script: 'https://umami.example.com/hp.js', website_id: 'abc-123', tag: 'face-timelapse', domains: 'app.example.com' };

beforeEach(() => _reset());

test('areaPath keeps the building block paths', () => {
  assert.equal(areaPath('shares'), '/app/shares');
  assert.equal(areaPath(null), '/app/start');
  assert.equal(areaPath('Ä b/c'), '/app/--b-c');
  assert.equal(areaPath('x'.repeat(40)).length, '/app/'.length + 30);
});

test('off without script or id', () => {
  const win = fakeWindow();
  assert.equal(installUmami(null, win), false);
  assert.equal(installUmami({ script: U.script }, win), false);
  assert.equal(win.added.length, 0);
});

test('loads the building block first, then the tracker with its attributes', () => {
  const win = fakeWindow();
  hpPage('albums', win);
  assert.equal(installUmami(U, win), true);
  assert.equal(win.added.length, 1);
  const [block] = win.added;
  assert.equal(block.src, '/hp-umami.js');
  assert.deepEqual({ ...block.dataset }, { brand: 'face-timelapse', path: '/app/albums' });
  block.onload();
  const tracker = win.added[1];
  assert.equal(tracker.src, U.script);
  assert.deepEqual({ ...tracker.dataset }, {
    websiteId: 'abc-123', tag: 'face-timelapse', beforeSend: 'hpSend', excludeSearch: 'true', domains: 'app.example.com',
  });
  const plain = fakeWindow();
  installUmami({ ...U, domains: undefined }, plain);
  plain.added[0].onload();
  assert.equal('domains' in plain.added[1].dataset, false);
});

test('events wait for the tracker, then go through hpSend', () => {
  const win = fakeWindow();
  installUmami(U, win);
  const [block] = win.added;
  win.runBlock(block);
  block.onload();
  hpPage('shares', win);
  hpTrack('Geteilt', { quelle: 'app', art: 'link' }, win);
  assert.equal(win.sent.length, 0); // nothing before the tracker
  win.runTracker();
  win.added[1].onload();
  assert.deepEqual(win.sent, [
    { url: 'https://app.example.com/app/shares', title: '', tag: 'face-timelapse', referrer: 'r' },
    { url: 'https://app.example.com/app/shares', name: 'Geteilt', data: { quelle: 'app', art: 'link' }, title: '', tag: 'face-timelapse' },
  ]);
  // Afterwards directly; the same area twice in a row counts once
  hpPage('shares', win);
  hpPage('result', win);
  hpTrack('Erstellt', { quelle: 'app' }, win);
  hpTrack('Gespeichert', { quelle: 'app' }, win);
  hpTrack('Geteilt', { quelle: 'app', art: 'qr' }, win);
  hpTrack('Unbekannt', {}, win); // dropped by the building block
  assert.deepEqual(win.sent.slice(2).map((p) => [p.url, p.name, p.data]), [
    ['https://app.example.com/app/result', undefined, undefined],
    ['https://app.example.com/app/result', 'Erstellt', { quelle: 'app' }],
    ['https://app.example.com/app/result', 'Gespeichert', { quelle: 'app' }],
    ['https://app.example.com/app/result', 'Geteilt', { quelle: 'app', art: 'qr' }],
  ]);
});

test('without statistics nothing breaks', () => {
  hpPage('details', {});
  hpTrack('Erstellt', { quelle: 'app' }, {});
  hpPage('details', undefined);
});
