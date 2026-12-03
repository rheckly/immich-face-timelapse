// Umami statistics end to end: app and share pages report only through
// hp-umami.js. Every request to /api/send is caught here and never leaves the
// browser. The server needs UMAMI_URL, UMAMI_WEBSITE_ID, UMAMI_LINKS_ID,
// UMAMI_DOMAINS=localhost, SHARE_PUBLIC_URL=<FT_LINKS>/face-timelapses and an
// output folder "e2e" with e2e.mp4 (see README.md in this folder).
import { test, expect } from '@playwright/test';

const APP = process.env.FT_APP || 'http://localhost:5000';
const APP_ID = process.env.E2E_APP_ID;
const LINKS_ID = process.env.E2E_LINKS_ID;
const FOLDER = 'e2e';

/** Catches every Umami send of the page; returns the list it fills. */
async function catchSends(page) {
  const sent = [];
  await page.route('**/api/send', async (route) => {
    const body = route.request().postDataJSON();
    sent.push(body);
    await route.fulfill({ status: 200, contentType: 'application/json', body: '{"cache":"x"}' });
  });
  return sent;
}

/** Waits until a send matches `pred`, returns its payload. */
async function sentWhere(sent, pred, what) {
  await expect.poll(() => sent.find((s) => pred(s.payload)), { message: what, timeout: 15_000 }).toBeTruthy();
  return sent.find((s) => pred(s.payload)).payload;
}

const pathOf = (url) => new URL(url, 'http://x').pathname + new URL(url, 'http://x').search;

/** What every send must look like, whatever it reports. */
function checkCommon(p, websiteId, secrets = []) {
  expect(p.website).toBe(websiteId);
  expect(p.tag).toBe('face-timelapse');
  expect(p.title).toBe('');
  expect(pathOf(p.url)).toMatch(/^\/(app\/[a-z0-9-]{0,30}|link\/(hinweis)?)$/);
  const text = JSON.stringify(p);
  for (const s of secrets) expect(text).not.toContain(s);
}

test.beforeAll(() => {
  expect(APP_ID, 'E2E_APP_ID').toBeTruthy();
  expect(LINKS_ID, 'E2E_LINKS_ID').toBeTruthy();
});

test('app: areas and the events Erstellt, Gespeichert and Geteilt', async ({ page, request }) => {
  const sent = await catchSends(page);
  // Show the seeded timelapse as the result (as after a reload)
  await page.addInitScript((folder) => {
    localStorage.setItem('immich-timelapse-guided-result', JSON.stringify({ folder, base: null }));
  }, FOLDER);
  // A job that runs and finishes, so the app reports "Erstellt"
  let ws;
  await page.routeWebSocket(/\/ws/, (socket) => {
    ws = socket;
  });
  // No Immich in the test: the app sees a connected server (lists stay empty)
  await page.route('**/api/connection', (route) =>
    route.fulfill({ json: { connected: true, version: 'v1.0.0' } })
  );

  await page.goto(APP + '/');
  const start = await sentWhere(sent, (p) => !p.name && pathOf(p.url) === '/app/start', 'pageview /app/start');
  checkCommon(start, APP_ID);
  // The building block comes from our own server, before the tracker
  const order = await page.evaluate(() =>
    [...document.querySelectorAll('head script[src]')].map((s) => [s.getAttribute('src'), { ...s.dataset }])
  );
  const block = order.findIndex(([src]) => src === '/hp-umami.js');
  const tracker = order.findIndex(([, d]) => d.websiteId);
  expect(block).toBeGreaterThanOrEqual(0);
  expect(tracker).toBeGreaterThan(block);
  expect(order[tracker][1]).toMatchObject({
    websiteId: APP_ID,
    tag: 'face-timelapse',
    beforeSend: 'hpSend',
    excludeSearch: 'true',
    domains: 'localhost',
  });

  // Area change: "Über"
  await page.getByRole('button', { name: 'Über öffnen' }).first().click();
  await sentWhere(sent, (p) => !p.name && pathOf(p.url) === '/app/about', 'pageview /app/about');

  // Erstellt: running → completed over the (mocked) WebSocket
  await expect.poll(() => !!ws).toBe(true);
  ws.send(JSON.stringify({ status: 'running', progress: 50, current_step: 'x' }));
  ws.send(JSON.stringify({ status: 'completed', progress: 100, current_step: 'x', output_folder: FOLDER }));
  const made = await sentWhere(sent, (p) => p.name === 'Erstellt', 'event Erstellt');
  checkCommon(made, APP_ID);
  expect(made.data).toEqual({ quelle: 'app' });

  // Result: video download = Gespeichert
  await page.getByRole('button', { name: /Ergebnis öffnen/ }).first().click();
  await sentWhere(sent, (p) => !p.name && pathOf(p.url) === '/app/result', 'pageview /app/result');
  const dl = page.waitForEvent('download');
  await page.getByRole('link', { name: 'Video herunterladen' }).click();
  await (await dl).cancel();
  const saved = await sentWhere(sent, (p) => p.name === 'Gespeichert', 'event Gespeichert');
  expect(saved.data).toEqual({ quelle: 'app' });

  // Share: a new link = Geteilt link, the QR download = Geteilt qr
  await page.getByRole('button', { name: 'Teilen' }).first().click();
  await page.getByRole('button', { name: 'Link erstellen und kopieren' }).click();
  const link = await sentWhere(sent, (p) => p.name === 'Geteilt' && p.data?.art === 'link', 'event Geteilt link');
  expect(link.data).toEqual({ quelle: 'app', art: 'link' });
  const qr = page.waitForEvent('download');
  await page.getByRole('button', { name: 'QR-Code herunterladen' }).first().click();
  await qr;
  const shared = await sentWhere(sent, (p) => p.name === 'Geteilt' && p.data?.art === 'qr', 'event Geteilt qr');
  expect(shared.data).toEqual({ quelle: 'app', art: 'qr' });

  // No token of any link in what was sent
  const tokens = (await (await request.get(APP + '/api/shares')).json()).shares.map((s) => s.token);
  expect(tokens.length).toBeGreaterThan(0);
  for (const s of sent) checkCommon(s.payload, APP_ID, tokens);
  // Nothing else than the areas and the three events
  expect(new Set(sent.map((s) => s.payload.name).filter(Boolean))).toEqual(new Set(['Erstellt', 'Gespeichert', 'Geteilt']));
});

