<script>
  import { t, fmt } from './i18n.svelte.js';
  import { formatDuration } from './config.js';
  import { API } from '../constants.js';

  let { config = $bindable(), music, loading = false, error = null, onrefresh } = $props();

  const ACCEPT = '.mp3,.m4a,.aac,.wav,.flac,.ogg,.opus,audio/*';

  let tracks = $derived(config.video.music_tracks ?? []);
  let missing = $derived(music.available ? tracks.filter((n) => !music.tracks.some((t) => t.name === n)) : []);
  let totalSecs = $derived(
    tracks.reduce((sum, n) => sum + (music.tracks.find((t) => t.name === n)?.duration_secs ?? 0), 0)
  );

  // Search: every word must appear in the file name; chosen tracks always stay visible
  let query = $state('');
  let words = $derived(query.toLowerCase().split(/\s+/).filter(Boolean));
  let shown = $derived(
    words.length === 0
      ? music.tracks
      : music.tracks.filter((tr) => tracks.includes(tr.name) || words.every((w) => tr.name.toLowerCase().includes(w)))
  );

  function toggleTrack(name) {
    config.video.music_tracks = tracks.includes(name) ? tracks.filter((t) => t !== name) : [...tracks, name];
  }

  // Upload: each file is sent as the request body; uploaded tracks are chosen right away
  let fileInput = $state();
  let uploading = $state('');
  let uploadMsg = $state({ ok: '', err: '' });

  async function upload(files) {
    const list = [...(files ?? [])];
    if (list.length === 0) return;
    const done = [];
    const errors = [];
    for (const file of list) {
      uploading = file.name;
      try {
        const res = await fetch(`${API.music}/${encodeURIComponent(file.name)}`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/octet-stream' },
          body: file,
        });
        if (!res.ok) throw new Error((await res.text()) || `HTTP ${res.status}`);
        done.push(file.name);
      } catch (e) {
        errors.push(`${file.name}: ${e.message}`);
      }
    }
    uploading = '';
    if (fileInput) fileInput.value = '';
    if (done.length) config.video.music_tracks = [...tracks, ...done.filter((n) => !tracks.includes(n))];
    uploadMsg = { ok: done.length ? t('music.uploaded', { n: done.length }) : '', err: errors.join(' · ') };
    if (done.length) onrefresh?.();
  }

  let dragOver = $state(false);
  function onDrop(e) {
    e.preventDefault();
    dragOver = false;
    upload(e.dataTransfer?.files);
  }

  // Listening (Z7): one track at a time; the same ▶ stops it and hides the player
  let playing = $state(null);
  const audioUrl = (name) => `${API.music}/${encodeURIComponent(name)}`;
  function togglePlay(name) {
    playing = playing === name ? null : name;
  }
  // A track that is gone after a refresh stops playing
  $effect(() => {
    if (playing && !music.tracks.some((tr) => tr.name === playing)) playing = null;
  });
</script>

<div
  class="musicPane"
  class:dragOver
  role="group"
  aria-label={t('music.title')}
  ondragover={(e) => {
    if (!music.available) return;
    e.preventDefault();
    dragOver = true;
  }}
  ondragleave={() => (dragOver = false)}
  ondrop={onDrop}
>
  <div class="musicTools">
    <input type="search" placeholder={t('music.search')} aria-label={t('music.search')} bind:value={query} disabled={!music.available} />
    <button type="button" onclick={onrefresh} disabled={loading}>{loading ? t('common.loading') : t('music.refresh')}</button>
  </div>

  {#if playing}
    <div class="player" role="region" aria-label={t('music.player')}>
      <p class="small">{t('music.playing', { name: playing })}</p>
      {#key playing}
        <!-- svelte-ignore a11y_media_has_caption -->
        <audio controls autoplay src={audioUrl(playing)}></audio>
      {/key}
    </div>
  {/if}

  {#if error}
    <p class="err">{error}</p>
  {:else if loading && music.tracks.length === 0}
    <p class="muted" role="status">{t('common.loading')}</p>
  {:else if !music.available}
    <p class="muted">{t('music.noFolder')} <code>/app/music</code>.</p>
  {:else if music.tracks.length === 0}
    <p class="muted">{t('music.noFiles')}</p>
  {:else}
    {#if words.length > 0}
      <p class="muted">{t('music.found', { n: fmt(shown.length), total: fmt(music.tracks.length) })}</p>
    {/if}
    <ul class="tracks" aria-label={t('music.list')}>
      {#each shown as track (track.name)}
        {@const order = tracks.indexOf(track.name)}
        {@const on = playing === track.name}
        <li class:picked={order >= 0}>
          <input type="checkbox" checked={order >= 0} aria-label={t('music.pick', { name: track.name })} onchange={() => toggleTrack(track.name)} />
          <span class="order" aria-hidden="true">{order >= 0 && tracks.length > 1 ? order + 1 : ''}</span>
          <span class="name" title={track.name}>{track.name}</span>
          <span class="dur">{formatDuration(track.duration_secs)}</span>
          <button
            type="button"
            class="play"
            class:on
            aria-pressed={on}
            aria-label={t(on ? 'music.stop' : 'music.play', { name: track.name })}
            onclick={() => togglePlay(track.name)}>▶</button
          >
        </li>
      {:else}
        <li class="muted empty">{t('music.noMatch')}</li>
      {/each}
    </ul>
  {/if}

  {#if tracks.length > 0}
    <p class="muted">{t('music.length', { len: formatDuration(totalSecs) })} · {t('music.intro')}</p>
  {/if}

  {#if missing.length > 0}
    <p class="err">
      {t('music.missing')} {missing.join(', ')}
      <button type="button" onclick={() => (config.video.music_tracks = tracks.filter((n) => !missing.includes(n)))}>{t('common.remove')}</button>
    </p>
  {/if}

  {#if music.available}
    <div class="uploadRow">
      <button type="button" onclick={() => fileInput?.click()} disabled={!!uploading}>
        {uploading ? t('music.uploading') : t('music.upload')}
      </button>
      <input bind:this={fileInput} type="file" accept={ACCEPT} multiple hidden onchange={(e) => upload(e.currentTarget.files)} />
    </div>
    {#if uploading}<p class="muted" role="status">{t('music.uploadingFile', { name: uploading })}</p>{/if}
    {#if uploadMsg.ok}<p class="muted" role="status">{uploadMsg.ok}</p>{/if}
    {#if uploadMsg.err}<p class="err" role="alert">{uploadMsg.err}</p>{/if}
    <p class="muted">{t('music.source')}</p>
  {/if}

  <p class="muted">{t('music.lengthWhere')}</p>
</div>

<style>
  .musicPane {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 4px;
    margin: -4px;
    border: 1px dashed transparent;
    border-radius: 8px;
  }
  .musicPane.dragOver {
    border-color: var(--accent);
  }
  .musicPane > p {
    margin: 0;
  }
  .musicTools {
    display: flex;
    gap: 8px;
  }
  .musicTools input[type='search'] {
    flex: 1;
    min-width: 0;
  }
  /* The player stays in view while the list scrolls */
  .player {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 4px 0 6px;
    background: var(--card);
  }
  .player p {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .player audio {
    width: 100%;
  }
  .tracks {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .tracks li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  .tracks li.empty {
    border: 0;
    padding: 0;
  }
  .order {
    width: 1.25em;
    text-align: right;
    font-variant-numeric: tabular-nums;
    font-size: 13px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dur {
    font-size: 13px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .play {
    padding: 3px 10px;
    line-height: 1.2;
  }
  /* The playing row: filled, as decided in Z7 */
  .play.on {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
</style>
