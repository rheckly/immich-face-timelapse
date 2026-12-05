// English for the texts the server puts into the Jobs box (hp-jobs.js leaves
// server texts as they are). The server writes German, also into the day
// files of the run log, so the page translates them when it fetches.
// Titles of works stay as they are; unknown texts too.

const RULES = [
  [/^Timelapse und Video, von Hand gestartet$/, 'Timelapse and video, started by hand'],
  [/^(.+): (\d+) Fotos bereit zum Auswählen$/, '$1: $2 photos ready to choose'],
  [/^(Video|Timelapse) (.+): (\d+) Fotos, Video (\S+) s$/, '$1 $2: $3 photos, video $4 s'],
  [/^(Video|Timelapse) (.+): (\d+) Fotos$/, '$1 $2: $3 photos'],
  [/^(Video|Timelapse) (.+): abgebrochen$/, '$1 $2: cancelled'],
  [/^(Video|Timelapse) (.+): Fehler$/, '$1 $2: error'],
  [/^Werk: /, 'Work: '],
  [/^Gestartet von: /, 'Started by: '],
  [/^Fotos: (\d+) behalten, (\d+) übersprungen$/, 'Photos: $1 kept, $2 skipped'],
  [/^Alben: /, 'Albums: '],
  [/^Bilder im Video: /, 'Frames in the video: '],
  [/^Video erstellt in (\S+) s$/, 'Video made in $1 s'],
  [/^day und since nicht zusammen$/, 'day and since not together'],
  [/^day und n nicht zusammen$/, 'day and n not together'],
  [/^since: Zeitpunkt im ISO-Format$/, 'since: a point in time in ISO format'],
  [/^n: ganze Zahl von (\d+) bis (\d+)$/, 'n: whole number from $1 to $2'],
  [/^day: Datum JJJJ-MM-TT$/, 'day: date YYYY-MM-DD'],
];

/** One server text in English; others unchanged. */
export function jobText(s) {
  if (typeof s !== 'string') return s;
  for (const [re, to] of RULES) if (re.test(s)) return s.replace(re, to);
  return s;
}

const FIELDS = ['desc', 'summary'];
const LISTS = ['errors', 'details'];

function run(r) {
  if (!r || typeof r !== 'object') return r;
  const o = { ...r };
  for (const f of FIELDS) if (f in o) o[f] = jobText(o[f]);
  for (const f of LISTS) if (Array.isArray(o[f])) o[f] = o[f].map(jobText);
  return o;
}

/** A Jobs answer ({jobs}, {runs} or {days}) with English server texts. */
export function jobsEnglish(body) {
  if (!body || typeof body !== 'object') return body;
  const o = { ...body };
  if (Array.isArray(o.jobs)) o.jobs = o.jobs.map((j) => ({ ...run(j), last: run(j.last) }));
  if (Array.isArray(o.runs)) o.runs = o.runs.map(run);
  if (typeof o.error === 'string') o.error = jobText(o.error);
  return o;
}

/** fetch for hpJobs.create: like its own (cookie, JSON, error text), English when `lang()` is 'en'. */
export function jobsFetch(lang) {
  return async (url, opts = {}) => {
    const r = await fetch(url, {
      method: opts.method || 'GET',
      credentials: 'same-origin',
      headers: opts.body ? { 'Content-Type': 'application/json' } : {},
      body: opts.body,
    });
    const text = await r.text();
    let b = null;
    try {
      b = text ? JSON.parse(text) : null;
    } catch {
      b = null;
    }
    if (lang() === 'en') b = jobsEnglish(b);
    if (!r.ok) throw new Error((b && (b.error || b.message)) || 'HTTP ' + r.status);
    return b;
  };
}
