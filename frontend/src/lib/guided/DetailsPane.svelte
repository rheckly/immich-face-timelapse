<script>
  // Step 1 "Face-Timelapse Details" (as Puzzle P27): name, for whom, internal
  // note and which steps one sets oneself. A step without a tick keeps the
  // values of the standard (Settings > Standard for a new Face-Timelapse).
  import { t } from './i18n.svelte.js';
  import { CHOOSABLE, MUST, details, ownSteps, saveDetails, saveStandard, std } from './standard.svelte.js';

  let {
    stepLabel, // (step) => label of the step
    stepSum, // (step, fromStandard) => short summary of its settings
    onstep, // (step, on) => a step was ticked or unticked
    disabled = false,
  } = $props();

  let msg = $state('');
  // Order of the process: details, person, albums, period … create, result
  const ROWS = ['person', 'albums', ...CHOOSABLE, 'create', 'result'];

  function toggle(step, on) {
    const list = new Set(ownSteps());
    on ? list.add(step) : list.delete(step);
    details.steps = CHOOSABLE.filter((s) => list.has(s));
    saveDetails();
    onstep?.(step, on);
    msg = '';
  }
  async function stepsAsDefault() {
    try {
      await saveStandard({ steps: ownSteps() });
      msg = t('det.stepsDefDone');
    } catch {
      msg = t('det.stepsDefFail');
    }
  }
</script>

<label for="g-det-name" style="margin-top:0">{t('det.name')}</label>
<input id="g-det-name" type="text" maxlength="120" autocomplete="off" bind:value={details.name} oninput={saveDetails} {disabled} />

<label for="g-det-for">{t('det.forWhom')}</label>
<input id="g-det-for" type="text" maxlength="120" autocomplete="off" placeholder={t('det.forWhomPh')} bind:value={details.forWhom} oninput={saveDetails} {disabled} />
<p class="muted small">{t('det.forWhomNote')}</p>

<label for="g-det-note">{t('det.note')}</label>
<textarea id="g-det-note" rows="2" maxlength="2000" bind:value={details.note} oninput={saveDetails} {disabled}></textarea>
<p class="muted small">{t('det.noteNote')}</p>

<h3 class="paneSection">{t('det.stepsHead')}</h3>
<p class="muted small">{t('det.stepsNote')}</p>
<div class="stepPick">
  {#each ROWS as step (step)}
    {@const must = MUST.includes(step)}
    {@const own = must || ownSteps().includes(step)}
    <label class="check" class:must>
      <input type="checkbox" checked={own} disabled={must || disabled} onchange={(e) => toggle(step, e.currentTarget.checked)} />
      <span>
        {stepLabel(step)}
        <small>{must ? t('det.stepMust') : own ? stepSum(step, false) : t('det.stdIs', { value: stepSum(step, true) })}</small>
      </span>
    </label>
  {/each}
</div>
<div class="btnRow">
  <button type="button" disabled={disabled || !std.loaded} onclick={stepsAsDefault}>{t('det.stepsDef')}</button>
</div>
{#if msg}<p class="muted small" role="status">{msg}</p>{/if}
