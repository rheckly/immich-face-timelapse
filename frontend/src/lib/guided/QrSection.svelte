<script>
  // QR code of a shared link (design 80, as Puzzle): white, 180 px, quiet
  // zone of 4 modules, made in the browser. Below it "Download QR code"
  // (SVG, file name "<work>-qr.svg"). Expired or switched off: grey with a hint.
  import { t } from './i18n.svelte.js';
  import { qrSvgText } from './qr.js';
  import { hpTrack } from '../umami.js';

  let { url, name = 'Face-Timelapse', off = false } = $props();

  let svg = $derived(url ? qrSvgText(url) : null);
  const fileName = () =>
    (String(name)
      .normalize('NFKD')
      .replace(/[̀-ͯ]/g, '')
      .replace(/[^A-Za-z0-9_-]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'Face-Timelapse') + '-qr.svg';

  function download() {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
    a.download = fileName();
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    // Statistics: the QR code is always shown, so its download counts as sharing
    hpTrack('Geteilt', { quelle: 'app', art: 'qr' });
  }
</script>

{#if svg}
  <div class="qrBox">
    <strong class="small">{t('share.qr')}</strong>
    <!-- eslint-disable-next-line svelte/no-at-html-tags -- made here from the link, no outside text -->
    <div class="qrImg" class:off role="img" aria-label={t('share.qr')}>{@html svg}</div>
    {#if off}<p class="muted small">{t('share.qrOff')}</p>{/if}
    <button type="button" class="btn" onclick={download}>{t('share.qrDownload')}</button>
  </div>
{/if}

<style>
  .qrBox {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
  }
  .qrImg {
    width: 180px;
    height: 180px;
    background: #fff;
    border-radius: 6px;
    line-height: 0;
  }
  .qrImg :global(svg) {
    width: 100%;
    height: 100%;
  }
  .qrImg.off {
    filter: grayscale(1);
    opacity: 0.35;
  }
</style>
