<script>
  // Panel "Statistik" (brief of 25.11.2026): port of the single-brand view of
  // Smart Albums 1.0.135 (stRender), own numbers only. Brand chips, brand
  // comparison, "works and links per month" and storage share bars are left
  // out; "views by weekday" takes the place of the brand comparison.
  import { onMount } from 'svelte';
  import { t, locale } from './i18n.svelte.js';
  import StatsBars from './StatsBars.svelte';
  import { stats, loadStats, fmt, fmtBytes, longDay, addDays, diffDays, sumDays, weekday } from './stats.svelte.js';

  const RANGES = [
    ['7', 'stats.r7'],
    ['30', 'stats.r30'],
    ['365', 'stats.r365'],
    ['all', 'stats.rAll'],
  ];

  let range = $state('30');
  let from = $state('');
  let to = $state('');
  let sort = $state(['v', 'desc']);

  onMount(() => {
    loadStats();
  });

  const D = $derived(stats.data);

  // Period and the previous period of the same length (stSpan)
  const sp = $derived.by(() => {
    if (!D) return null;
    const today = D.today;
    let b = to || today;
    let a = from;
    if (!a) {
      if (range === 'all') {
        a = today;
        for (const l of D.links) {
          for (const d in l.viewDays) if (d < a) a = d;
          for (const d in l.likeDays) if (d < a) a = d;
        }
      } else a = addDays(b, -(+range - 1));
    }
    if (a > b) [a, b] = [b, a];
    const n = diffDays(a, b) + 1;
    const pto = addDays(a, -1);
    return { from: a, to: b, n, pfrom: addDays(pto, -(n - 1)), pto };
  });
  const allT = $derived(range === 'all' && !from);

  // Columns: days up to 62 days, else months (stBuckets)
  const buckets = $derived.by(() => {
    if (!sp) return [];
    const days = [];
    for (let d = sp.from; d <= sp.to; d = addDays(d, 1)) days.push(d);
    const at = (d) => new Date(d + 'T12:00:00Z');
    if (sp.n <= 62)
      return days.map((d) => ({
        k: [d],
        label: at(d).toLocaleDateString(locale(), { day: 'numeric', month: 'numeric', timeZone: 'UTC' }),
        long: longDay(d),
      }));
    const m = new Map();
    for (const d of days) {
      const k = d.slice(0, 7);
      if (!m.has(k)) m.set(k, []);
      m.get(k).push(d);
    }
    return [...m].map(([k, ds]) => ({
      k: ds,
      label: at(k + '-15').toLocaleDateString(locale(), { month: 'short', timeZone: 'UTC' }),
      long: at(k + '-15').toLocaleDateString(locale(), { month: 'long', year: 'numeric', timeZone: 'UTC' }),
    }));
  });

  const sumOf = (src, a, b) => D.links.reduce((s, l) => s + sumDays(l[src], a, b), 0);
  const perBucket = (src) => buckets.map((x) => ({ ...x, value: D.links.reduce((s, l) => s + x.k.reduce((a, d) => a + (l[src][d] || 0), 0), 0) }));

  const R = $derived.by(() => {
    if (!D || !sp) return null;
    const v = sumOf('viewDays', sp.from, sp.to);
    const pv = sumOf('viewDays', sp.pfrom, sp.pto);
    const lk = sumOf('likeDays', sp.from, sp.to);
    const plk = sumOf('likeDays', sp.pfrom, sp.pto);
    const act = D.links.filter((l) => l.active).length;
    const newW = D.works.filter((w) => w.day >= sp.from && w.day <= sp.to).length;
    const vis = new Set();
    for (const l of D.links) for (const d in l.viewDays) if (d >= sp.from && d <= sp.to) vis.add(d);
    const sv = perBucket('viewDays');
    const sl = perBucket('likeDays');
    // Views by weekday, Monday first
    const shortWd = t('stats.wdShort').split(',');
    const longWd = t('stats.wdLong').split(',');
    const wd = shortWd.map((label, i) => ({ label, long: longWd[i], value: 0 }));
    for (const l of D.links)
      for (const [d, n] of Object.entries(l.viewDays)) if (d >= sp.from && d <= sp.to) wd[weekday(d)].value += n;
    return { v, pv, lk, plk, act, newW, days: vis.size, sv, sl, wd };
  });

  // Comparison with the previous period
  function dlt(a, b) {
    if (allT) return { text: t('stats.whole'), cls: '' };
    if (!b) return { text: t('stats.prev0'), cls: '' };
    const p = Math.round(((a - b) / b) * 100);
    return { text: `${p > 0 ? '▲ +' : p < 0 ? '▼ ' : '± '}${p} % ${t('stats.vsPrev')}`, cls: p > 0 ? 'up' : p < 0 ? 'dn' : '' };
  }

  function spark(arr) {
    const w = 120;
    const h = 26;
    const m = Math.max(1, ...arr);
    return arr.map((v, i) => `${((i / (arr.length - 1 || 1)) * w).toFixed(1)},${(h - 2 - (v / m) * (h - 4)).toFixed(1)}`).join(' ');
  }

  // Settings of the active links
  const meters = $derived.by(() => {
    if (!D || !sp) return [];
    const A = D.links.filter((l) => l.active);
    const M = (key, f, base = A) => {
      const c = base.filter(f).length;
      return { key, c, n: base.length, p: base.length ? Math.round((c / base.length) * 100) : 0 };
    };
    const dlA = A.filter((l) => l.dl);
    const list = [M('stats.mDownload', (l) => l.dl), M('stats.mPassword', (l) => l.pw), M('stats.mExpiry', (l) => l.exp)];
    if (A.some((l) => l.video)) list.push(M('stats.mVideo', (l) => l.video));
    list.push(M('stats.mLikes', (l) => l.likes > 0));
    list.push(dlA.length ? M('stats.mDownloads', (l) => sumDays(l.downloadDays, sp.from, sp.to) > 0, dlA) : { key: 'stats.mDownloads', none: true });
    return list;
  });

  // Storage (current state)
  const store = $derived.by(() => {
    if (!D) return null;
    const s = D.storage;
    const big = D.works
      .filter((w) => w.bytes != null)
      .sort((a, b) => b.bytes - a.bytes)
      .slice(0, 5);
    const m = Math.max(1, ...big.map((x) => x.bytes));
    return { s, big, m, avg: s && D.works.length ? s.bytes / D.works.length : null };
  });

  // Most viewed links, sortable
  const top = $derived.by(() => {
    if (!D || !sp) return { rows: [], mv: 1 };
    const [sk, dir] = sort;
    const sg = dir === 'asc' ? 1 : -1;
    const rows = D.links
      .map((l) => ({
        l,
        t: l.title,
        v: sumDays(l.viewDays, sp.from, sp.to),
        lk: sumDays(l.likeDays, sp.from, sp.to),
        tot: l.views,
        last:
          Object.keys(l.viewDays)
            .filter((d) => d <= sp.to)
            .sort()
            .pop() || '',
      }))
      .filter((r) => r.v || r.lk);
    rows.sort((a, b) => (sk === 't' ? sg * a.t.localeCompare(b.t) : sk === 'last' ? sg * a.last.localeCompare(b.last) : sg * (a[sk] - b[sk])) || b.v - a.v);
    const r = rows.slice(0, 10);
    return { rows: r, mv: Math.max(1, ...r.map((x) => x.v)) };
  });

  function sortBy(k) {
    sort = [k, sort[0] === k && sort[1] === 'desc' ? 'asc' : 'desc'];
  }

  function pickRange(r) {
    range = r;
    from = '';
    to = '';
  }
  function onFrom(e) {
    from = e.target.value;
    if (from && !to) to = D?.today || '';
  }
  function onTo(e) {
    to = e.target.value;
    if (to && !from) from = addDays(to, -(+(range === 'all' ? 30 : range) - 1));
  }

  const measured = (iso) =>
    new Date(iso).toLocaleString(locale(), { day: 'numeric', month: 'numeric', hour: '2-digit', minute: '2-digit', timeZone: 'Europe/Zurich' });

  const COLS = [
    ['t', 'Link', ''],
    ['v', 'stats.views', 'num'],
    ['lk', '♥', 'num'],
    ['tot', 'total', 'num hide-s'],
    ['last', 'stats.lastView', 'hide-s'],
  ];
  const colName = (n) => (n.startsWith('stats.') ? t(n) : n);
