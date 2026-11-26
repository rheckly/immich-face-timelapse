<script>
  // Columns of the statistics (port of stBars of Smart Albums 1.0.135):
  // nice axis steps, 2-px gap up to 60 columns, rounded top, tooltip.
  import { fmt } from './stats.svelte.js';

  /** buckets: [{label, long, value}] */
  let { buckets = [], color = 'var(--accent)', height = 190, unit = '', label = '' } = $props();

  let W = $state(0);
  let tip = $state(null);
  let tipEl = $state();
  let pos = $state({ x: 0, y: 0 });

  // Like stTipShow: right of the pointer, above it when there is no room
  $effect(() => {
    if (!tip || !tipEl) return;
    const w = tipEl.offsetWidth;
    const h = tipEl.offsetHeight;
    const y = tip.y + 14;
    pos = {
      x: Math.min(tip.x + 14, window.innerWidth - w - 8),
      y: y + h > window.innerHeight ? tip.y - h - 10 : y,
    };
  });

  const pl = 34;
  const pb = 22;
  const pt = 6;

  function niceStep(m) {
    const p = 10 ** Math.floor(Math.log10(m));
    const f = m / p;
    return Math.max(1, (f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10) * p);
  }

  const g = $derived.by(() => {
    const n = buckets.length;
    if (!W || !n) return null;
    const max = Math.max(1, ...buckets.map((b) => b.value));
    const step = niceStep(max / 4);
    const top = step * 4;
    const iw = W - pl - 4;
    const ih = height - pb - pt;
    const gap = n > 60 ? 0 : 2;
    const slot = iw / n;
    const bw = Math.max(1, slot - gap);
    // Axis labels: every nth column, fewer on narrow screens
    const every = Math.ceil(n / (W < 500 ? 4 : 7));
    return {
      lines: [0, 1, 2, 3, 4].map((i) => ({ y: pt + ih - (ih * i) / 4, v: Math.round((top * i) / 4) })),
      bars: buckets.map((b, i) => {
        const h = top ? (ih * b.value) / top : 0;
        const x = pl + i * slot + gap / 2;
        return { ...b, x, w: bw, h, y: pt + ih - h, r: Math.min(4, bw / 2, h), hx: pl + i * slot, hw: slot, show: i % every === 0 };
      }),
      base: pt + ih,
    };
  });

  /** Column path with a rounded top only. */
  function path(b) {
    const { x, y, w, h, r } = b;
    if (h <= 0) return '';
    return `M${x},${y + h}V${y + r}Q${x},${y} ${x + r},${y}H${x + w - r}Q${x + w},${y} ${x + w},${y + r}V${y + h}Z`;
  }

  function move(e, b) {
    if (!tip) pos = { x: e.clientX + 14, y: e.clientY + 14 };
    tip = { x: e.clientX, y: e.clientY, b };
  }
</script>

<div class="bars" bind:clientWidth={W}>
  {#if g}
    <svg width={W} {height} role="img" aria-label={label}>
      {#each g.lines as l}
        <line x1={pl} x2={W - 4} y1={l.y} y2={l.y} stroke="var(--grid)" />
        <text class="ax" x={pl - 6} y={l.y + 4} text-anchor="end">{fmt(l.v)}</text>
      {/each}
      <line x1={pl} x2={W - 4} y1={g.base} y2={g.base} stroke="var(--line)" />
      {#each g.bars as b}
        {#if b.h > 0}<path d={path(b)} fill={color} />{/if}
        {#if b.show}<text class="ax" x={b.x + b.w / 2} y={height - 6} text-anchor="middle">{b.label}</text>{/if}
        <rect
          x={b.hx}
          y={pt}
          width={b.hw}
          height={g.base - pt}
          fill="transparent"
          role="presentation"
          onmousemove={(e) => move(e, b)}
          onmouseleave={() => (tip = null)}
        />
      {/each}
    </svg>
  {/if}
</div>
{#if tip}
  <div class="stTip" bind:this={tipEl} style:left="{pos.x}px" style:top="{pos.y}px" translate="no">
    <b>{tip.b.long}</b>
    <div class="r"><span>{unit}</span><b class="v">{fmt(tip.b.value)}</b></div>
  </div>
{/if}

<style>
  .bars {
    width: 100%;
  }
  svg {
    display: block;
  }
  .ax {
    fill: var(--muted);
    font-size: 11px;
  }
  .stTip {
    position: fixed;
    pointer-events: none;
    background: var(--card);
    color: var(--text);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 6px 9px;
    font-size: 12px;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.15);
    z-index: 60;
    min-width: 130px;
  }
  .stTip b {
    display: block;
    margin-bottom: 3px;
  }
  .stTip .v {
    margin: 0;
  }
  .stTip .r {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
</style>
