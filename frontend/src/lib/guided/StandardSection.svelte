<script>
  // Settings > Standard for a new Face-Timelapse (as Puzzle "Standard für neue
  // Puzzles"): the values a new timelapse starts with, the steps one sets
  // oneself, take the current timelapse over or go back to the factory.
  import { t } from './i18n.svelte.js';
  import { CHOOSABLE, MUST, saveStandard, std } from './standard.svelte.js';

  let {
    stepLabel, // (step) => label of the step
    stepSum, // (step, fromStandard) => short summary of its settings
    current, // () => {processing, video} of the current timelapse
  } = $props();

  let msg = $state('');
  let busy = $state(false);
  const ROWS = ['person', 'albums', ...CHOOSABLE, 'create', 'result'];

  async function run(body, done) {
    busy = true;
    msg = '';
    try {
      await saveStandard(body);
      msg = t(done);
    } catch {
      msg = t('set.defFail');
    } finally {
      busy = false;
    }
  }
  function toggle(step, on) {
    const list = new Set(std.steps);
    on ? list.add(step) : list.delete(step);
    run({ steps: CHOOSABLE.filter((s) => list.has(s)) }, 'det.stepsDefDone');
  }
  function fromCurrent() {
    if (confirm(t('set.defFromCurAsk'))) run({ config: current() }, 'set.defFromCurDone');
  }
  function reset() {
    if (confirm(t('set.defResetAsk'))) run({ config: null, steps: null }, 'set.defResetDone');
  }
</script>

<h3 class="paneSection" style="margin-top:0">{t('set.defHead')}</h3>
<p class="muted">{t('set.defIntro')}</p>
{#if !std.loaded}
  <p class="muted">{t('common.loading')}</p>
{:else}
  <dl class="stdFacts">
    {#each CHOOSABLE as step (step)}
      <dt>{stepLabel(step)}</dt>
      <dd>{stepSum(step, true)}</dd>
    {/each}
  </dl>
  <p class="lbl">{t('set.defSteps')}</p>
  <div class="stepPick">
    {#each ROWS as step (step)}
      {@const must = MUST.includes(step)}
      <label class="check" class:must>
        <input type="checkbox" checked={must || std.steps.includes(step)} disabled={must || busy} onchange={(e) => toggle(step, e.currentTarget.checked)} />
        <span>
          {stepLabel(step)}
          <small>{must ? t('det.stepMust') : t('det.stdIs', { value: stepSum(step, true) })}</small>
        </span>
      </label>
    {/each}
  </div>
  <p class="muted small">{std.own ? t('set.defOwn') : t('set.defFactory')}</p>
  <div class="btnRow">
    <button type="button" disabled={busy} onclick={fromCurrent}>{t('set.defFromCur')}</button>
    <button type="button" disabled={busy || (!std.own && std.stepsFactory)} onclick={reset}>{t('set.defReset')}</button>
  </div>
  {#if msg}<p class="muted small" role="status">{msg}</p>{/if}
{/if}
