<script>
  // Overview of all shared links ("Geteilte Timelapse"), built like the panel
  // "Geteilte Mosaike" in Immich Mosaik (index.html: shareRow/drawShares, same
  // CSS): filter + "delete expired" on top, one row per link with thumbnail,
  // facts as muted lines and small action buttons, the counting rule below.
  import { t, locale } from './i18n.svelte.js';
  import { formatFolderVersion } from '../utils.js';
  import { shares, loadShares, updateShare, setShareTitle, revokeShare, setShareActive, setShareDownload, offPrefix, deleteExpiredShares, TITLE_MAX, formatDate, todayIso, fromDay, linkEndDay, spanOk, pendingPrefix, ZONE } from './shares.svelte.js';
  import ValiditySelect from './ValiditySelect.svelte';
  import CopyLink from './CopyLink.svelte';
  import PasswordSwitch from './PasswordSwitch.svelte';

  // folders: the output folders (for the timelapse's name); onopen(folder): open it in the history
  // focus: token of a link to show (from Recent on the start page)
  let { folders = [], onopen, focus = $bindable(null) } = $props();

  const FILTERS = ['active', 'expired', 'all'];
  let filter = $state('all'); // as in Mosaik: default "All"
  let busy = $state(false);
  let error = $state('');
  let now = $state(Date.now());

  $effect(() => {
    loadShares();
    const timer = setInterval(() => (now = Date.now()), 60_000);
    return () => clearInterval(timer);
  });

  // Recent on the start page opens a link: show all, scroll to it, mark it
  let marked = $state(null);
  $effect(() => {
    if (!focus || !shares.loaded) return;
    const token = focus;
    focus = null;
    filter = 'all';
    marked = token;
    requestAnimationFrame(() => document.getElementById('share-' + token)?.scrollIntoView({ block: 'center', behavior: 'smooth' }));
  });

  const expired = (s) => !!s.expires_at && new Date(s.expires_at).getTime() <= now;
  let all = $derived([...shares.list].sort((a, b) => b.created_at.localeCompare(a.created_at)));
  let nExpired = $derived(all.filter(expired).length);
  let counts = $derived({ active: all.length - nExpired, expired: nExpired, all: all.length });
  let list = $derived(filter === 'all' ? all : all.filter((s) => expired(s) === (filter === 'expired')));

  function folderLabel(name) {
    const f = folders.find((x) => x.name === name);
    if (!f) return name;
    const who = f.display_name ?? f.person ?? f.name;
    return f.version ? `${who} · ${formatFolderVersion(f.version)}` : who;
  }
  // A link without a title shows the timelapse's name, as the share page does
  function shownTitle(s) {
    if (s.title) return s.title;
    const f = folders.find((x) => x.name === s.folder);
    const name = f ? (f.display_name ?? f.person) : null;
    return name ? t('share.defaultTitle', { name }) : t('share.untitled');
  }
  // Title being edited: { token, text }
  let editing = $state(null);
  const startEdit = (s) => (editing = { token: s.token, text: shownTitle(s) });
  function saveTitle() {
    const { token, text } = editing;
    editing = null;
    run(() => setShareTitle(token, text));
  }
  function titleKey(e) {
    if (e.key === 'Enter') saveTitle();
    else if (e.key === 'Escape') editing = null;
  }
  const videoUrl = (name) => `/output/${encodeURIComponent(name)}/${encodeURIComponent(name)}.mp4#t=1`;
  const dateTime = (iso) => `${formatDate(iso)}, ${new Date(iso).toLocaleTimeString(locale(), { timeZone: ZONE, hour: '2-digit', minute: '2-digit' })}`;
  const validity = (s) => offPrefix(s, t) + validityOnly(s);
  function validityOnly(s) {
    if (!s.expires_at) return pendingPrefix(s, t) + t('shares.unlimited');
    const date = formatDate(s.expires_at);
    if (expired(s)) return t('shares.expiredOn', { date });
    // Not valid yet: "ab 24.12.2026 · gültig bis 31.12.2026"
    if (pendingPrefix(s, t)) return pendingPrefix(s, t) + t('share.until', { date });
    return t('shares.left', { n: Math.max(1, Math.ceil((new Date(s.expires_at).getTime() - now) / 86_400_000)), date });
  }
  // Likes only when there are some (design 78)
  const viewsText = (s) =>
    (s.views ? t('shares.views', { n: s.views, date: dateTime(s.last_viewed_at) }) : t('shares.noViews')) + (s.likes ? ' · ' + t('shares.likes', { n: s.likes }) : '');

  async function run(fn) {
    busy = true;
    error = '';
    try {
      await fn();
    } catch (e) {
      error = e.message;
    }
    now = Date.now(); // a new validity counts from now, not from the last minute tick
    busy = false;
  }
  const remove = (s) => {
    if (confirm(t('shares.confirmOne', { name: shownTitle(s) }))) run(() => revokeShare(s.token));
  };
  const removeExpired = () => {
    if (confirm(t('shares.confirmExpired', { n: nExpired }))) run(deleteExpiredShares);
  };
  // As in Mosaik: picking a validity changes it at once (from today)
  const changeValidity = (s, body) => run(() => updateShare(s.token, s.title, body));
  // "Gültig ab" applies at once too; the end must not lie before it
  function changeFrom(s, e) {
    const day = e.currentTarget.value;
    if (!day || day === fromDay(s)) return;
    if (!spanOk(day, linkEndDay(s))) {
      error = t('valid.beforeStart');
      e.currentTarget.value = fromDay(s);
      return;
    }
    run(() => updateShare(s.token, s.title, { valid_from: day }));
  }
  // Copying failed (e.g. no clipboard access): offer the link to copy by hand
  const copyByHand = (url) => prompt(t('shares.copyKeys'), url);
