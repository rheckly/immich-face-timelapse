/**
 * Statistics (brief of 25.11.2026, template Smart Albums 1.0.134/1.0.135):
 * the links, works and storage of GET /api/stats, loaded once at the start
 * for the box and again when the panel opens.
 *
 * Days are Zurich calendar days as "YYYY-MM-DD" strings. "Today" comes from
 * the server, and all date arithmetic uses UTC getters at noon, so the
 * browser's time zone never shifts a day (no toISOString().slice(0, 10)).
 */
import { locale, fmt } from './i18n.svelte.js';

export { fmt };

export const stats = $state({ data: null, error: false, loading: false });

/** Days of a list [{date, <field>}] as an object date -> number. */
function dayMap(list, field) {
  const m = {};
  for (const d of list || []) m[d.date] = (m[d.date] || 0) + (d[field] || 0);
  return m;
}

/** Zurich calendar day of an ISO time. */
export function zurichDay(iso) {
  return new Date(iso).toLocaleDateString('en-CA', { timeZone: 'Europe/Zurich' });
}

function prepare(r) {
  const now = Date.now();
  return {
    today: r.today,
    keep: r.keep || 365,
    storage: r.storage || null,
    works: (r.works || []).map((w) => ({ ...w, day: zurichDay(w.created) })),
    links: (r.shares || []).map((s) => ({
      id: s.id,
      title: s.title || s.item || '',
      person: s.person || '',
      work: s.work,
      video: !!s.video,
      views: s.views || 0,
      likes: s.likes || 0,
      // Switched on and not expired
      active: s.active !== false && !(s.expires && Date.parse(s.expires) <= now),
      pw: !!s.protected,
      exp: !!s.expires,
      dl: s.downloads != null,
      viewDays: dayMap(s.viewDays, 'views'),
      likeDays: dayMap(s.likeDays, 'likes'),
      downloadDays: s.downloadDays ? dayMap(s.downloadDays, 'downloads') : null,
    })),
  };
}

export async function loadStats() {
  stats.loading = true;
  try {
    const res = await fetch('/api/stats', { cache: 'no-store' });
    if (!res.ok) throw new Error(String(res.status));
    stats.data = prepare(await res.json());
    stats.error = false;
  } catch {
    stats.error = true;
  } finally {
    stats.loading = false;
  }
  return stats.data;
}

// ----- Days -----

const noon = (d) => new Date(d + 'T12:00:00Z');
export const ymd = (x) =>
  `${x.getUTCFullYear()}-${String(x.getUTCMonth() + 1).padStart(2, '0')}-${String(x.getUTCDate()).padStart(2, '0')}`;
export function addDays(d, n) {
  const x = noon(d);
  x.setUTCDate(x.getUTCDate() + n);
  return ymd(x);
}
export const diffDays = (a, b) => Math.round((noon(b) - noon(a)) / 864e5);
/** Sum of a day map from a to b (both included). */
export function sumDays(m, a, b) {
  let s = 0;
  for (const d in m || {}) if (d >= a && d <= b) s += m[d];
  return s;
}
/** Monday = 0 … Sunday = 6. */
export const weekday = (d) => (noon(d).getUTCDay() + 6) % 7;

// ----- Numbers -----

export function fmtBytes(n) {
  const l = locale();
  if (n >= 1024 ** 3) return (n / 1024 ** 3).toLocaleString(l, { maximumFractionDigits: 1 }) + ' GB';
  if (n >= 1024 ** 2) return Math.round(n / 1024 ** 2).toLocaleString(l) + ' MB';
  return Math.max(0, Math.round(n / 1024)).toLocaleString(l) + ' KB';
}
/** "Mi., 25. Nov. 2026" */
export const longDay = (d) =>
  noon(d).toLocaleDateString(locale(), { weekday: 'short', day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' });

/** Views and likes of the last 30 days, for the box. */
export function last30(data) {
  if (!data) return null;
  const a = addDays(data.today, -29);
  let views = 0;
  let likes = 0;
  for (const l of data.links) {
    views += sumDays(l.viewDays, a, data.today);
    likes += sumDays(l.likeDays, a, data.today);
  }
  return { views, likes };
}
