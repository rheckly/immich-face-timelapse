<script>
  // Copy symbol behind a link (design decision 35): 1.5 s a tick on success, an × on failure
  import { t } from './i18n.svelte.js';
  import { copyText } from './shares.svelte.js';

  // done: the link was just copied elsewhere (e.g. "Create and copy link"), show the tick
  let { url, done = false, onfail = null } = $props();
  let state = $state('');
  let shown = $derived(state || (done ? 'ok' : ''));

  async function copy(e) {
    e.stopPropagation();
    const ok = !!url && (await copyText(url));
    state = ok ? 'ok' : 'err';
    setTimeout(() => (state = ''), 1500);
    if (!ok) onfail?.(url);
  }
</script>

<button type="button" class="cpy" class:ok={shown === 'ok'} class:err={shown === 'err'} title={t('share.copy')} aria-label={t('share.copy')} disabled={!url} onclick={copy}>
  {#if shown === 'ok'}
    <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5L20 7" /></svg>
  {:else if shown === 'err'}
    <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12" /></svg>
  {:else}
    <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="8" y="8" width="14" height="14" rx="2" /><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" /></svg>
  {/if}
</button>

<style>
  button.cpy {
    width: auto;
    flex: none;
    margin: 0;
    padding: 3px 6px;
    line-height: 0;
    vertical-align: middle;
  }
  button.cpy.ok {
    color: var(--ok);
  }
  button.cpy.err {
    color: var(--err);
  }
</style>
