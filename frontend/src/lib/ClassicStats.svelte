<script>
  // Statistics in the classic view (brief of 25.11.2026): the classic page has
  // no left column and no "About", so the box sits at the end of the page and
  // its panel opens below it. The wrapper borrows the tokens and controls of
  // the guided view (class "guided"), always dark like the classic page.
  import Box from './guided/Box.svelte';
  import StatsPane from './guided/StatsPane.svelte';
  import { t, fmt } from './guided/i18n.svelte.js';
  import { stats, loadStats, last30 } from './guided/stats.svelte.js';
  import { onMount } from 'svelte';

  let open = $state(false);

  onMount(() => {
    loadStats();
  });

  const summary = $derived.by(() => {
    const n = last30(stats.data);
    return n ? t('stats.box', { views: fmt(n.views), likes: fmt(n.likes) }) : stats.error ? t('stats.failed') : '…';
  });
</script>

<div class="guided stClassic" id="g-box-stats">
  <Box title={t('stats.title')} paneOpen={open} onopen={() => (open = !open)}>
    <p class="muted">{summary}</p>
  </Box>
  {#if open}
    <div class="stClassicPanel">
      <StatsPane />
    </div>
  {/if}
</div>

<style>
  /* The guided root is a full-height column; here it is one block of the page */
  :global(.guided.stClassic) {
    height: auto;
    display: block;
    background: none;
    font-size: 15px;
  }
  :global(:root[data-theme='light'] .guided.stClassic) {
    --bg: #17191b;
    --card: #222528;
    --text: #e8e8e6;
    --muted: #a0a4a8;
    --line: #3a3e42;
    --accent: #6db3d6;
    --on-accent: #111;
    --err: #ff8a8f;
    --ok: #7fd18b;
    color-scheme: dark;
  }
  .stClassicPanel {
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 4px 14px 14px;
    margin-top: -6px;
  }
</style>
