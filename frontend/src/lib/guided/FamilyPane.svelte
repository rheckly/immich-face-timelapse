<script>
  import { t, has } from './i18n.svelte.js';
  import { theme } from '../theme.svelte.js';
  // Family switcher (Mosaik decision 21): the other Immich services from
  // family.json. Per row the icon of the target (light/dark by theme, else
  // the first letter), the name and the action as a link; the own service
  // stands with "You are here", without a link.
  let { family } = $props();
  let broken = $state({}); // ids whose icon did not load
  const letter = (name) => (name.replace(/^immich\s+/i, '')[0] || '?').toUpperCase();
  const action = (s) => (s.id === family.self ? t('family.here') : has(`family.new.${s.id}`) ? t(`family.new.${s.id}`) : t('family.newOther'));
</script>

<p class="muted famIntro">{t('family.intro')}</p>
{#each family.services as s (s.id)}
  <svelte:element this={s.id === family.self ? 'div' : 'a'} class="famRow" class:on={s.id === family.self} href={s.id === family.self ? undefined : s.url + s.new_path}>
    <span class="famIcon">
      {#if broken[s.id]}
        <span class="famLetter">{letter(s.name)}</span>
      {:else}
        <img alt="" src={`${s.url}/brand/icon-${s.id}-${theme.dark ? 'dark' : 'light'}.svg`} onerror={() => (broken = { ...broken, [s.id]: true })} />
      {/if}
    </span>
    <span class="famText">
      <strong>{s.name}</strong>
      <span class="famSub">{action(s)}</span>
    </span>
    {#if s.id !== family.self}<span class="famGo" aria-hidden="true">›</span>{/if}
  </svelte:element>
{/each}
