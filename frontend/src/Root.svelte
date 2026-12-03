<script>
  // Chooses between the classic single-page view (App.svelte, unchanged)
  // and the guided process view with Mosaik-style panels.
  import App from './App.svelte';
  import GuidedApp from './lib/guided/GuidedApp.svelte';
  import VersionBadge from './lib/components/VersionBadge.svelte';
  import ProfileButton from './lib/ProfileButton.svelte';
  import { STORAGE_KEYS } from './lib/constants.js';
  import { hpPage } from './lib/umami.js';

  function loadView() {
    try {
      // Guided is the default; classic only if the user explicitly chose it
      return localStorage.getItem(STORAGE_KEYS.view) === 'classic' ? 'classic' : 'guided';
    } catch {
      return 'guided';
    }
  }

  let view = $state(loadView());

  // Statistics: the classic view is one area; the guided one reports its panes
  $effect(() => {
    if (view === 'classic') hpPage('klassisch');
  });

  function setView(next) {
    view = next;
    try {
      localStorage.setItem(STORAGE_KEYS.view, next);
    } catch {
      // Ignore storage errors, the choice just isn't remembered
    }
    window.scrollTo(0, 0);
  }
</script>

{#if view === 'guided'}
  <GuidedApp onswitch={setView} />
{:else}
  <nav class="view-switch" aria-label="View">
    <VersionBadge />
    <!-- Guided or classic lives in the profile menu, as in Reels -->
    <ProfileButton settings={false} view="classic" onview={setView} />
  </nav>
  <App />
{/if}

<style>
  .view-switch {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 0.5rem;
    max-width: 800px;
    margin: 0 auto;
    padding: 0.75rem 2rem 0;
    font-size: 0.8rem;
    color: #888;
  }
</style>
