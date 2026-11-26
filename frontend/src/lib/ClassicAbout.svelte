<script>
  // «Über» in the classic view («Über» einheitlich, Roger 25.11.2026): the same
  // box and blade as the guided view. Like the statistics box it sits at the
  // end of the page, the blade and the changelog open below it. The wrapper
  // class "stClassic" gives it the guided tokens, always dark (ClassicStats).
  import { onMount } from 'svelte';
  import Box from './guided/Box.svelte';
  import AboutPane from './guided/AboutPane.svelte';
  import ChangelogPane from './guided/ChangelogPane.svelte';
  import { t } from './guided/i18n.svelte.js';
  import { API } from './constants.js';

  let open = $state(false);
  let changelog = $state(false);
  let appVersion = $state('');
  let immich = $state({ status: 'checking', version: null, error: null });

  async function checkConnection() {
    immich = { status: 'checking', version: null, error: null };
    try {
      const data = await (await fetch(API.connection)).json();
      immich = data.connected
        ? { status: 'connected', version: data.version, error: null }
        : { status: 'error', version: null, error: data.error || t('immich.failed') };
    } catch {
      immich = { status: 'error', version: null, error: t('immich.noBackend') };
    }
  }

  onMount(async () => {
    checkConnection();
    try {
      const res = await fetch(API.version);
      if (res.ok) appVersion = String((await res.json()).version ?? '').replace(/^v/, '');
    } catch {
      // without it the box shows only Immich
    }
  });
</script>

<div class="guided stClassic" id="g-box-about">
  <Box title={t('about.title')} paneOpen={open} onopen={() => (open = !open)}>
    <p class="muted aboutSum">
      {appVersion || '…'}{#if immich.version} · Immich {immich.version.replace(/^v/, '')}{/if}
    </p>
  </Box>
  {#if open}
    <div class="stClassicPanel">
      <AboutPane {immich} onretry={checkConnection} changelogOpen={changelog} onchangelog={() => (changelog = !changelog)} />
    </div>
    {#if changelog}
      <div class="stClassicPanel">
        <h3 class="paneSection first">{t('changelog.title')}</h3>
        <ChangelogPane />
      </div>
    {/if}
  {/if}
</div>

<style>
  .stClassicPanel {
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 12px 14px 14px;
    margin-top: 8px;
  }
</style>
