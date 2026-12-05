<script>
  import { t } from './i18n.svelte.js';
  // One panel column: title with close button, scrollable body, sticky row
  // with Done at the bottom (Mosaik pattern). Step panels get the step row of
  // Puzzle: ‹ Previous | Next › | As default | Done, the buttons share the
  // width; on the phone only « and ».
  let {
    title,
    level = 1, // 1 = pane, 2 = pane2, 3 = right
    offLeft = false,
    wide = false,
    steps = null, // { prev, next, std }: prev/next { label, onclick, disabled } or null, std { onclick } or null
    hidden = false, // stays in the page but is not shown (e.g. Administration with the Jobs row)
    onclose,
    children,
  } = $props();
</script>

<aside class="pane l{level}" class:offLeft class:galleryPane={wide} style:display={hidden ? 'none' : null} aria-label={title}>
  <div class="paneHead">
    <h2>{title}</h2>
    <button type="button" class="x" title={t('common.close')} aria-label={t('pane.close', { title })} onclick={onclose}>×</button>
  </div>
  <div class="panel">
    {@render children()}
    <div class="btnRow doneRow" class:stepRow={steps}>
      {#if steps}
        {#each [['prev', steps.prev], ['next', steps.next]] as [kind, s] (kind)}
          {#if s}
            {@const label = t(kind === 'prev' ? 'pane.prevT' : 'pane.nextT', { step: s.label })}
            <button type="button" class={kind === 'prev' ? 'stepPrev' : 'stepNext'} title={label} aria-label={label} disabled={s.disabled} onclick={s.onclick}>
              <span class="lg">{kind === 'prev' ? '‹ ' + t('pane.prev') : t('pane.next') + ' ›'}</span><span class="sm" aria-hidden="true">{kind === 'prev' ? '«' : '»'}</span>
            </button>
          {:else}
            <button type="button" class="{kind === 'prev' ? 'stepPrev' : 'stepNext'} invisible" tabindex="-1" aria-hidden="true"></button>
          {/if}
        {/each}
        {#if steps.std}
          <button type="button" title={t('pane.stdT')} onclick={steps.std.onclick}>{t('pane.std')}</button>
        {/if}
      {/if}
      <button type="button" onclick={onclose}>{t('common.done')}</button>
    </div>
  </div>
</aside>
