<script>
  // Profile circle at the right end of the header, always there (family rule,
  // Mosaik decision 20 of 15.11.2026). It replaces the sun/moon button and the
  // EN|DE switch: appearance and language sit in the menu. Pattern and look
  // copied from Mosaik app/profile.js.
  // - With login (LOGIN_PASSWORD): initials of LOGIN_NAME ("Jane Doe" -> JD),
  //   else the first letter of LOGIN_USER. Menu: name, "Signed in as …",
  //   service, appearance, language, line, "Sign out".
  // - Without login: the service letter F on the accent, menu with appearance
  //   and language only.
  // Appearance and language are segment rows: the active choice is filled
  // (aria-pressed), a click works at once and the menu stays open. Without an
  // own theme choice the system counts and no appearance is marked.
  // settings={false} (classic view): without the appearance and language rows.
  // view/onview: the row "View" (Guided | Classic) after the language, as in
  // Reels: a legacy choice that will go, so it sits here and not among the
  // steps. A click switches and closes the menu. It shows in both views.
  import { onMount } from 'svelte';
  import { getSession, logout } from './auth.js';
  import { t, i18n, setLang } from './guided/i18n.svelte.js';
  import { theme, setTheme } from './theme.svelte.js';
  import de from './guided/texts.de.js';
  import en from './guided/texts.en.js';

  let { settings = true, view = null, onview = null } = $props();

  const VIEWS = ['guided', 'classic'];

  const LETTER = 'F';
  const SERVICE = 'Face-Timelapse';
  // Every language in itself, German first like Mosaik
  const LANG_OPTIONS = [
    { value: 'de', text: de['lang.de'] },
    { value: 'en', text: en['lang.en'] },
  ];

  let session = $state(null);
  let loaded = $state(false);
  let open = $state(false);
  let root = $state();
  let button = $state();
  let menu = $state();

  onMount(() => {
    getSession()
      .then((s) => (session = s))
      .finally(() => (loaded = true));
  });

  /** "Jane Doe" -> "JD", "Anna" -> "A"; without a name the first letter of the user. */
  function initials(name, user) {
    const words = String(name || '').trim().split(/\s+/).filter(Boolean);
    const first = (s) => ([...s][0] || '').toUpperCase();
    if (words.length > 1) return first(words[0]) + first(words[words.length - 1]);
    if (words.length === 1) return first(words[0]);
    return first(String(user || '')) || '?';
  }

  let signedIn = $derived(!!(session?.enabled && session.user));
  let name = $derived(session?.name || session?.user || '');
  let letters = $derived(signedIn ? initials(session.name, session.user) : LETTER);
  let what = $derived(t(signedIn ? 'profile.menu' : 'profile.settings', { name }));
  let shown = $derived(settings || signedIn || !!onview);

  const items = () => Array.from(menu?.querySelectorAll('button') ?? []);

  async function focusFirst() {
    await Promise.resolve();
    const all = items();
    (all.find((b) => b.getAttribute('aria-pressed') === 'true') || all[0])?.focus();
  }

  function toggle() {
    open = !open;
    if (open) focusFirst();
  }

  function close(focusButton = false) {
    if (!open) return;
    open = false;
    if (focusButton) button?.focus();
  }

  function onButtonKeydown(e) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      open = true;
      focusFirst();
    }
  }

  // Arrow keys: left/right inside a segment, up/down through all buttons, Home/End
  function onMenuKeydown(e) {
    const all = items();
    const now = document.activeElement;
    const i = all.indexOf(now);
    if (i < 0) return;
    let next = null;
    if (e.key === 'ArrowDown') next = all[(i + 1) % all.length];
    else if (e.key === 'ArrowUp') next = all[(i - 1 + all.length) % all.length];
    else if (e.key === 'ArrowRight') next = now.nextElementSibling;
    else if (e.key === 'ArrowLeft') next = now.previousElementSibling;
    else if (e.key === 'Home') next = all[0];
    else if (e.key === 'End') next = all[all.length - 1];
    if (next && next.tagName === 'BUTTON') {
      e.preventDefault();
      next.focus();
    }
  }

  function onFocusOut(e) {
    if (e.relatedTarget && root && !root.contains(e.relatedTarget)) close();
  }

  function onWindowClick(e) {
    if (open && root && !root.contains(e.target)) close();
  }

  function onWindowKeydown(e) {
    if (open && e.key === 'Escape') {
      e.stopPropagation();
      close(true);
    }
  }
</script>

<svelte:window onclick={onWindowClick} onkeydowncapture={onWindowKeydown} />

