<script>
  // Start page (as Puzzle P28): shown while no panel is open. What the app
  // does, the three steps, a button into step 1, a few figures, the last
  // timelapses and links (each row opens it, decision 68) and the version.
  import { onMount } from 'svelte';
  import { t, fmt, locale } from './i18n.svelte.js';
  import { API } from '../constants.js';
  import { formatFolderVersion } from '../utils.js';

  let {
    dark = false,
    folders = [],
    shareList = [],
    tracks = 0,
    onopen, // (pane) => open a panel
    onchangelog,
    onfolder, // (folder name) => open the timelapse in the history
    onlink, // (token) => open the link in "Shared timelapses"
  } = $props();

  let version = $state('');
  onMount(async () => {
    try {
      const res = await fetch(API.version);
      if (res.ok) version = (await res.json()).version ?? '';
    } catch {
      // No version line
    }
  });

  let live = $derived(shareList.filter((s) => !s.expires_at || new Date(s.expires_at).getTime() > Date.now()));
  let views = $derived(shareList.reduce((sum, s) => sum + (s.views ?? 0), 0));
  let likes = $derived(shareList.reduce((sum, s) => sum + (s.likes ?? 0), 0));

  // Recent (as Puzzle, decision 68): the last 5 events from timelapses and
  // links, newest first; each row opens its timelapse or link
  const who = (f) => f.display_name ?? f.person ?? f.name;
  const folderName = (f) => (f.version ? `${who(f)} · ${formatFolderVersion(f.version)}` : who(f));
  function linkName(s) {
    if (s.title) return s.title;
    const f = folders.find((x) => x.name === s.folder);
    return f ? t('share.defaultTitle', { name: who(f) }) : t('share.untitled');
  }
  let recent = $derived(
    [
      ...folders.filter((f) => f.finished ?? f.created).map((f) => ({
        key: 'f' + f.name,
        ts: Date.parse(f.finished ?? f.created),
        text: t('home.evTimelapse', { name: folderName(f) }),
        open: () => onfolder(f.name),
      })),
      ...shareList.filter((s) => s.created_at).map((s) => ({
        key: 'l' + s.token,
        ts: Date.parse(s.created_at),
        text: t('home.evLink', { name: linkName(s) }),
        open: () => onlink(s.token),
      })),
    ]
      .filter((e) => !Number.isNaN(e.ts))
      .sort((a, b) => b.ts - a.ts)
      .slice(0, 5),
  );
  const when = (ts) => new Date(ts).toLocaleString(locale(), { dateStyle: 'medium', timeStyle: 'short' });
</script>

<div class="hmHero">
  <img src={dark ? '/brand/icon-timelapse-dark.svg' : '/brand/icon-timelapse-light.svg'} alt="" />
  <div>
    <h3>{t('home.welcome')}</h3>
    <p>{t('home.welcomeText')}</p>
  </div>
</div>

<h4>{t('home.how')}</h4>
<div class="hmSteps">
  {#each [1, 2, 3] as n (n)}
    <div class="hmStep"><span class="n">{n}</span><div><b>{t('home.s' + n)}</b><p>{t('home.s' + n + 't')}</p></div></div>
  {/each}
</div>
<button type="button" class="hmStep hmStart" onclick={() => onopen('details')}>
  <span class="n" aria-hidden="true">›</span>
  <div><b>{t('home.startNow')}</b><p>{t('home.startNowT')}</p></div>
</button>

<h4>{t('home.glance')}</h4>
<div class="hmTiles">
  <button type="button" class="hmTile" onclick={() => onopen('history')}><span class="v">{fmt(folders.length)}</span><span class="l">{t('home.tTimelapses')}</span></button>
  <button type="button" class="hmTile" onclick={() => onopen('shares')}><span class="v">{fmt(live.length)}</span><span class="l">{t('home.tLinks')}</span></button>
  <button type="button" class="hmTile" onclick={() => onopen('shares')}><span class="v">{fmt(views)}</span><span class="l">{t('home.tViews')}</span></button>
  <button type="button" class="hmTile" onclick={() => onopen('shares')}><span class="v">{fmt(likes)}</span><span class="l">{t('home.tLikes')}</span></button>
  <button type="button" class="hmTile" onclick={() => onopen('video')}><span class="v">{fmt(tracks)}</span><span class="l">{t('home.tMusic')}</span></button>
</div>

<h4>{t('home.recent')}</h4>
<ul class="hmLog">
  {#each recent as e (e.key)}
    <li class="hmOpen"><button type="button" onclick={e.open}><span class="t">{when(e.ts)}</span><span>{e.text}</span></button></li>
  {:else}
    <li class="muted">{t('home.logNone')}</li>
  {/each}
</ul>
<p class="hmFoot muted">
  {#if version}{t('about.version')} {version}&nbsp;·&nbsp;{/if}<button type="button" class="linkBtn" onclick={onchangelog}>{t('home.whatsNew')}</button>
  · <button type="button" class="linkBtn" onclick={() => onopen('protocol')}>{t('log.title')}</button>
</p>