</script>

<div class="st" id="stats">
  {#if !D}
    {#if stats.error}
      <p class="stEmpty">{t('stats.failed')} <button type="button" onclick={() => loadStats()}>{t('stats.retry')}</button></p>
    {:else}
      <p class="stEmpty">{t('stats.loading')}</p>
    {/if}
  {:else}
    <!-- Filters only once the data is there -->
    <div class="stFilt">
      <div class="seg" role="group" aria-label={t('stats.period')}>
        {#each RANGES as [r, key] (r)}
          <button type="button" class:on={!from && !to && range === r} onclick={() => pickRange(r)}>{t(key)}</button>
        {/each}
      </div>
      <label>{t('stats.from')} <input type="date" value={from} max={D.today} onchange={onFrom} /></label>
      <label>{t('stats.to')} <input type="date" value={to} max={D.today} onchange={onTo} /></label>
    </div>

    <h4>{t('stats.glance')} <small>{longDay(sp.from)} – {longDay(sp.to)}</small></h4>
    <div class="stTiles">
      <div class="stTile">
        <span class="v">{fmt(D.works.length)}</span><span class="l">{t('stats.works')}</span>
        <span class="d">+{fmt(R.newW)} {t('stats.newIn')}</span>
      </div>
      <div class="stTile">
        <span class="v">{fmt(R.act)}</span><span class="l">{t('stats.active')}</span>
        <span class="d">{t('stats.activeD', { total: fmt(D.links.length), off: fmt(D.links.length - R.act) })}</span>
      </div>
      {#each [[R.v, R.pv, 'stats.views', R.sv, 'var(--accent)'], [R.lk, R.plk, '', R.sl, 'var(--like)']] as [cur, prev, key, ser, c], i (i)}
        {@const d = dlt(cur, prev)}
        <div class="stTile">
          <span class="v">{fmt(cur)}</span><span class="l">{key ? t(key) : '♥ Likes'}</span>
          <span class="d {d.cls}">{d.text}</span>
          <svg width="100%" height="26" viewBox="0 0 120 26" preserveAspectRatio="none" aria-hidden="true">
            <polyline points={spark(ser.map((x) => x.value))} fill="none" style:stroke={c} stroke-width="2" vector-effect="non-scaling-stroke" />
          </svg>
        </div>
      {/each}
      <div class="stTile">
        <span class="v">{fmt(R.days)}</span><span class="l">{t('stats.days')}</span>
        <span class="d">{t('stats.daysD', { n: fmt(sp.n), avg: fmt(Math.round(R.v / Math.max(1, R.days))) })}</span>
      </div>
    </div>
    {#if !R.v && !R.lk}<p class="stEmpty">{t('stats.empty')}</p>{/if}

    <div class="stGrid">
      <div class="stCard">
        <h4>{t('stats.perDay')}{#if sp.n > 62}<small>{t('stats.perMonth')}</small>{/if}</h4>
        <StatsBars buckets={R.sv} unit={t('stats.views')} label={t('stats.perDay')} />
      </div>
      <div class="stCard">
        <h4>{t('stats.weekday')}</h4>
        <StatsBars buckets={R.wd} unit={t('stats.views')} label={t('stats.weekday')} />
      </div>
    </div>
    <div class="stGrid">
      <div class="stCard">
        <h4>♥ {t('stats.likesDay')}</h4>
        <StatsBars buckets={R.sl} color="var(--like)" height={150} unit="♥ Likes" label={t('stats.likesDay')} />
      </div>
      <div class="stCard">
        <h4>{t('stats.settings')} <small>{t('stats.active')}</small></h4>
        <div class="stMeters">
          {#each meters as m (m.key)}
            <div class="stMeter">
              <div class="top">
                <span>{t(m.key)}</span>
                <span>{m.none ? '–' : t('stats.meter', { c: fmt(m.c), n: fmt(m.n), p: m.p })}</span>
              </div>
              <div class="trk">{#if !m.none}<span class="fill" style:width="{m.p}%"></span>{/if}</div>
            </div>
          {/each}
        </div>
      </div>
    </div>

    <div class="stCard" style="margin-top:14px">
      <h4>{t('stats.storage')} <small>{t('stats.storageSub')}</small></h4>
      <div class="stStor">
        <div>
          <div class="big">{store.s ? fmtBytes(store.s.bytes) : '–'}</div>
          {#if store.s}
            <div class="muted sm">{t('stats.files', { n: fmt(store.s.files) })}</div>
            {#if store.avg != null}<div class="muted sm">{t('stats.avg', { size: fmtBytes(store.avg) })}</div>{/if}
            <div class="muted xs">{t('stats.asOf', { time: measured(store.s.measured) })}</div>
          {/if}
        </div>
        <div>
          {#if store.big.length}
            <div class="muted xs" style="margin-bottom:2px">{t('stats.largest')}</div>
            {#each store.big as w (w.id)}
              <div class="srow">
                <span class="t" title={w.title}>{w.title || w.id}</span>
                <span class="trk"><span class="fill" style:width="{(w.bytes / store.m) * 100}%"></span></span>
                <span class="n">{fmtBytes(w.bytes)}</span>
              </div>
            {/each}
          {/if}
        </div>
      </div>
    </div>

    <h4>{t('stats.top')} <small>{t('stats.topSub')}</small></h4>
    <div class="stScroll">
      <table>
        <thead>
          <tr>
            {#each COLS as [k, n, c] (k)}
              <th class={c} aria-sort={sort[0] === k ? (sort[1] === 'asc' ? 'ascending' : 'descending') : undefined}>
                <button class="thS" type="button" onclick={() => sortBy(k)}>{colName(n)}<span class="thA" aria-hidden="true">{sort[0] === k ? (sort[1] === 'asc' ? '▲' : '▼') : ''}</span></button>
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each top.rows as r (r.l.id)}
            <tr>
              <td class="lnk" title={r.t}>{r.t}{#if r.l.person}<span class="muted"> · {r.l.person}</span>{/if}</td>
              <td class="num">{fmt(r.v)}<span class="bar" style:width="{Math.round((r.v / top.mv) * 50)}px"></span></td>
              <td class="num">{fmt(r.lk)}</td>
              <td class="num hide-s">{fmt(r.tot)}</td>
              <td class="hide-s">{r.last ? longDay(r.last) : t('stats.never')}</td>
            </tr>
          {:else}
            <tr><td colspan="5" class="muted">{t('stats.empty')}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
    <p class="stFoot">{t('stats.foot', { keep: fmt(D.keep) })}</p>
  {/if}
</div>

<style>
  .st {
    --like: #ff5a6e;
    --grid: #2c2f33;
    /* Breakpoints as in Mosaik #panelStats (700/520 px of the blade);
       the blade itself is up to 1100px wide (GuidedApp track). */
    container-type: inline-size;
  }
  /* Light only in the guided view; the classic page is always dark */
  :global(:root[data-theme='light'] .guided:not(.stClassic)) .st {
    --grid: #ecece8;
  }
  .muted {
    color: var(--muted);
  }
  .sm {
    font-size: 13px;
  }
  .xs {
    font-size: 12px;
    margin-top: 4px;
  }
  .stFilt {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 14px;
    align-items: center;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--line);
  }
  .stFilt :global(.seg button) {
    white-space: nowrap;
  }
  .stFilt label {
    color: var(--muted);
    font-size: 13px;
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .st .seg button {
    padding: 5px 11px;
  }
  h4 {
    margin: 18px 0 8px;
    font-size: 14px;
  }
  h4 small {
    font-weight: 400;
    color: var(--muted);
    margin-left: 6px;
  }
  .stTiles {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 10px;
  }
  .stTile {
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 10px 12px;
    background: var(--card);
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .stTile .v {
    font-size: 24px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .stTile .l {
    color: var(--muted);
    font-size: 13px;
  }
  .stTile .d {
    font-size: 12px;
    color: var(--muted);
    margin-top: 2px;
  }
  .stTile .d.up {
    color: var(--ok);
  }
  .stTile .d.dn {
    color: var(--err);
  }
  .stTile svg {
    margin-top: 6px;
  }
  .stGrid {
    display: grid;
    grid-template-columns: 2fr 1fr;
    gap: 14px;
    margin-top: 14px;
  }
  .stCard {
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 10px 12px 8px;
    background: var(--card);
    min-width: 0;
  }
  .stCard h4 {
    margin: 0 0 6px;
  }
  .stScroll {
    overflow-x: auto;
  }
  table {
    border-collapse: collapse;
    width: 100%;
    font-size: 13px;
  }
  th,
  td {
    text-align: left;
    padding: 6px 8px;
    border-bottom: 1px solid var(--line);
    white-space: nowrap;
  }
  th {
    color: var(--muted);
    font-weight: 500;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  td .bar {
    display: inline-block;
    height: 8px;
    border-radius: 0 4px 4px 0;
    margin-left: 6px;
    background: var(--accent);
    vertical-align: middle;
  }
  td.lnk {
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  tbody tr:hover {
    background: color-mix(in srgb, var(--accent) 7%, transparent);
  }
  .thS {
    background: none;
    border: 0;
    padding: 0;
    color: inherit;
    font: inherit;
    cursor: pointer;
    white-space: nowrap;
  }
  .thS:hover {
    text-decoration: underline;
  }
  .thA {
    display: inline-block;
    min-width: 1em;
    font-size: 10px;
    margin-left: 2px;
  }
  .stMeters {
    display: grid;
    gap: 9px;
  }
  .stMeter .top {
    display: flex;
    justify-content: space-between;
    font-size: 13px;
    gap: 8px;
  }
  .stMeter .top span:last-child {
    color: var(--muted);
  }
  .trk {
    display: block;
    height: 8px;
    border-radius: 4px;
    background: var(--grid);
    margin-top: 3px;
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--accent);
    border-radius: 0 4px 4px 0;
  }
  .stStor {
    display: grid;
    grid-template-columns: 220px 1fr;
    gap: 16px;
  }
  .stStor .big {
    font-size: 26px;
    font-weight: 600;
  }
  .srow {
    display: grid;
    grid-template-columns: minmax(0, 1.3fr) 2fr auto;
    gap: 8px;
    font-size: 13px;
    padding: 3px 0;
    align-items: center;
  }
  .srow .trk {
    margin-top: 0;
  }
  .srow .n {
    color: var(--muted);
    text-align: right;
  }
  .srow .t {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stFoot {
    color: var(--muted);
    font-size: 12px;
    margin-top: 14px;
  }
  .stEmpty {
    color: var(--muted);
    font-size: 13px;
    padding: 30px 0;
    text-align: center;
  }
  @container (max-width: 700px) {
    .stGrid {
      grid-template-columns: 1fr;
    }
    .stTiles {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
  @container (max-width: 520px) {
    .stTiles {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 6px;
    }
    .stTile {
      padding: 8px;
    }
    .stTile .v {
      font-size: 19px;
    }
    .stStor {
      grid-template-columns: 1fr;
      gap: 6px;
    }
    .hide-s {
      display: none;
    }
  }
</style>
