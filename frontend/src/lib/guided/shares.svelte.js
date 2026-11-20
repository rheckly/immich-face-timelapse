/**
 * Shared links (see src/web/shares.rs): one list for the result panel,
 * the share panel and the settings.
 */
import { API } from '../constants.js';
import { i18n } from './i18n.svelte.js';

export const shares = $state({ loaded: false, error: '', public_url: '', default_url: '', own_url: false, share_port: 5001, list: [] });

async function call(url, method = 'GET', body) {
  const res = await fetch(url, {
    method,
    headers: body ? { 'Content-Type': 'application/json' } : undefined,
    body: body ? JSON.stringify(body) : undefined,
  });
  if (!res.ok) throw new Error((await res.text()) || res.statusText);
  return res.status === 204 ? null : res.json();
}

export async function loadShares() {
  try {
    const data = await call(API.shares);
    shares.public_url = data.public_url;
    shares.default_url = data.default_url ?? '';
    shares.own_url = !!data.own_url;
    shares.share_port = data.share_port;
    shares.list = data.shares;
    shares.error = '';
  } catch (e) {
    shares.error = e.message;
  }
  shares.loaded = true;
}

const isExpired = (s) => !!s.expires_at && new Date(s.expires_at).getTime() <= Date.now();

/** Active links of one video (expired ones are only in the overview). */
export const sharesOf = (folder) =>
  shares.list.filter((s) => s.folder === folder && !isExpired(s)).sort((a, b) => b.created_at.localeCompare(a.created_at));

/** `validity`: from validityBody(), `{ days }` or `{ until }`. */
export async function createShare(folder, title, validity, download = false, photos = false, password = '', metadata = true) {
  const s = await call(API.shares, 'POST', { folder, title, ...validity, download, photos, metadata, ...(password ? { password } : {}) });
  shares.list = [...shares.list, s];
  return s;
}

export async function updateShare(token, title, validity) {
  const s = await call(`${API.shares}/${token}`, 'PATCH', { title, ...validity });
  shares.list = shares.list.map((x) => (x.token === token ? s : x));
}

/** Longest title of a link (as TITLE_MAX in src/web/shares.rs). */
export const TITLE_MAX = 120;

/** Change the title of a link; validity and downloads stay. */
export async function setShareTitle(token, title) {
  const s = await call(`${API.shares}/${token}`, 'PATCH', { title });
  shares.list = shares.list.map((x) => (x.token === token ? s : x));
}

/** Allow or stop a download on a link (`{ download }` or `{ photos }`); validity stays. */
export async function setShareDownload(token, change) {
  const s = await call(`${API.shares}/${token}`, 'PATCH', change);
  shares.list = shares.list.map((x) => (x.token === token ? s : x));
}

/** Switch "Aktiv" (design decision 48): off keeps the address, the page says "Link nicht aktiv". */
export const setShareActive = (token, active) => setShareDownload(token, { active });

/** Password limits (as MIN_PASSWORD/MAX_PASSWORD in src/web/shares.rs, design decision 49). */
export const PASSWORD_MIN = 4;
export const PASSWORD_MAX = 200;
export const passwordOk = (p) => [...p].length >= PASSWORD_MIN && [...p].length <= PASSWORD_MAX;

/** Set (text) or remove (`null`) the password of a link; it is stored only as a hash. */
export const setSharePassword = (token, password) => setShareDownload(token, { password });

/** "nicht aktiv · " before the validity of a switched-off link, else ''. */
export const offPrefix = (s, t) => (s.active === false ? t('share.offPrefix') : '');

export async function revokeShare(token) {
  await call(`${API.shares}/${token}`, 'DELETE');
  shares.list = shares.list.filter((x) => x.token !== token);
}

/** Deletes all expired links; returns how many. */
export async function deleteExpiredShares() {
  const data = await call(`${API.shares}/expired`, 'DELETE');
  shares.list = shares.list.filter((x) => !isExpired(x));
  return data.removed;
}

export async function setPublicUrl(url) {
  const data = await call(`${API.shares}/settings`, 'PUT', { public_url: url });
  shares.public_url = data.public_url;
  await loadShares(); // links get their new address
}

/**
 * Choices of "Link gültig", the same in all brands (design decision 38): days
 * from today (0 = today, 1 = tomorrow), 'null' = unlimited, 'date' = until a
 * chosen day. Every link ends at 23:59:59 local time of the server.
 */
export const VALIDITY = ['0', '1', '7', '30', '60', '90', '365', 'null', 'date'];
export const VALIDITY_DEFAULT = '7';

export function validityLabel(choice, t) {
  if (choice === '0') return t('valid.today');
  if (choice === '1') return t('valid.tomorrow');
  if (choice === '365') return t('valid.year');
  if (choice === 'null') return t('valid.unlimited');
  if (choice === 'date') return t('valid.date');
  return t('valid.days', { n: Number(choice) });
}

/** Today as YYYY-MM-DD in the browser (earliest day for "bis Datum…"). */
export function todayIso() {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

/** Body fields for a choice; `null` while "bis Datum…" has no day yet. */
export function validityBody(choice, date) {
  if (choice === 'date') return date ? { until: date } : null;
  return { days: choice === 'null' ? null : Number(choice) };
}

const isoDay = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/** Not valid yet: its start day ("Gültig ab", design decision 39) has not come. */
export const isPending = (s) => !!s.valid_from && new Date(s.valid_from).getTime() > Date.now();

/** Start day of a link as YYYY-MM-DD (today if it is valid already). */
export const fromDay = (s) => (isPending(s) ? isoDay(new Date(s.valid_from)) : todayIso());

/** Last valid day of a choice as YYYY-MM-DD; `null` = unlimited. Counts from today. */
export function endDay(choice, date) {
  if (choice === 'date') return date || null;
  if (choice === 'null') return null;
  const d = new Date();
  d.setDate(d.getDate() + Number(choice));
  return isoDay(d);
}

/** Last valid day of an existing link; `null` = unlimited. */
export const linkEndDay = (s) => (s.expires_at ? isoDay(new Date(s.expires_at)) : null);

/** A link must not end before it starts (days as YYYY-MM-DD). */
export const spanOk = (from, end) => !from || !end || end >= from;

/** "ab 24.12.2026 · " for a link that is not valid yet, else ''. */
export const pendingPrefix = (s, t) => (isPending(s) ? `${t('valid.fromStatus', { date: formatDate(s.valid_from) })} · ` : '');

export function formatDate(iso) {
  return new Date(iso).toLocaleDateString(i18n.lang === 'de' ? 'de-CH' : 'en-GB', { day: '2-digit', month: '2-digit', year: 'numeric' });
}

export async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const el = document.createElement('textarea');
    el.value = text;
    document.body.appendChild(el);
    el.select();
    const ok = document.execCommand('copy');
    el.remove();
    return ok;
  }
}
