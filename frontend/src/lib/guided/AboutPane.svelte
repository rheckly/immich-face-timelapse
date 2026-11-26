<script>
  // About: the running version (GET /api/version, as VersionBadge shows it) and
  // where this app comes from.
  import { onMount } from 'svelte';
  import { API } from '../constants.js';
  import { t } from './i18n.svelte.js';
  import { CHANGELOG } from './changelog.js';

  const UPSTREAM = 'https://github.com/ArnaudCrl/immich-automated-selfie-timelapse';
  const FORK = 'https://github.com/rheckly/immich-face-timelapse';
  // Upstream state the fork is based on (git merge-base with upstream/master)
  const UPSTREAM_BASE = '2.3.0 (335c193)';

  // The brand first (a fork carries the original's license), then alphabetically
  // (Entscheid 99/102): the direct runtime dependencies of Cargo.toml (no
  // transitive crates), the programs shipped in the image (FFmpeg, curl) and
  // Svelte, the runtime code in the bundle. No base image, no language runtime,
  // no build tools (Vite).
  const LICENSES = [
    { name: 'Face-Timelapse', license: 'MIT' },
    { name: 'ab_glyph', license: 'Apache-2.0' },
    { name: 'anyhow', license: 'MIT OR Apache-2.0' },
    { name: 'async-trait', license: 'MIT OR Apache-2.0' },
    { name: 'axum', license: 'MIT' },
    { name: 'bytes', license: 'MIT' },
    { name: 'chrono', license: 'MIT OR Apache-2.0' },
    { name: 'chrono-tz', license: 'MIT OR Apache-2.0' },
    { name: 'curl', license: 'curl' },
    { name: 'directories', license: 'MIT OR Apache-2.0' },
    { name: 'dlib-face-recognition', license: 'BSD-3-Clause' },
    { name: 'dotenvy', license: 'MIT' },
    { name: 'FFmpeg', license: 'GPL-2.0+' },
    { name: 'futures-util', license: 'MIT OR Apache-2.0' },
    { name: 'hmac', license: 'MIT OR Apache-2.0' },
    { name: 'image', license: 'MIT OR Apache-2.0' },
    { name: 'imageproc', license: 'MIT' },
    { name: 'kamadak-exif', license: 'BSD-2-Clause' },
    { name: 'libc', license: 'MIT OR Apache-2.0' },
    { name: 'ndarray', license: 'MIT OR Apache-2.0' },
    { name: 'ort', license: 'MIT OR Apache-2.0' },
    { name: 'rand', license: 'MIT OR Apache-2.0' },
    { name: 'reqwest', license: 'MIT OR Apache-2.0' },
    { name: 'serde', license: 'MIT OR Apache-2.0' },
    { name: 'serde_json', license: 'MIT OR Apache-2.0' },
    { name: 'sha2', license: 'MIT OR Apache-2.0' },
    { name: 'subtle', license: 'BSD-3-Clause' },
    { name: 'Svelte', license: 'MIT' },
    { name: 'thiserror', license: 'MIT OR Apache-2.0' },
    { name: 'tokio', license: 'MIT' },
    { name: 'tokio-util', license: 'MIT' },
    { name: 'toml', license: 'MIT OR Apache-2.0' },
    { name: 'tower', license: 'MIT' },
    { name: 'tower-http', license: 'MIT' },
    { name: 'tracing', license: 'MIT' },
    { name: 'tracing-subscriber', license: 'MIT' },
    { name: 'unicode-normalization', license: 'MIT OR Apache-2.0' },
    { name: 'urlencoding', license: 'MIT' },
    { name: 'uuid', license: 'MIT OR Apache-2.0' }
  ];
  // Entscheid 102: models and fonts as their own group «Mitgelieferte Daten» at
  // the end, alphabetically, one line per font family. Values as in the shipped
  // files: Open Sans (Ubuntu 1.11) and Roboto (2017) are Apache-2.0 there
  const DATA = [
    { name: 'Anton', license: 'OFL-1.1' },
    { name: 'Archivo Black', license: 'OFL-1.1' },
    { name: 'Bebas Neue', license: 'OFL-1.1' },
    { name: 'Chewy', license: 'Apache-2.0' },
    { name: 'DejaVu', license: 'Bitstream Vera · Public Domain' },
    { name: 'dlib shape predictor 68', key: 'about.nonCommercial' },
    { name: 'DMHead', license: 'MIT' },
    { name: 'Fredoka', license: 'OFL-1.1' },
    { name: 'Lato', license: 'OFL-1.1' },
    { name: 'Liberation', license: 'OFL-1.1' },
    { name: 'Lilita One', license: 'OFL-1.1' },
    { name: 'Luckiest Guy', license: 'Apache-2.0' },
    { name: 'Montserrat', license: 'OFL-1.1' },
    { name: 'Open Sans', license: 'Apache-2.0' },
    { name: 'Roboto', license: 'Apache-2.0' }
  ];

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

  // Entscheid 27/98: date and time in Zurich time, "25.11.2026, 18:42" (DE and EN)
  const ZURICH = new Intl.DateTimeFormat('de-CH', {
    timeZone: 'Europe/Zurich', day: '2-digit', month: '2-digit', year: 'numeric',
    hour: '2-digit', minute: '2-digit', hourCycle: 'h23'
  });
  function when(iso) {
    const d = iso ? new Date(iso) : null;
    if (!d || isNaN(d)) return '';
    const p = Object.fromEntries(ZURICH.formatToParts(d).map((x) => [x.type, x.value]));
    return `${p.day}.${p.month}.${p.year}, ${p.hour}:${p.minute}`;
  }
