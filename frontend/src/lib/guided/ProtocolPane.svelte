<script>
  // Protocol (as Puzzle P30, template Smart Albums): who did what when.
  // GET /api/protocol: {entries newest first, keep}. Search over every word
  // (accents do not count), filter by who, CSV of what is shown.
  import { onMount } from 'svelte';
  import { t, locale, fmt } from './i18n.svelte.js';
  import { logWho, logWhat, logWhen } from './protocol.js';

  let log = $state([]);
  let keep = $state(2000);
  let loaded = $state(false);
  let error = $state('');
  let q = $state('');
  let who = $state('');

  onMount(async () => {
    try {
      const res = await fetch('/api/protocol');
      if (!res.ok) throw new Error(res.statusText);
      const data = await res.json();
      log = data.entries ?? [];
      keep = data.keep ?? keep;
    } catch (e) {
      error = t('log.loadFail');
    } finally {
      loaded = true;
    }
  });

  const norm = (x) => String(x ?? '').normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
  let names = $derived([...new Set(log.map(logWho))].sort((a, b) => a.localeCompare(b, locale())));
  let rows = $derived.by(() => {
    const words = norm(q).split(/\s+/).filter(Boolean);
    return log.filter((e) => {
      if (who && logWho(e) !== who) return false;
      const hay = norm([logWhen(e), e.when, logWho(e), logWhat(e), e.item].join(' '));
      return words.every((w) => hay.includes(w));
    });
  });

  function csv() {
    // Defuse formulas (CSV injection): cells starting with = + - @ tab CR get a '
    const cell = (x) => {
      if (/^[=+\-@\t\r]/.test(x)) x = "'" + x;
      return /[";\n\r]/.test(x) ? '"' + x.replace(/"/g, '""') + '"' : x;
    };
    const table = [[t('log.colWhen'), t('log.colWho'), t('log.colWhat'), t('log.colItem')]].concat(
      rows.map((e) => [e.when, logWho(e), logWhat(e), e.item ?? ''])
    );
    const text = '﻿' + table.map((r) => r.map((x) => cell(String(x))).join(';')).join('\r\n');
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([text], { type: 'text/csv;charset=utf-8' }));
    a.download = 'face-timelapse-protokoll.csv';
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  }
</script>

<p class="muted" style="margin-top:0">{t('log.intro', { n: fmt(keep) })}</p>
<input type="search" autocomplete="off" placeholder={t('log.searchPh')} aria-label={t('log.searchPh')} bind:value={q} />
<div class="btnRow mt">
  <select aria-label={t('log.colWho')} bind:value={who}>
    <option value="">{t('log.allWho')}</option>
    {#each names as n (n)}<option value={n}>{n}</option>{/each}
  </select>
  <button type="button" disabled={!rows.length} onclick={csv}>{t('log.csv')}</button>
</div>
{#if error}
  <p class="err">{error}</p>
{:else if loaded}
  <p class="muted">{rows.length === log.length ? t('log.count', { n: log.length }) : t('log.countOf', { n: rows.length, all: log.length })}</p>
{/if}
<div class="logWrap">
  <table class="logTab">
    <thead><tr><th>{t('log.colWhen')}</th><th>{t('log.colWho')}</th><th>{t('log.colWhat')}</th></tr></thead>
    <tbody>
      {#if !loaded}
        <tr><td colspan="3" class="muted">{t('common.loading')}</td></tr>
      {:else if !rows.length}
        <tr><td colspan="3" class="muted">{t(log.length ? 'log.none' : 'log.empty')}</td></tr>
      {:else}
        {#each rows.slice(0, 500) as e, i (i)}
          <tr>
            <td>{logWhen(e)}</td>
            <td>{logWho(e)}</td>
            <td>{logWhat(e)}{#if e.item}&nbsp;<span class="logItem">· {e.item}</span>{/if}</td>
          </tr>
        {/each}
        {#if rows.length > 500}
          <tr><td colspan="3" class="muted">{t('log.more', { n: rows.length - 500 })}</td></tr>
        {/if}
      {/if}
    </tbody>
  </table>
</div>