test('link page: /link/ without referrer, Like and Gespeichert', async ({ page, request }) => {
  const list = (await (await request.get(APP + '/api/shares')).json()).shares;
  const share = list.find((s) => s.folder === FOLDER && !s.expired);
  expect(share, 'a link from the first test').toBeTruthy();
  // Allow the video download, so the page has the button
  expect((await request.patch(`${APP}/api/shares/${share.token}`, { data: { download: true } })).ok()).toBe(true);

  const sent = await catchSends(page);
  await page.goto(share.url, { referer: 'https://somewhere.example/with/a/path' });
  const view = await sentWhere(sent, (p) => !p.name, 'pageview /link/');
  expect(pathOf(view.url)).toBe('/link/');
  expect(view.referrer).toBe('');
  checkCommon(view, LINKS_ID, [share.token]);
  // Same origin building block under the links prefix
  const blockSrc = await page.locator('script[data-brand]').getAttribute('src');
  expect(blockSrc).toBe(new URL(share.url).pathname.split('/').slice(0, 2).join('/') + '/hp-umami.js');

  await page.locator('#like').click();
  const like = await sentWhere(sent, (p) => p.name === 'Like', 'event Like');
  expect(like.data).toBeUndefined();
  // Switching it off again reports nothing
  await page.locator('#like').click();
  await page.waitForTimeout(500);
  expect(sent.filter((s) => s.payload.name === 'Like')).toHaveLength(1);

  const dl = page.waitForEvent('download');
  await page.locator('#bar a[download]').first().click();
  await (await dl).cancel();
  const saved = await sentWhere(sent, (p) => p.name === 'Gespeichert', 'event Gespeichert');
  expect(saved.data).toBeUndefined();
  for (const s of sent) {
    checkCommon(s.payload, LINKS_ID, [share.token]);
    expect(s.payload.referrer).toBe('');
  }
});

test('hint page: /link/hinweis with the reason', async ({ page }) => {
  const sent = await catchSends(page);
  const links = new URL(process.env.FT_LINKS || 'http://localhost:5001');
  const bad = 'abcdefghijklmnopqrstuvwx'; // a code that does not exist
  await page.goto(`${links.origin}/face-timelapses/${bad}/`);
  const view = await sentWhere(sent, (p) => !p.name, 'pageview /link/hinweis');
  expect(pathOf(view.url)).toBe('/link/hinweis');
  const hint = await sentWhere(sent, (p) => p.name === 'Hinweis', 'event Hinweis');
  expect(hint.data).toEqual({ grund: 'ungueltig' });
  for (const s of sent) checkCommon(s.payload, LINKS_ID, [bad]);

  // Base address without a code: grund "basis"
  sent.length = 0;
  await page.goto(`${links.origin}/face-timelapses/`);
  const base = await sentWhere(sent, (p) => p.name === 'Hinweis', 'event Hinweis basis');
  expect(base.data).toEqual({ grund: 'basis' });
});

test('other hosts are not counted (data-domains)', async ({ page }) => {
  const sent = await catchSends(page);
  // 127.0.0.1 is the same server, but not in UMAMI_DOMAINS
  await page.goto(APP.replace('localhost', '127.0.0.1') + '/');
  await expect(page.locator('script[data-website-id]')).toHaveCount(1);
  await page.waitForTimeout(2_000);
  expect(sent).toHaveLength(0);
});
