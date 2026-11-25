// Texts of a protocol entry (Protocol panel and the start page).
import { t, has, locale } from './i18n.svelte.js';

/** Who: the name, else the role ("Verwaltung", "Besucher" …). */
export const logWho = (e) => e.who || t('log.role.' + e.role);

/** What, in the current language; an unknown code stays as it is. */
export const logWhat = (e) => (has('log.' + e.what) ? t('log.' + e.what, e.vars ?? {}) : e.what);

/** When, as date and time of the current language. */
export function logWhen(e) {
  const d = new Date(e.when);
  return isNaN(d) ? e.when : d.toLocaleString(locale(), { dateStyle: 'medium', timeStyle: 'short' });
}
