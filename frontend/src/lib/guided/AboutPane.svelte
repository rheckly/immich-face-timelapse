<script>
  // About: the running version (GET /api/version, as VersionBadge shows it) and
  // where this app comes from.
  import { onMount } from 'svelte';
  import { API } from '../constants.js';
  import { t, locale } from './i18n.svelte.js';
  import { CHANGELOG } from './changelog.js';

  const UPSTREAM = 'https://github.com/ArnaudCrl/immich-automated-selfie-timelapse';
  const FORK = 'https://github.com/rheckly/immich-face-timelapse';

  // immich: { status: 'checking'|'connected'|'error', version, error } from GuidedApp
  let { immich, onretry, changelogOpen = false, onchangelog } = $props();

  const changeCount = CHANGELOG.reduce((n, r) => n + r.changes.length, 0);

  let info = $state(null);
  let failed = $state(false);

  // Decision 65: every enabled family service with version and status, in the
  // order of the register. Without a register only Immich is shown.
  const DOT = { ok: 'connected', down: '', unknown: 'unknown' };
  const LABEL = { ok: 'about.svcOk', down: 'about.svcDown', unknown: 'about.svcUnknown' };
  let services = $state([]);
  let own = $state(null);

  async function loadFamily(again) {
    try {
      const res = await fetch('/api/family');
      if (!res.ok) return;
      const data = await res.json();
      services = Array.isArray(data?.services) ? data.services : [];
      own = data?.self ?? null;
      // A /health call is still running: load once more after 2 s
      if (data?.versionsPending && again) setTimeout(() => loadFamily(false), 2000);
    } catch {
      /* keep what is shown */
    }
  }

  onMount(async () => {
    loadFamily(true);
    try {
      const res = await fetch(API.version);
      if (!res.ok) throw new Error(String(res.status));
      info = await res.json();
    } catch {
      failed = true;
    }
  });

  function when(iso) {
    const d = iso ? new Date(iso) : null;
    return d && !isNaN(d) ? d.toLocaleString(locale()) : '';
  }
</script>

<p class="aboutName">{t('app.name')}</p>

<h3 class="paneSection">{t('about.version')}</h3>
{#if info}
  <table class="aboutTable">
    <tbody>
      <tr><th>{t('about.version')}</th><td>{info.version.replace(/^v/, '')}</td></tr>
      {#if info.build_date}<tr><th>{t('about.built')}</th><td>{when(info.build_date)}</td></tr>{/if}
      {#if info.commit}<tr><th>{t('about.commit')}</th><td>
        <!-- The version maps to GitHub through the commit; "-dirty" test builds have no exact commit -->
        <a href={`${FORK}/commit/${info.commit.replace(/-dirty$/, '')}`} target="_blank" rel="noopener noreferrer"><code>{info.commit}</code></a>
      </td></tr>{/if}
    </tbody>
  </table>
{:else if failed}
  <p class="muted">{t('about.noVersion')}</p>
{:else}
  <p class="muted">{t('common.loading')}</p>
{/if}

<h3 class="paneSection">{t('immich.title')}</h3>
<table class="aboutTable">
  <tbody>
    <tr><th>{t('immich.status')}</th><td>
      <span class="immichDot {immich.status}"></span>
      {immich.status === 'connected' ? t('immich.connected') : immich.status === 'checking' ? t('immich.checking') : t('immich.error')}
    </td></tr>
    {#if immich.version}<tr><th>{t('about.version')}</th><td>{immich.version.replace(/^v/, '')}</td></tr>{/if}
    {#if immich.error}<tr><th></th><td class="err">{immich.error}</td></tr>{/if}
    {#each services as s (s.id)}
      {@const st = s.id === own || s.status === 'ok' ? 'ok' : s.status === 'down' ? 'down' : 'unknown'}
      <tr><th>{s.name}{#if s.id === own} <span class="muted">{t('about.thisApp')}</span>{/if}</th><td>
        <span class="immichDot {DOT[st]}" title={t(LABEL[st])}></span>
        {s.version ? s.version.replace(/^v/, '') : t(LABEL[st])}
      </td></tr>
    {/each}
  </tbody>
</table>
{#if immich.status === 'error'}
  <p class="mt"><button type="button" onclick={onretry}>{t('immich.retry')}</button></p>
{/if}

<h3 class="paneSection">{t('about.origin')}</h3>
<p>
  {t('about.upstream')}
  <a href={UPSTREAM} target="_blank" rel="noopener noreferrer">immich-automated-selfie-timelapse</a>
  {t('about.by')}
</p>
<p class="mt">
  {t('about.fork')}
  <a href={FORK} target="_blank" rel="noopener noreferrer">rheckly/immich-face-timelapse</a>,
  {t('about.branch')} <code>happy-pc</code>.
</p>

<h3 class="paneSection">{t('about.license')}</h3>
<p>
  <a href={`${FORK}/blob/happy-pc/LICENSE`} target="_blank" rel="noopener noreferrer">MIT License</a>.
  {t('about.copyright')}
</p>

<!-- O2: box "Changelog", the whole box opens it (BOX_SELECTOR in GuidedApp) -->
<div class="settingRows paneSection">
  <div class="settingRow" class:on={changelogOpen}>
    <div class="settingText">
      <strong>{t('changelog.title')}</strong>
      {t('changelog.sum', { changes: changeCount, versions: CHANGELOG.length })}
    </div>
    <button type="button" class="settingOpen" class:on={changelogOpen} title={t('common.openRight')} aria-label={t('changelog.title')} onclick={onchangelog}>&gt;</button>
  </div>
</div>

<style>
  .immichDot {
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 6px;
    border-radius: 50%;
    vertical-align: middle;
    background: #dc2626;
  }
  .immichDot.connected { background: #22c55e; }
  .immichDot.checking { background: #f59e0b; }
  .immichDot.unknown { background: #9ca3af; }
</style>
