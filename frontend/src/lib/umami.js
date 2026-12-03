// Optional Umami statistics of the app, through the shared building block
// hp-umami.js (served by our server, same origin). On only when the server
// has UMAMI_URL and UMAMI_WEBSITE_ID (GET /api/analytics).
//
// Paths are fixed: /app/<area> (pane key, "start" without a pane,
// "klassisch" for the classic view). Events: only those the building block
// allows. Nothing here talks to Umami directly; until the tracker has loaded,
// calls wait in a small queue.

let area = 'start';
let ready = false;
let pending = [];

/** `/app/<area>`, with only the characters the building block accepts. */
export function areaPath(name) {
  const clean = String(name ?? '')
    .toLowerCase()
    .replace(/[^a-z0-9-]/g, '-')
    .slice(0, 30);
  return `/app/${clean || 'start'}`;
}

function hp(win) {
  return win.hp && typeof win.hp.page === 'function' ? win.hp : null;
}

/**
 * Loads hp-umami.js and then the tracker. `u` is the answer of
 * /api/analytics ({ script, website_id, tag, domains? }) or null.
 * Returns true when statistics are on.
 */
export function installUmami(u, win = window) {
  if (!u?.script || !u?.website_id) return false;
  const doc = win.document;
  const block = doc.createElement('script');
  block.src = '/hp-umami.js';
  block.dataset.brand = u.tag || 'face-timelapse';
  block.dataset.path = areaPath(area);
  block.onload = () => {
    const s = doc.createElement('script');
    s.defer = true;
    s.src = u.script;
    s.dataset.websiteId = u.website_id;
    s.dataset.tag = u.tag || 'face-timelapse';
    s.dataset.beforeSend = 'hpSend';
    s.dataset.excludeSearch = 'true';
    if (u.domains) s.dataset.domains = u.domains;
    s.onload = () => {
      ready = true;
      const h = hp(win);
      if (!h) return;
      // The area may have changed meanwhile (the same one twice is dropped)
      h.page(areaPath(area));
      for (const [name, data] of pending.splice(0)) h.track(name, data);
    };
    doc.head.appendChild(s);
  };
  doc.head.appendChild(block);
  return true;
}

/** Reports a change of area (pane), e.g. hpPage('shares'). */
export function hpPage(name, win = globalThis.window) {
  area = name || 'start';
  const h = ready && win ? hp(win) : null;
  if (h) h.page(areaPath(area));
}

/** Reports one event, e.g. hpTrack('Geteilt', { quelle: 'app', art: 'link' }). */
export function hpTrack(name, data, win = globalThis.window) {
  const h = ready && win ? hp(win) : null;
  if (h) h.track(name, data);
  else if (pending.length < 20) pending.push([name, data]);
}

/** For tests only: back to the start state. */
export function _reset() {
  area = 'start';
  ready = false;
  pending = [];
}
