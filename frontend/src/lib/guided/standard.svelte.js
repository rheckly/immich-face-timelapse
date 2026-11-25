/**
 * Standard for a new Face-Timelapse (as Puzzle "Standard für neue Puzzles")
 * and the details of the current one (step 1).
 *
 * GET/PUT /api/standard: `{config: {processing, video}, own, steps,
 * steps_factory, choosable}`. A step with a tick in the details is set by
 * oneself; without one it keeps the values of the standard.
 */
import { FILTERS } from './config.js';

/** Steps one may leave out; the others are always set oneself. */
export const CHOOSABLE = ['period', 'quality', 'format', 'video', 'intro', 'outro'];
/** Steps that are always there (shown greyed out in the choice). */
export const MUST = ['person', 'albums', 'create', 'result'];

export const std = $state({ loaded: false, config: null, own: false, steps: [...CHOOSABLE], stepsFactory: true });

function take(data) {
  std.config = data.config;
  std.own = !!data.own;
  std.steps = Array.isArray(data.steps) ? data.steps : [...CHOOSABLE];
  std.stepsFactory = !!data.steps_factory;
  std.loaded = true;
}

export async function loadStandard() {
  const res = await fetch('/api/standard');
  if (!res.ok) throw res;
  take(await res.json());
}

/** `body`: `{config}` and/or `{steps}`; `null` resets to the factory value. */
export async function saveStandard(body) {
  const res = await fetch('/api/standard', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!res.ok) throw res;
  take(await res.json());
}

const clone = (x) => JSON.parse(JSON.stringify(x));

/**
 * Copy the settings of one step from `from` to `to` (both `{processing,
 * video}`). Global values (versions to keep, workers) and the switch for the
 * video stay as they are in `to`.
 */
export function copyStep(step, from, to) {
  const fp = from.processing;
  const tp = to.processing;
  const fv = from.video;
  const tv = to.video;
  switch (step) {
    case 'period':
      tp.time_interval = clone(fp.time_interval);
      break;
    case 'quality':
      for (const f of FILTERS) tp[f.key] = clone(fp[f.key]);
      tp.use_preview = fp.use_preview;
      break;
    case 'format': {
      const keep = { keep_versions: tp.output.keep_versions, keep_intermediates: tp.output.keep_intermediates };
      tp.output = { ...clone(fp.output), ...keep };
      tp.alignment = clone(fp.alignment);
      tp.timestamp = clone(fp.timestamp);
      break;
    }
    case 'video':
      for (const k of Object.keys(fv)) if (!['intro', 'outro', 'enabled'].includes(k)) tv[k] = clone(fv[k]);
      break;
    case 'intro':
      tv.intro = clone(fv.intro);
      break;
    case 'outro':
      tv.outro = clone(fv.outro);
      break;
  }
}

// ---------- Details of the current timelapse (kept in the browser) ----------
const KEY = 'immich-timelapse-guided-details';

function readDetails() {
  try {
    const d = JSON.parse(localStorage.getItem(KEY) || 'null');
    if (d && typeof d === 'object')
      return {
        name: String(d.name ?? ''),
        forWhom: String(d.forWhom ?? ''),
        note: String(d.note ?? ''),
        steps: Array.isArray(d.steps) ? d.steps.filter((s) => CHOOSABLE.includes(s)) : null,
      };
  } catch {
    // Start empty
  }
  return { name: '', forWhom: '', note: '', steps: null };
}

/** `steps: null` = not chosen yet: the step choice of the standard. */
export const details = $state(readDetails());

export function saveDetails() {
  try {
    localStorage.setItem(KEY, JSON.stringify(details));
  } catch {
    // The details just aren't remembered
  }
}

/** The steps set oneself in the current timelapse. */
export const ownSteps = () => details.steps ?? std.steps;
/** Whether a step is set oneself (always for the steps that are always there). */
export const isOwn = (step) => !CHOOSABLE.includes(step) || ownSteps().includes(step);
