<script>
  import { t } from './i18n.svelte.js';
  import { theme } from '../theme.svelte.js';
  // Family switcher (Mosaik decision 21, decision 41): the Immich services
  // from family.json. Each row looks like the brand at the top left: icon of
  // the target (light/dark by theme, else the first letter), name and the
  // English claim (never translated), as a deep link to its create page; the
  // own service stands framed in the accent with "You are here", without a link.
  let { family } = $props();
  // Used when family.json has no "claim" (names.md, chapter 1)
  const CLAIMS = {
    mosaik: 'Photo mosaics from your Immich library',
    collage: 'Photo collages from your Immich library',
    timelapse: 'Face timelapses from your Immich library',
    reels: 'Short films from your Immich library',
    smart: 'Share your moments',
  };
  const claim = (s) => s.claim || CLAIMS[s.id] || '';
  let broken = $state({}); // ids whose icon did not load
  const letter = (name) => (name.replace(/^immich\s+/i, '')[0] || '?').toUpperCase();
  // Decision 44: how another service opens (Smart Albums sets it for the whole
  // family). "same" is the plain link; modifier and middle clicks stay with the browser.
  const FEATURES = { tab: 'noopener', window: 'noopener,popup,width=1280,height=860' };
  function open(e, url) {
    const features = FEATURES[family.openMode];
    if (!features || e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    window.open(url, '_blank', features);
  }
</script>

<p class="muted famIntro">{t('family.intro')}</p>
{#each family.services as s (s.id)}
  <svelte:element this={s.id === family.self ? 'div' : 'a'} class="famRow" class:on={s.id === family.self} href={s.id === family.self ? undefined : s.url + s.new_path} onclick={s.id === family.self ? undefined : (e) => open(e, s.url + s.new_path)}>
    <span class="famIcon">
      {#if broken[s.id]}
        <span class="famLetter">{letter(s.name)}</span>
      {:else}
        <img alt="" src={`${s.url}/brand/icon-${s.id}-${theme.dark ? 'dark' : 'light'}.svg`} onerror={() => (broken = { ...broken, [s.id]: true })} />
      {/if}
    </span>
    <span class="famText">
      <strong>{s.name}</strong>
      {#if claim(s)}<span class="famSub">{claim(s)}</span>{/if}
    </span>
    {#if s.id === family.self}<span class="famHere">{t('family.here')}</span>{:else}<span class="famGo" aria-hidden="true">›</span>{/if}
  </svelte:element>
{/each}
