<script>
  // Switch "Passwort geschützt" of an existing link (design decisions 45 and 49):
  // on opens a field to set the password, off removes it at once; a protected
  // link offers "Passwort ändern". The password itself is never shown again.
  import { t } from './i18n.svelte.js';
  import { setSharePassword, passwordOk, PASSWORD_MAX } from './shares.svelte.js';

  // run(fn): the pane's busy/error wrapper; compact: small controls (overview)
  let { share, disabled = false, run, compact = false } = $props();
  let open = $state(false);
  let text = $state('');
  let on = $derived(!!share.protected || open);

  function toggle(e) {
    text = '';
    if (e.currentTarget.checked) open = true;
    else if (!share.protected) open = false;
    else {
      open = false;
      run(() => setSharePassword(share.token, null));
    }
  }
  function save() {
    const p = text;
    open = false;
    text = '';
    run(() => setSharePassword(share.token, p));
  }
  function key(e) {
    if (e.key === 'Enter' && passwordOk(text)) save();
    else if (e.key === 'Escape') open = false;
  }
</script>

<label class="swRow" class:shareOn={compact}
  ><span>{t('share.password')}</span><input type="checkbox" class="sw" role="switch" checked={on} {disabled} onchange={toggle} /></label
>
{#if open}
  <span class="pwRow" class:compact>
    <!-- svelte-ignore a11y_autofocus -->
    <input type="password" autocomplete="new-password" maxlength={PASSWORD_MAX} placeholder={t('share.passwordPlaceholder')} aria-label={t('share.passwordPlaceholder')} bind:value={text} onkeydown={key} autofocus />
    <button type="button" class="btn primary" disabled={disabled || !passwordOk(text)} onclick={save}>{t('share.passwordSave')}</button>
    <button type="button" class="btn" onclick={() => (open = false)}>{t('common.cancel')}</button>
  </span>
{:else if share.protected}
  <button type="button" class="btn pwChange" class:compact {disabled} onclick={() => ((open = true), (text = ''))}>{t('share.passwordChange')}</button>
{/if}

<style>
  .pwRow {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .pwRow input {
    flex: 1 1 160px;
    min-width: 0;
    box-sizing: border-box;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }
  .pwRow button,
  .pwChange {
    width: auto;
    margin: 0;
  }
  .compact input {
    padding: 2px 6px;
    font-size: 13px;
  }
  .compact button,
  .pwChange.compact {
    padding: 3px 8px;
    font-size: 13px;
  }
  .pwChange:not(.compact) {
    align-self: flex-start;
  }
</style>