</script>

{#if shares.error}
  <p class="err" style="margin-top:0">{shares.error}</p>
{:else if !shares.loaded}
  <p class="muted" style="margin-top:0">{t('common.loading')}</p>
{:else}
  <div class="shareTools">
    <span class="shareFilter" role="group" aria-label={t('shares.filter')}>
      {#each FILTERS as key (key)}
        <button type="button" class:on={filter === key} aria-pressed={filter === key} onclick={() => (filter = key)}
          >{t('shares.f.' + key)} ({counts[key]})</button
        >
      {/each}
    </span>
    {#if nExpired}<button type="button" disabled={busy} onclick={removeExpired}>{t('shares.deleteExpired')}</button>{/if}
  </div>
  {#if error}<p class="err">{error}</p>{/if}
  {#if !shares.public_url && all.length}<p class="muted" style="margin:0 0 8px">{t('shares.noUrl')}</p>{/if}

  <div class="shareList">
    {#if list.length === 0}
      <p class="muted" style="margin:0">
        {all.length === 0 ? t('shares.none') : t(filter === 'expired' ? 'shares.noneExpired' : 'shares.noneActive')}
      </p>
    {/if}
    {#each list as s (s.token)}
      {@const gone = expired(s)}
      <div class="shareRow" id={'share-' + s.token} class:expired={gone} class:on={marked === s.token}>
        <video src={videoUrl(s.folder)} preload="metadata" muted playsinline aria-hidden="true" tabindex="-1"></video>
        <div class="shareMain">
          {#if editing?.token === s.token}
            <div class="titleEdit">
              <!-- svelte-ignore a11y_autofocus -->
              <input type="text" maxlength={TITLE_MAX} aria-label={t('share.titleLabel')} bind:value={editing.text} onkeydown={titleKey} autofocus />
              <button type="button" class="primary" disabled={busy} onclick={saveTitle}>{t('shares.saveTitle')}</button>
              <button type="button" onclick={() => (editing = null)}>{t('common.cancel')}</button>
            </div>
          {:else}
            <strong>{shownTitle(s)}</strong>
          {/if}
          <span class="shareFacts"
            ><button type="button" class="ftLink" title={t('shares.openFt')} onclick={() => onopen(s.folder)}>{folderLabel(s.folder)}</button>
            · {t('shares.created', { date: formatDate(s.created_at) })}</span
          >
          <span class="shareFacts">{validity(s)}</span>
          <span class="shareFacts">{viewsText(s)}</span>
          <div class="shareActions">
            <CopyLink url={s.url} onfail={copyByHand} />
            <button type="button" disabled={gone || !s.url} title={s.url ? '' : t('shares.noUrl')} onclick={() => window.open(s.url, '_blank', 'noopener')}
              >{t('shares.open')}</button
            >
            {#if !gone}<input type="date" class="fromDay" min={todayIso()} value={fromDay(s)} disabled={busy} aria-label={t('valid.from')} title={t('valid.from')} onchange={(e) => changeFrom(s, e)} />{/if}
            <ValiditySelect label={t('shares.changeValidity')} placeholder={t('shares.changeValidity')} disabled={busy} onpick={(body) => changeValidity(s, body)} />
            {#if !gone}<label class="swRow shareOn"
                ><span>{t('share.on')}</span><input type="checkbox" class="sw" role="switch" checked={s.active !== false} disabled={busy} onchange={(e) => run(() => setShareActive(s.token, e.currentTarget.checked))} /></label
              >{/if}
            {#if !gone}<label class="swRow shareOn"
                ><span>{t('share.download')}</span><input type="checkbox" class="sw" role="switch" checked={!!s.download} disabled={busy} onchange={(e) => run(() => setShareDownload(s.token, { download: e.currentTarget.checked }))} /></label
              ><label class="swRow shareOn" title={t('share.metadataBurned')}
                ><span>{t('share.metadata')}</span><input type="checkbox" class="sw" role="switch" checked={s.metadata !== false} disabled={busy} onchange={(e) => run(() => setShareDownload(s.token, { metadata: e.currentTarget.checked }))} /></label
              >{/if}
            {#if !gone}<PasswordSwitch share={s} disabled={busy} {run} compact />{/if}
            <button type="button" disabled={busy || !!editing} onclick={() => startEdit(s)}>{t('shares.editTitle')}</button>
            <button type="button" disabled={busy} onclick={() => remove(s)}>{t('common.delete')}</button>
          </div>
        </div>
      </div>
    {/each}
  </div>
  <p class="muted" style="margin:8px 0 0">{t('shares.counted')}</p>
{/if}

<style>
  /* Copied from Immich Mosaik (index.html, #panelShares … .shareRow.expired) */
  .shareTools { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; justify-content: space-between; flex: none; margin-bottom: 8px; }
  .shareFilter { display: inline-flex; gap: 4px; }
  .shareFilter button.on { border-color: var(--accent); color: var(--accent); font-weight: 600; }
  .shareList { display: flex; flex-direction: column; gap: 6px; flex: 1; min-height: 0; overflow: auto; }
  .shareRow { display: flex; gap: 10px; align-items: flex-start; padding: 8px; border: 1px solid var(--line); border-radius: 5px; }
  .shareRow > video { width: 64px; height: 48px; object-fit: cover; border-radius: 3px; background: var(--bg); flex: none; pointer-events: none; }
  .shareMain { flex: 1; min-width: 0; }
  .shareRow strong { display: block; font-weight: 600; overflow-wrap: anywhere; }
  .shareFacts { display: block; color: var(--muted); font-size: 13px; }
  .shareActions { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 6px; }
  .shareActions button, .shareActions select { width: auto; margin: 0; padding: 3px 8px; font-size: 13px; }
  .shareActions .fromDay { width: auto; margin: 0; padding: 2px 6px; font-size: 13px; }
  .shareRow.on { border-color: var(--accent); }
  .shareRow.expired > video, .shareRow.expired strong, .shareRow.expired .shareFacts { opacity: 0.55; }
  /* FT only: the timelapse's name opens it in the history */
  .titleEdit { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .titleEdit input { flex: 1; min-width: 160px; margin: 0; }
  .titleEdit button { width: auto; margin: 0; padding: 3px 8px; font-size: 13px; }
  .ftLink { padding: 0; border: 0; background: none; color: var(--accent); font-size: inherit; cursor: pointer; overflow-wrap: anywhere; }
  .ftLink:hover { text-decoration: underline; }
</style>
