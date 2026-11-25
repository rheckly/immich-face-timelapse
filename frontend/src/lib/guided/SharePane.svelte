<script>
  // Share panel (right of the result): new link with validity, active links
  // of this video with copy, change validity and revoke.
  import { t } from './i18n.svelte.js';
  import CopyLink from './CopyLink.svelte';
  import { shares, sharesOf, createShare, updateShare, setShareDownload, setShareActive, offPrefix, revokeShare, setPublicUrl, VALIDITY_DEFAULT, validityBody, TITLE_MAX, formatDate, copyText, todayIso, fromDay, endDay, spanOk, pendingPrefix, passwordOk, PASSWORD_MAX } from './shares.svelte.js';
  import ValiditySelect from './ValiditySelect.svelte';
  import PasswordSwitch from './PasswordSwitch.svelte';
  import QrSection from './QrSection.svelte';

  let { folderName, defaultTitle = '' } = $props();

  let list = $derived(sharesOf(folderName));
  let title = $state('');
  let validity = $state(VALIDITY_DEFAULT);
  let validDate = $state('');
  let validFrom = $state(todayIso());
  let download = $state(false);
  let photos = $state(false);
  let metadata = $state(true);
  let pwOn = $state(false);
  let password = $state('');
  let busy = $state(false);
  let error = $state('');
  let copied = $state('');
  let urlText = $state('');
  // Per link: chosen new start and validity { from, choice, date }
  let change = $state({});
  const changeOf = (s) => change[s.token] ?? { from: fromDay(s), choice: VALIDITY_DEFAULT, date: '' };
  const setChange = (s, key, v) => (change[s.token] = { ...changeOf(s), [key]: v });
  // Start and end of the new link fit together
  let newOk = $derived(spanOk(validFrom, endDay(validity, validDate)) && (!pwOn || passwordOk(password)));
  const linkOk = (s) => spanOk(changeOf(s).from, endDay(changeOf(s).choice, changeOf(s).date));

  $effect(() => {
    title = defaultTitle;
  });
  $effect(() => {
    urlText = shares.public_url;
  });

  const untilText = (s) => offPrefix(s, t) + pendingPrefix(s, t) + (s.expires_at ? t('share.until', { date: formatDate(s.expires_at) }) : t('share.noExpiry'));

  async function run(fn) {
    busy = true;
    error = '';
    try {
      await fn();
    } catch (e) {
      error = e.message;
    }
    busy = false;
  }
  const create = () => run(async () => {
    const s = await createShare(folderName, title, { ...validityBody(validity, validDate), valid_from: validFrom || null }, download, photos, pwOn ? password : '', metadata);
    pwOn = false;
    password = '';
    if (s.url) copy(s);
  });
  const extend = (s) => {
    const c = changeOf(s);
    return run(() => updateShare(s.token, s.title, { ...validityBody(c.choice, c.date), valid_from: c.from || null }));
  };
  const toggleDownload = (s, change) => run(() => setShareDownload(s.token, change));
  const toggleActive = (s, on) => run(() => setShareActive(s.token, on));
  const revoke = (s) => {
    if (confirm(t('share.revokeConfirm'))) run(() => revokeShare(s.token));
  };
  const saveUrl = () => run(() => setPublicUrl(urlText));
  // "Create and copy link": the copy symbol of the new link shows the tick
  async function copy(s) {
    if (await copyText(s.url)) {
      copied = s.token;
      setTimeout(() => copied === s.token && (copied = ''), 1500);
    }
  }
</script>

<p class="muted" style="margin-top:0">{t('share.intro')}</p>