</script>

<!-- «Über» einheitlich (Roger 25.11.2026, template Puzzle 0.1.30 without the
     name line, Entscheid 98): Version – Immich – Dienste – Herkunft – Lizenzen – Changelog -->
<h3 class="paneSection first">{t('about.version')}</h3>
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
  </tbody>
</table>
{#if immich.status === 'error'}
  <p class="mt"><button type="button" onclick={onretry}>{t('immich.retry')}</button></p>
{/if}

{#if services.length}
  <h3 class="paneSection">{t('about.services')}</h3>
  <table class="aboutTable">
    <tbody>
      {#each services as s (s.id)}
        {@const st = s.id === own || s.status === 'ok' ? 'ok' : s.status === 'down' ? 'down' : 'unknown'}
        <tr><th>{s.name}</th><td>
          <span class="immichDot {DOT[st]}" title={t(LABEL[st])}></span>
          {s.id === own && info ? info.version.replace(/^v/, '') : s.version ? s.version.replace(/^v/, '') : t(LABEL[st])}
        </td></tr>
      {/each}
    </tbody>
  </table>
{/if}

<!-- Entscheid 98 (Roger 25.11.2026): Herkunft and Lizenzen in every brand, label | value -->
<h3 class="paneSection">{t('about.origin')}</h3>
<table class="aboutTable">
  <tbody>
    <tr><th>{t('about.original')}</th><td><a href={UPSTREAM} target="_blank" rel="noopener noreferrer">ArnaudCrl/immich-automated-selfie-timelapse</a></td></tr>
    <tr><th>{t('about.base')}</th><td>{UPSTREAM_BASE}</td></tr>
    <tr><th>{t('about.branch')}</th><td>happy-pc</td></tr>
  </tbody>
</table>

<h3 class="paneSection">{t('about.licenses')}</h3>
<table class="aboutTable">
  <tbody>
    {#each LICENSES as l (l.name)}
      <tr><th>{l.name}</th><td>{l.license}</td></tr>
    {/each}
  </tbody>
</table>

<!-- Entscheid 102, template Collage 0.14.1: own section below Lizenzen -->
<h3 class="paneSection">{t('about.bundled')}</h3>
<table class="aboutTable">
  <tbody>
    {#each DATA as l (l.name)}
      <tr><th>{l.name}</th><td>{l.key ? t(l.key) : l.license}</td></tr>
    {/each}
  </tbody>
</table>

<!-- Changelog as in Puzzle (clBox): heading with ">" on the right, the count below -->
<div class="clBox">
  <div class="clBoxHead">
    <h3>{t('changelog.title')}</h3>
    <button type="button" class="paneBtn" class:on={changelogOpen} aria-pressed={changelogOpen} title={t('common.openRight')} aria-label={t('changelog.title')} onclick={onchangelog}>&gt;</button>
  </div>
  <p class="muted">{t('changelog.sum', { changes: changeCount, versions: CHANGELOG.length })}</p>
</div>

<style>
  /* The key column has the same fixed width in every section, so the values
     line up across the blade (as in Collage); wide enough for the longest names */
  .aboutTable { width: 100%; table-layout: fixed; }
  .aboutTable th { width: 200px; }
  .clBox { margin-top: 18px; padding-top: 12px; border-top: 1px solid var(--line); }
  .clBoxHead { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .clBoxHead h3 { margin: 0; font-size: 15px; }
  .clBox p { margin: 4px 0 0; font-size: 14px; }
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
