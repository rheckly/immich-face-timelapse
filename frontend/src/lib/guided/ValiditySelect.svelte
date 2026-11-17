<script>
  // Choice "Link gültig", the same in all brands (design decision 38):
  // Heute · bis Morgen · 7 · 30 · 60 · 90 Tage · 1 Jahr · unbegrenzt · bis Datum…
  // "bis Datum…" shows a date field (from today on).
  // Two ways to use it:
  // - bind:choice / bind:date (form, the caller sends validityBody(choice, date))
  // - onpick(body): first entry is a placeholder, a pick applies at once; for
  //   "bis Datum…" once the date is chosen and confirmed
  import { t } from './i18n.svelte.js';
  import { VALIDITY, VALIDITY_DEFAULT, validityLabel, validityBody, todayIso } from './shares.svelte.js';

  let { choice = $bindable(VALIDITY_DEFAULT), date = $bindable(''), id = undefined, label, placeholder = '', disabled = false, onpick = undefined } = $props();

  let picked = $state('');

  function change(e) {
    const v = e.currentTarget.value;
    if (!onpick) return;
    if (v === 'date') {
      picked = 'date';
      return;
    }
    e.currentTarget.value = '';
    picked = '';
    if (v !== '') onpick(validityBody(v));
  }
  function applyDate() {
    const body = validityBody('date', date);
    if (!body) return;
    picked = '';
    date = '';
    onpick(body);
  }
</script>

{#if onpick}
  <select {id} aria-label={label} {disabled} value={picked} onchange={change}>
    <option value="">{placeholder}</option>
    {#each VALIDITY as v (v)}<option value={v}>{validityLabel(v, t)}</option>{/each}
  </select>
  {#if picked === 'date'}
    <span class="validDate">
      <input type="date" aria-label={t('valid.dateLabel')} min={todayIso()} bind:value={date} {disabled} />
      <button type="button" class="primary" disabled={disabled || !date} onclick={applyDate}>{t('valid.set')}</button>
      <button type="button" onclick={() => ((picked = ''), (date = ''))}>{t('common.cancel')}</button>
    </span>
  {/if}
{:else}
  <select {id} aria-label={id ? undefined : label} {disabled} bind:value={choice}>
    {#each VALIDITY as v (v)}<option value={v}>{validityLabel(v, t)}</option>{/each}
  </select>
  {#if choice === 'date'}
    <input type="date" aria-label={t('valid.dateLabel')} min={todayIso()} bind:value={date} {disabled} />
  {/if}
{/if}

<style>
  .validDate {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    flex-wrap: wrap;
  }
</style>