{#if shares.loaded && !shares.public_url}
  <div class="notice">
    <p>{t('share.noUrl')}</p>
    <label for="g-share-url">{t('settings.shareUrl')}</label>
    <div class="row">
      <input id="g-share-url" type="text" placeholder="https://links.example.org/face-timelapses" bind:value={urlText} />
      <button type="button" class="btn" disabled={busy || !urlText.trim()} onclick={saveUrl}>{t('share.saveUrl')}</button>
    </div>
  </div>
{/if}

<h3 class="paneSection">{t('share.new')}</h3>
<label for="g-share-title">{t('share.titleLabel')}</label>
<input id="g-share-title" type="text" maxlength={TITLE_MAX} bind:value={title} />
<p class="muted small">{t('share.titleHint')}</p>
<div class="row">
  <span class="field">
    <label for="g-share-from">{t('valid.from')}</label>
    <input id="g-share-from" type="date" min={todayIso()} bind:value={validFrom} />
  </span>
  <span class="field">
    <label for="g-share-days">{t('share.validity')}</label>
    <ValiditySelect id="g-share-days" label={t('share.validity')} bind:choice={validity} bind:date={validDate} />
  </span>
</div>
{#if !spanOk(validFrom, endDay(validity, validDate))}<p class="err small">{t('valid.beforeStart')}</p>{/if}
<label class="swRow">
  <span>{t('share.download')}</span>
  <input type="checkbox" class="sw" role="switch" bind:checked={download} />
</label>
<p class="muted small">{t('share.downloadHint')}</p>
<label class="swRow">
  <span>{t('share.photos')}</span>
  <input type="checkbox" class="sw" role="switch" bind:checked={photos} />
</label>
<p class="muted small">{t('share.photosHint')}</p>
<label class="swRow">
  <span>{t('share.metadata')}</span>
  <input type="checkbox" class="sw" role="switch" bind:checked={metadata} />
</label>
<p class="muted small">{t('share.metadataHint')}</p>
<label class="swRow">
  <span>{t('share.password')}</span>
  <input type="checkbox" class="sw" role="switch" bind:checked={pwOn} />
</label>
{#if pwOn}
  <input type="password" class="pwNew" autocomplete="new-password" maxlength={PASSWORD_MAX} placeholder={t('share.passwordPlaceholder')} aria-label={t('share.passwordPlaceholder')} bind:value={password} />
{/if}
<p class="muted small">{t('share.passwordHint')}</p>
<div class="btnRow mt">
  <button type="button" class="btn primary" disabled={busy || !validityBody(validity, validDate) || !newOk} onclick={create}>{t('share.create')}</button>
</div>

{#if error}<p class="err">{error}</p>{/if}

<h3 class="paneSection">{t('share.active')}</h3>
{#if !list.length}
  <p class="muted">{t('share.none')}</p>
{:else}
  {#each list as s (s.token)}
    <div class="link">
      <strong>{s.title || defaultTitle || t('share.untitled')}</strong>
      <span class="muted small">{t('share.created', { date: formatDate(s.created_at) })} · {untilText(s)}</span>
      {#if s.url}
        <div class="urlRow">
          <input type="text" readonly value={s.url} onfocus={(e) => e.currentTarget.select()} aria-label={t('share.link')} />
          <CopyLink url={s.url} done={copied === s.token} />
        </div>
        <div class="btnRow">
          <a class="btn" href={s.url} target="_blank" rel="noopener">{t('share.open')}</a>
        </div>
        <QrSection url={s.url} name={s.title || defaultTitle || 'Face-Timelapse'} off={!!s.expired || s.active === false} />
      {:else}
        <p class="muted small">{t('share.noUrlLink')}</p>
      {/if}
      <label class="swRow">
        <span>{t('share.on')}</span>
        <input type="checkbox" class="sw" role="switch" checked={s.active !== false} disabled={busy} onchange={(e) => toggleActive(s, e.currentTarget.checked)} />
      </label>
      {#if s.active === false}<p class="muted small">{t('share.offHint')}</p>{/if}
      <div class="swRow"><span>{t('share.likesLabel')}</span><span class="muted">{t('share.likesValue', { n: s.likes ?? 0 })}</span></div>
      <PasswordSwitch share={s} disabled={busy} {run} />
      <label class="swRow">
        <span>{t('share.download')}</span>
        <input type="checkbox" class="sw" role="switch" checked={!!s.download} disabled={busy} onchange={(e) => toggleDownload(s, { download: e.currentTarget.checked })} />
      </label>
      <label class="swRow">
        <span>{t('share.photos')}</span>
        <input type="checkbox" class="sw" role="switch" checked={!!s.photos} disabled={busy} onchange={(e) => toggleDownload(s, { photos: e.currentTarget.checked })} />
      </label>
      <label class="swRow">
        <span>{t('share.metadata')}</span>
        <input type="checkbox" class="sw" role="switch" checked={s.metadata !== false} disabled={busy} onchange={(e) => toggleDownload(s, { metadata: e.currentTarget.checked })} />
      </label>
      <p class="muted small">{t('share.metadataBurned')}</p>
      <div class="row">
        <input type="date" min={todayIso()} aria-label={t('valid.from')} title={t('valid.from')} value={changeOf(s).from} onchange={(e) => setChange(s, 'from', e.currentTarget.value)} />
        <ValiditySelect label={t('share.validity')} bind:choice={() => changeOf(s).choice, (v) => setChange(s, 'choice', v)} bind:date={() => changeOf(s).date, (v) => setChange(s, 'date', v)} />
        <button type="button" class="btn" disabled={busy || !validityBody(changeOf(s).choice, changeOf(s).date) || !linkOk(s)} onclick={() => extend(s)}>{t('share.setValidity')}</button>
        <button type="button" class="btn danger" disabled={busy} onclick={() => revoke(s)}>{t('share.revoke')}</button>
      </div>
      {#if !linkOk(s)}<p class="err small">{t('valid.beforeStart')}</p>{/if}
    </div>
  {/each}
{/if}

<p class="muted small mt">{t('share.privacy')}</p>

<style>
  .notice {
    border: 1px solid var(--border, #4446);
    border-radius: 8px;
    padding: 10px 12px;
    margin: 8px 0 4px;
  }
  .notice p {
    margin: 0 0 6px;
  }
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
  }
  .row input,
  .row select {
    flex: 1 1 140px;
    min-width: 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    flex: 1 1 140px;
    min-width: 0;
  }
  .field input {
    flex: none;
  }
  .link {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 0;
    border-top: 1px solid var(--border, #4446);
  }
  .link:first-of-type {
    border-top: 0;
  }
  .link input {
    width: 100%;
    box-sizing: border-box;
  }
  .urlRow {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .urlRow input {
    flex: 1 1 auto;
    min-width: 0;
  }
  .err {
    color: var(--err);
  }
  .pwNew {
    width: 100%;
    box-sizing: border-box;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
  }
</style>