{#if shown}
  <!-- Until the session is known the place stays reserved but empty, so the circle does not jump from F to the initials -->
  <div class="profile" class:pending={!loaded} bind:this={root} onfocusout={onFocusOut}>
    <button
      type="button"
      class="avatar"
      bind:this={button}
      aria-haspopup="true"
      aria-expanded={open}
      aria-controls="profileMenu"
      title={what}
      aria-label={signedIn ? `${what}: ${name}` : what}
      onclick={toggle}
      onkeydown={onButtonKeydown}>{letters}</button
    >
    {#if open}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div id="profileMenu" class="menu" role="group" aria-label={what} bind:this={menu} onkeydown={onMenuKeydown}>
        {#if signedIn}
          <div class="who">
            <span class="avatar big" aria-hidden="true">{letters}</span>
            <div>
              <div class="name">{name}</div>
              <div class="sub">{t('profile.signedInAs', { user: session.user })}<br />{SERVICE}</div>
            </div>
          </div>
        {/if}
        {#if settings}
          <div class="row">
            <span class="label" id="pmTheme">{t('profile.appearance')}</span>
            <div class="seg" role="group" aria-labelledby="pmTheme">
              <button type="button" aria-pressed={theme.choice === 'light'} onclick={() => setTheme('light')}
                >{t('profile.light')}</button
              >
              <button type="button" aria-pressed={theme.choice === 'dark'} onclick={() => setTheme('dark')}
                >{t('profile.dark')}</button
              >
            </div>
          </div>
          <div class="row">
            <span class="label" id="pmLang">{t('lang.label')}</span>
            <div class="seg" role="group" aria-labelledby="pmLang">
              {#each LANG_OPTIONS as o (o.value)}
                <button type="button" lang={o.value} aria-pressed={i18n.lang === o.value} onclick={() => setLang(o.value)}
                  >{o.text}</button
                >
              {/each}
            </div>
          </div>
        {/if}
        {#if onview}
          <div class="row">
            <span class="label" id="pmView">{t('view.title')}</span>
            <div class="seg" role="group" aria-labelledby="pmView">
              {#each VIEWS as v (v)}
                <button
                  type="button"
                  aria-pressed={view === v}
                  onclick={() => {
                    close();
                    if (view !== v) onview(v);
                  }}>{t('view.' + v)}</button
                >
              {/each}
            </div>
          </div>
        {/if}
        {#if signedIn}
          {#if settings || onview}<div class="line"></div>{/if}
          <button type="button" class="item" onclick={logout}>
            <svg viewBox="0 0 24 24" aria-hidden="true"
              ><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" /><path d="M16 17l5-5-5-5" /><path d="M21 12H9" /></svg
            ><span>{t('profile.logout')}</span>
          </button>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .profile {
    position: relative;
    display: flex;
    flex: none;
    margin-left: auto;
    --pm-shadow: rgba(0, 0, 0, 0.6);
  }
  :global(:root[data-theme='light']) .profile {
    --pm-shadow: rgba(0, 0, 0, 0.18);
  }
  .profile.pending {
    visibility: hidden;
  }
  .avatar {
    width: 40px;
    height: 40px;
    min-width: 0;
    border-radius: 50%;
    display: grid;
    place-items: center;
    padding: 0;
    margin: 0;
    font: 600 14px system-ui, sans-serif;
    color: var(--on-accent, #111);
    background: var(--accent, #6db3d6);
    border: 2px solid transparent;
    cursor: pointer;
  }
  .avatar[aria-expanded='true'],
  .avatar:focus-visible {
    outline: none;
    box-shadow:
      0 0 0 2px var(--card, #222528),
      0 0 0 4px var(--accent, #6db3d6);
  }
  .avatar.big {
    width: 44px;
    height: 44px;
    font-size: 15px;
    border: 0;
    cursor: default;
    flex: none;
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 10px);
    width: 280px;
    max-width: calc(100vw - 16px);
    background: var(--card, #222528);
    color: var(--text, #e8e8e6);
    border: 1px solid var(--line, #3a3e42);
    border-radius: 12px;
    box-shadow: 0 12px 40px var(--pm-shadow);
    padding: 8px;
    z-index: 50;
    text-align: left;
    font: 15px/1.4 system-ui, -apple-system, 'Segoe UI', sans-serif;
  }
  .who {
    display: flex;
    gap: 12px;
    align-items: center;
    padding: 10px 10px 14px;
    border-bottom: 1px solid var(--line, #3a3e42);
    margin-bottom: 4px;
  }
  .name {
    font-weight: 700;
    font-size: 16px;
    overflow-wrap: anywhere;
  }
  .sub {
    font-size: 13px;
    color: var(--muted, #999);
    line-height: 1.4;
    overflow-wrap: anywhere;
  }
  .row {
    padding: 6px 10px 8px;
  }
  .label {
    display: block;
    font-size: 13px;
    color: var(--muted, #999);
    margin-bottom: 4px;
  }
  .seg {
    display: flex;
    height: 30px;
    border: 1px solid var(--line, #3a3e42);
    border-radius: 6px;
    overflow: hidden;
  }
  .seg button {
    flex: 1 1 0;
    min-width: 0;
    height: auto;
    margin: 0;
    padding: 0 8px;
    border: 0;
    border-radius: 0;
    font: 13px system-ui, -apple-system, 'Segoe UI', sans-serif;
    color: var(--text, #e8e8e6);
    background: var(--bg, #17191b);
    cursor: pointer;
  }
  .seg button + button {
    border-left: 1px solid var(--line, #3a3e42);
  }
  .seg button:hover {
    background: color-mix(in srgb, var(--accent, #6db3d6) 12%, var(--bg, #17191b));
  }
  .seg button[aria-pressed='true'] {
    background: var(--accent, #6db3d6);
    color: var(--on-accent, #111);
    font-weight: 600;
  }
  .seg button:focus-visible {
    outline: 2px solid var(--accent, #6db3d6);
    outline-offset: -2px;
  }
  .seg button[aria-pressed='true']:focus-visible {
    outline-color: var(--on-accent, #111);
    outline-offset: -4px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-width: 0;
    height: auto;
    margin: 0;
    padding: 10px 12px;
    border-radius: 8px;
    font: 15px system-ui, -apple-system, 'Segoe UI', sans-serif;
    color: var(--text, #e8e8e6);
    background: none;
    border: 2px solid transparent;
    cursor: pointer;
    text-align: left;
  }
  .item:hover,
  .item:focus {
    outline: none;
    background: color-mix(in srgb, var(--accent, #6db3d6) 10%, transparent);
    border-color: var(--accent, #6db3d6);
  }
  .item svg {
    width: 18px;
    height: 18px;
    flex: none;
    stroke: currentColor;
    fill: none;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .line {
    border-top: 1px solid var(--line, #3a3e42);
    margin: 6px 0;
  }
</style>
