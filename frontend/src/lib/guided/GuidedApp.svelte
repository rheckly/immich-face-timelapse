<script>
  // Guided view: the process as boxes on the left, each step opens a panel on
  // the right (Mosaik pattern). Uses the same API, settings and localStorage
  // keys as the classic view, so both views stay in sync.
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { hpPage, hpTrack } from '../umami.js';
  import './guided.css';
  import AboutPane from './AboutPane.svelte';
  import StatsPane from './StatsPane.svelte';
  import { stats, loadStats, last30 } from './stats.svelte.js';
  import ProfileButton from '../ProfileButton.svelte';
  import { theme } from '../theme.svelte.js';
  import ChangelogPane from './ChangelogPane.svelte';
  import SettingsPane from './SettingsPane.svelte';
  import PeriodPane from './PeriodPane.svelte';
  import GalleryView from '../components/GalleryView.svelte';
  import Box from './Box.svelte';
  import Pane from './Pane.svelte';
  import PeoplePane from './PeoplePane.svelte';
  import AlbumsPane from './AlbumsPane.svelte';
  import QualityPane from './QualityPane.svelte';
  import FilterDetail from './FilterDetail.svelte';
  import AdvancedPane from './AdvancedPane.svelte';
  import FormatPane from './FormatPane.svelte';
  import DatePane from './DatePane.svelte';
  import VideoPane from './VideoPane.svelte';
  import MusicPane from './MusicPane.svelte';
  import TitlesPane from './TitlesPane.svelte';
  import TitleCardSummary from './TitleCardSummary.svelte';
  import AlbumPhotosPane from './AlbumPhotosPane.svelte';
  import { requestPreview, previewBody } from './titlePreview.svelte.js';
  import ImagePickerPane from './ImagePickerPane.svelte';
  import CreatePane from './CreatePane.svelte';
  import ResultPane from './ResultPane.svelte';
  import SharePane from './SharePane.svelte';
  import SharesPane from './SharesPane.svelte';
  import { loadShares, shares } from './shares.svelte.js';
  import HistoryPane from './HistoryPane.svelte';
  import HistoryDetail from './HistoryDetail.svelte';
  import ReviewPane from './ReviewPane.svelte';
  import FamilyPane from './FamilyPane.svelte';
  import DetailsPane from './DetailsPane.svelte';
  import ProtocolPane from './ProtocolPane.svelte';
  import WelcomePane from './WelcomePane.svelte';
  import StandardSection from './StandardSection.svelte';
  import { CHOOSABLE, std, loadStandard, saveStandard, copyStep, details, saveDetails, ownSteps, isOwn } from './standard.svelte.js';
  import { toPayload, FILTERS, CODECS, POSITIONS, frameSize, formatDuration } from './config.js';
  import { sanitizeFolderName, formatFolderVersion } from '../utils.js';
  import { handleError, showErrorAlert } from '../errorHandler.js';
  import { STORAGE_KEYS, WS, JOB_STATUS, API } from '../constants.js';
  import { t, locale, fmt, i18n } from './i18n.svelte.js';
  import { jobsFetch } from './jobsText.js';

  let { onswitch } = $props();

  // ---------- Process ----------
  // Labels are getters so they follow the language
  const STEPS = ['details', 'person', 'albums', 'period', 'quality', 'format', 'video', 'intro', 'outro', 'create', 'result'].map((key, i) => ({
    box: key,
    pane: key,
    get label() {
      return `${i + 1}. ${t('step.' + key)}`;
    },
  }));
  const stepL = (key) => STEPS.find((s) => s.box === key).label;
  const paneTitle = (k) =>
    k === 'protocol' ? t('log.title') : k === 'history' ? t('history.title') : k === 'family' ? t('family.title') : k === 'shares' ? t('shares.title') : k === 'about' ? t('about.title') : k === 'stats' ? t('stats.title') : k === 'settings' ? t('settings.title') : (STEPS.find((s) => s.pane === k)?.label ?? '');
  const pane2Title = (k) =>
    ({ adv: t('adv.title'), changelog: t('changelog.title'), music: t('music.title'), date: t('date.title'), pick: t('pick.title.' + titleWhich) })[k] ??
    FILTERS.find((f) => 'f:' + f.key === k)?.title ??
    '';

  // ---------- Persisted selection (same keys as the classic view) ----------
  function readJson(key, fallback) {
    try {
      const raw = localStorage.getItem(key);
      return raw ? JSON.parse(raw) : fallback;
    } catch {
      return fallback;
    }
  }
  function writeJson(key, value) {
    try {
      if (value == null) localStorage.removeItem(key);
      else localStorage.setItem(key, JSON.stringify(value));
    } catch {
      // Ignore storage errors, the choice just isn't remembered
    }
  }

  const storedPerson = readJson(STORAGE_KEYS.selectedPerson, null);
  const storedAlbums = readJson(STORAGE_KEYS.selectedAlbums, []);
  const storedSources = readJson(STORAGE_KEYS.selectedSources, []);

  let person = $state(storedPerson?.id ? { id: storedPerson.id, name: storedPerson.name } : null);
  let albums = $state(Array.isArray(storedAlbums) ? storedAlbums.filter((a) => a?.id) : []);
  // Other sources besides albums: people in the photo and people albums are shared with
  let others = $state(
    Array.isArray(storedSources) ? storedSources.filter((o) => o?.id && (o.kind === 'person' || o.kind === 'recipient')) : []
  );
  let dateFrom = $state('');
  let dateTo = $state('');

  function selectPerson(p) {
    person = { id: p.id, name: p.name };
    writeJson(STORAGE_KEYS.selectedPerson, person);
  }
  function setAlbums(list) {
    albums = list.map((a) => ({ id: a.id, name: a.name }));
    writeJson(STORAGE_KEYS.selectedAlbums, albums.length ? albums : null);
  }
  let picked = $derived([...albums.map((a) => ({ ...a, kind: 'album' })), ...others]);
  // The selection the quality preview takes its sample photos from
  let selection = $derived({
    personId: connected ? person?.id || '' : '',
    albumIds: albums.map((a) => a.id),
    peopleIds: others.filter((o) => o.kind === 'person').map((o) => o.id),
    recipientIds: others.filter((o) => o.kind === 'recipient').map((o) => o.id),
    dateFrom,
    dateTo,
  });
  function setPicked(list) {
    setAlbums(list.filter((p) => p.kind === 'album'));
    others = list.filter((p) => p.kind !== 'album').map((p) => ({ id: p.id, kind: p.kind, name: p.name }));
    writeJson(STORAGE_KEYS.selectedSources, others.length ? others : null);
  }
  const pickedText = (p) => `${p.name} (${t('kind.' + p.kind)})`;

  // ---------- Panels ----------
  let pane = $state(null); // 'history' or the pane of a step
  let pane2 = $state(null); // 'f:<filter>' | 'adv' | 'music' | 'date' | 'pick'
  // Administration (O11): one box and one blade with the rows Settings,
  // Statistics, Jobs, Protocol and About; a row opens its panel right of it
  const ADMIN_PANES = new Set(['settings', 'stats', 'protocol', 'about']);
  let adminOnly = $state(false); // the blade is open without a panel right of it
  let jobsOpen = $state(false); // blades of the Jobs row (hp-jobs.js)
  let admin = $derived(adminOnly || jobsOpen || ADMIN_PANES.has(pane));
  // Statistics: each panel is an area (/app/<pane>, /app/start without one)
  $effect(() => hpPage(pane || (admin ? 'admin' : 'start')));
  let titleWhich = $derived(pane === 'outro' ? 'outro' : 'intro'); // card whose image is picked in 'pick'
  let pickAlbum = $state(null); // level 3: album opened in the image picker
  function openPickAlbum(a) {
    pickAlbum = pickAlbum?.id === a.id ? null : a;
  }
  let right = $state(false); // gallery of the used photos
  let shareOpen = $state(false); // share panel right of the result
  let shareFocus = $state(null); // link to show in "Shared timelapses" (from Recent)
  let histDetail = $state(null); // level 2: folder whose details are open from the history
  let histSub = $state(null); // level 3 right of the history details: 'video' | 'photos'
  let reviewOpen = $state(false); // level 2: pick the prepared photos before the video
  let closed = $state(new Set(readJson(STORAGE_KEYS.guidedClosedBoxes, [])));

  function toggleBox(key) {
    const next = new Set(closed);
    next.has(key) ? next.delete(key) : next.add(key);
    closed = next;
    writeJson(STORAGE_KEYS.guidedClosedBoxes, [...next]);
  }

  // Whoever closes a panel also closes everything to the right of it;
  // 'admin' keeps the Administration blade, 'left' closes it too
  function closeRightOf(level) {
    const toAdmin = level === 'admin';
    if (toAdmin) level = 'left';
    const level2 = level === 'hist' || level === 'review';
    const keep = ['left', 'pane', 'pane2', 'right'].indexOf(level === 'album' ? 'right' : level2 ? 'pane2' : level);
    if (keep < 1 && jobsOpen) jobs?.close();
    if (keep < 1) pane = null;
    if (keep < 2) pane2 = null;
    if (keep < 2) histDetail = null;
    if (keep < 2) reviewOpen = false;
    if (keep < 3) pickAlbum = null;
    if (keep < 3) shareOpen = false;
    if (keep < 3 && histSub) {
      if (histSub === 'photos') loadOutputFolders(); // the gallery may have removed photos
      histSub = null;
    }
    if (keep < 3 && right) {
      right = false;
      loadOutputFolders(); // the gallery may have removed photos
    }
    if (level === 'left') adminOnly = toAdmin; // last: jobs.close() above calls onClose
  }
  function openPane(name) {
    if (pane === name) return closeRightOf(ADMIN_PANES.has(name) ? 'admin' : 'left');
    closeRightOf('left');
    pane = name;
  }
  // Box «Administration»: opens the blade alone, or closes it with all right of it
  function toggleAdmin() {
    const open = admin;
    closeRightOf(open ? 'left' : 'admin');
  }
  function openPane2(key) {
    closeRightOf('pane');
    pane2 = pane2 === key ? null : key;
  }
  // From the link overview: the timelapse of a link in the history
  function openFromShares(name) {
    closeRightOf('left');
    pane = 'history';
    if (outputFolders.some((f) => f.name === name)) histDetail = name;
  }
  // `/?open=<folder>` (e.g. from the link list in Smart Albums) opens that
  // timelapse in the history once the folders are loaded
  let openParam = new URLSearchParams(location.search).get('open');
  $effect(() => {
    if (!openParam || !outputFolders.length) return;
    const name = openParam;
    openParam = null;
    history.replaceState(null, '', location.pathname + location.hash);
    openFromShares(name);
  });

  // Open panels in the address (E5, decision 73): '#<pane>' or '#<pane>/<pane2>'.
  // Start: replaceState, each change: pushState, Back/Forward (popstate)
  // restores panel by panel, a reload stays in the open panel. Panels that need
  // a selection (history details, album, share, photos) are not kept.
  const HASH_PANES = new Set([...STEPS.map((s) => s.pane), 'history', 'shares', 'family', 'stats', 'about', 'settings', 'protocol', 'admin']);
  const HASH_PANE2 = { changelog: ['about'], adv: ['quality'], date: ['format'], music: ['video'], pick: ['intro', 'outro'] };
  const pane2Fits = (p, p2) => (p2.startsWith('f:') ? p === 'quality' && FILTERS.some((f) => 'f:' + f.key === p2) : !!HASH_PANE2[p2]?.includes(p));
  function panesFromHash() {
    const [p, p2] = decodeURIComponent(location.hash.replace(/^#\/?/, '')).split('/');
    if (!p || !HASH_PANES.has(p) || (p !== 'result' && STEPS.some((s) => s.pane === p) && stepLocked(p))) return { p: null, p2: null };
    return { p, p2: p2 && pane2Fits(p, p2) ? p2 : null };
  }
  // '#admin': the Administration blade alone (also with the Jobs blades);
  // the old addresses (#settings, #stats, …) open it with their panel
  function applyHash() {
    const { p, p2 } = panesFromHash();
    const toAdmin = p === 'admin';
    if (toAdmin ? !pane && admin : p === pane && p2 === pane2) return;
    closeRightOf(toAdmin ? 'admin' : 'left');
    if (toAdmin) return;
    pane = p;
    pane2 = p2;
  }
  const paneHash = () => (pane ? '#' + pane + (pane2 ? '/' + pane2 : '') : admin ? '#admin' : '');
  applyHash();
  history.replaceState(null, '', location.pathname + location.search + paneHash());
  $effect(() => {
    const want = paneHash();
    if (want !== location.hash) history.pushState(null, '', location.pathname + location.search + want);
  });
  $effect(() => {
    window.addEventListener('popstate', applyHash);
    return () => window.removeEventListener('popstate', applyHash);
  });

  function openHistDetail(name) {
    const same = histDetail === name;
    closeRightOf('pane');
    if (!same) histDetail = name;
  }
  function toggleHistSub(which) {
    const open = histSub === which;
    closeRightOf('hist');
    if (!open) histSub = which;
  }
  function toggleReview() {
    const open = reviewOpen;
    closeRightOf('pane');
    reviewOpen = !open;
  }
  function togglePhotos() {
    if (right) closeRightOf('pane');
    else {
      closeRightOf('pane');
      right = true;
    }
  }
  function toggleShare() {
    if (shareOpen) closeRightOf('pane');
    else {
      closeRightOf('pane');
      shareOpen = true;
      loadShares();
    }
  }
  // From the step row: like a click on the step on the left. On the phone the
  // new panel slides in and the old one out as a copy (Next from the right,
  // Previous from the left, as Puzzle)
  async function goStep(i, back = false) {
    const step = STEPS[i];
    const old = document.querySelector('.guided aside.pane.l1');
    const slide = narrow && old && !matchMedia('(prefers-reduced-motion: reduce)').matches;
    let ghost = null;
    if (slide) {
      ghost = old.cloneNode(true);
      ghost.querySelectorAll('[id]').forEach((e) => e.removeAttribute('id'));
      ghost.setAttribute('aria-hidden', 'true');
      ghost.inert = true;
      ghost.classList.add('pzLeave');
      if (back) ghost.classList.add('toR');
      old.parentNode.append(ghost);
    }
    openPane(step.pane);
    await tick();
    const pane = document.querySelector('.guided aside.pane.l1:not(.pzLeave)');
    pane?.querySelector('.panel')?.scrollTo(0, 0);
    if (slide && pane) {
      pane.classList.remove('pzIn', 'fromL');
      void pane.offsetWidth;
      pane.classList.add('pzIn');
      if (back) pane.classList.add('fromL');
      setTimeout(() => {
        ghost.remove();
        pane.classList.remove('pzIn', 'fromL');
      }, 300);
    } else ghost?.remove();
  }
  // ‹ Previous | Next › below a step panel; at the first and last step the
  // missing button stays as a gap, a locked step is greyed out
  function stepNav(paneKey) {
    const i = STEPS.findIndex((s) => s.pane === paneKey);
    if (i < 0) return null;
    const to = (j) =>
      STEPS[j] ? { label: t('step.' + STEPS[j].box), disabled: stepLocked(STEPS[j].box), onclick: () => goStep(j, j < i) } : null;
    // As default: the settings of this step (step 1: the step choice)
    const asStd = paneKey === 'details' || CHOOSABLE.includes(paneKey);
    return { prev: to(i - 1), next: to(i + 1), std: asStd && std.loaded && config ? { onclick: () => stepAsStandard(paneKey) } : null };
  }
  async function stepAsStandard(key) {
    try {
      if (key === 'details') {
        await saveStandard({ steps: ownSteps() });
        showToast(t('det.stepsDefDone'));
        return;
      }
      const next = JSON.parse(JSON.stringify(std.config));
      copyStep(key, $state.snapshot(config), next);
      await saveStandard({ config: next });
      showToast(t('pane.stdDone', { step: stepL(key) }));
    } catch {
      showToast(t('set.defFail'));
    }
  }
  let toast = $state('');
  let toastTimer = null;
  function showToast(text) {
    toast = text;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = ''), 3000);
  }
  function stepLocked(box) {
    if (box === 'person' || box === 'details') return false;
    if (box === 'result') return !resultFolder;
    return !person;
  }

  // Columns: show as many columns from the right as fit (fitColumns from Mosaik)
  let pageW = $state(1200);
  // ===== Theme (like Mosaik: index.html sets it before render, the profile menu switches and saves it) =====
  // Switched in the profile menu (ProfileButton), shared through theme.svelte.js
  let dark = $derived(theme.dark);

  let innerWidth = $state(1200);
  let narrow = $derived(innerWidth <= 860);
  let stack = $derived.by(() => {
    const s = [{ id: 'left', label: t('crumb.process') }];
    if (admin) s.push({ id: 'admin', label: t('admin.title') });
    if (jobsOpen) s.push({ id: 'jobs', label: 'Jobs' });
    if (pane) s.push({ id: 'pane', label: paneTitle(pane) });
    if (pane2) s.push({ id: 'pane2', label: pane2Title(pane2) });
    if (histDetail) s.push({ id: 'hist', label: histTitle });
    if (histDetail && histSub === 'video') s.push({ id: 'histVideo', label: t('hist.watch') });
    if (histDetail && histSub === 'photos') s.push({ id: 'histPhotos', label: t('common.usedPhotos') });
    if (reviewOpen) s.push({ id: 'review', label: t('review.title') });
    if (right) s.push({ id: 'right', label: t('common.usedPhotos') });
    if (shareOpen) s.push({ id: 'share', label: t('share.title') });
    if (pane2 === 'pick' && pickAlbum) s.push({ id: 'album', label: pickAlbum.name });
    return s;
  });
  let fit = $derived.by(() => {
    const ids = stack.map((p) => p.id);
    const leftW = Math.round(Math.min(380, Math.max(300, pageW * 0.32)));
    const family = pane === 'family'; // the family panel is narrow, the stats blade wide (up to 1100px), as in Mosaik
    // Decision 181 (O11, template Smart 1.0.179): with the Administration open the start column is always hidden,
    // the Administration takes its width; the first crumb brings the start column back and closes all blades
    const width = { left: leftW, admin: leftW, pane: family ? 300 : 520, pane2: 480, right: 640, album: 560, share: 480, hist: 480, histVideo: 640, histPhotos: 640, review: 640, jobs: 640 };
    const track = { left: `${leftW}px`, admin: `${leftW}px`, pane: family ? '300px' : pane === 'stats' ? 'minmax(0,1100px)' : 'minmax(0,520px)', pane2: 'minmax(0,480px)', right: 'minmax(0,1fr)', album: 'minmax(0,1fr)', share: 'minmax(0,480px)', hist: 'minmax(0,480px)', histVideo: 'minmax(0,1fr)', histPhotos: 'minmax(0,1fr)', review: 'minmax(0,1fr)', jobs: 'minmax(0,1fr)' };
    const min = admin ? 1 : 0; // decision 181: the start column never comes back while the Administration is open
    let used = 40 + width[ids.at(-1)];
    let first = ids.length - 1;
    while (first > min && used + 16 + width[ids[first - 1]] <= pageW) {
      first--;
      used += 16 + width[ids[first]];
    }
    const cols = ids.slice(first).map((id) => track[id]);
    if (cols.length === 1 && ids[first] !== 'left' && ids[first] !== 'admin') cols[0] = 'minmax(0,1fr)'; // decision 181: a panel or blade standing alone takes the whole width (start column and Administration alone keep theirs)
    else if (cols.length === 1) cols.push('minmax(0,1fr)');
    return { ids, first, cols: cols.join(' ') };
  });
  const off = (id) => !narrow && fit.ids.indexOf(id) > -1 && fit.ids.indexOf(id) < fit.first;

  function onKeydown(e) {
    // hp-jobs closes its own top blade on Esc (document listener, preventDefault), so skip handled events
    if (e.key !== 'Escape' || e.defaultPrevented || stack.length < 2) return;
    if (document.querySelector('.lightbox-overlay')) return; // the gallery closes its own lightbox
    e.preventDefault();
    closeRightOf(stack.at(-2).id);
  }

  // ---------- Data from the server ----------
  let connected = $state(false);
  let people = $state([]);
  let peopleState = $state({ loading: false, error: null });
  let albumList = $state([]);
  let albumState = $state({ loading: false, error: null });
  let recipients = $state(null); // null = Smart Albums not configured
  let recipientsError = $state('');
  let coCounts = $state(null); // photos showing the person and each other person
  let coCountsFor = null;
  // Named people besides the chosen person, for "People" in the source picker
  let otherPeople = $derived(people.filter((p) => p.name && p.id !== person?.id));
  let outputFolders = $state([]);
  // "{n} Face-Timelapses, zuletzt 24.11.2026" (design 81, as Puzzle)
  let lastMade = $derived.by(() => {
    const ts = Math.max(...outputFolders.map((f) => Date.parse(f.finished ?? f.created)).filter((x) => !Number.isNaN(x)));
    return Number.isFinite(ts) ? new Date(ts).toLocaleDateString(locale(), { day: '2-digit', month: '2-digit', year: 'numeric' }) : '';
  });
  let music = $state({ music_dir: '', available: false, tracks: [] });
  let musicState = $state({ loading: false, error: null });

  async function getJson(url) {
    const res = await fetch(url);
    if (!res.ok) throw res;
    return res.json();
  }

  async function loadPeople() {
    peopleState = { loading: true, error: null };
    try {
      people = await getJson(API.people);
      // Keep the stored name in sync with Immich
      const found = person && people.find((p) => p.id === person.id);
      if (found && found.name !== person.name) selectPerson(found);
      peopleState = { loading: false, error: null };
    } catch (e) {
      peopleState = { loading: false, error: await handleError(t('err.people'), e) };
    }
  }
  async function loadAlbums() {
    albumState = { loading: true, error: null };
    try {
      albumList = await getJson(API.albums);
      albumState = { loading: false, error: null };
    } catch (e) {
      albumState = { loading: false, error: await handleError(t('err.albums'), e) };
    }
  }
  async function loadRecipients() {
    try {
      const data = await getJson(API.recipients);
      recipients = data.recipients;
      recipientsError = data.recipients_error || '';
    } catch (e) {
      console.error('Failed to load Smart Albums people:', e);
      recipients = null;
    }
  }
  async function loadCoCounts() {
    const id = person?.id;
    if (!id || coCountsFor === id) return;
    coCountsFor = id;
    coCounts = null;
    try {
      const data = await getJson(`${API.people}/${encodeURIComponent(id)}/co-counts`);
      if (coCountsFor === id) coCounts = data;
    } catch {
      if (coCountsFor === id) coCounts = {};
    }
  }
  // Counts belong to the chosen person
  $effect(() => {
    if (person?.id !== coCountsFor) {
      coCountsFor = null;
      coCounts = null;
    }
  });
  async function loadOutputFolders() {
    try {
      outputFolders = await getJson(API.output);
    } catch (e) {
      console.error('Failed to load output folders:', e);
    }
  }
  async function loadMusic() {
    musicState = { loading: true, error: null };
    try {
      music = await getJson(API.music);
      musicState = { loading: false, error: null };
    } catch (e) {
      musicState = { loading: false, error: await handleError(t('err.music'), e) };
    }
  }

  // Number of photos of the person (in the chosen albums)
  let assetCount = $state(null);
  let loadingCount = $state(false);
  let countSeq = 0;
  $effect(() => {
    const id = person?.id;
    const ids = albums.map((a) => a.id);
    const peopleIds = others.filter((o) => o.kind === 'person').map((o) => o.id);
    const recipientIds = others.filter((o) => o.kind === 'recipient').map((o) => o.id);
    if (!connected || !id) {
      assetCount = null;
      return;
    }
    fetchCount(id, ids, peopleIds, recipientIds);
  });
  async function fetchCount(id, ids, peopleIds, recipientIds) {
    const seq = ++countSeq;
    loadingCount = true;
    assetCount = null;
    try {
      let url = `${API.people}/${encodeURIComponent(id)}/asset-count`;
      const params = [
        ['album_ids', ids],
        ['people_ids', peopleIds],
        ['recipient_ids', recipientIds],
      ].filter(([, list]) => list.length);
      if (params.length) url += '?' + params.map(([k, list]) => `${k}=${list.map(encodeURIComponent).join(',')}`).join('&');
      const data = await getJson(url);
      if (seq === countSeq) assetCount = data;
    } catch (e) {
      if (seq === countSeq) await handleError(t('err.count'), e);
    } finally {
      if (seq === countSeq) loadingCount = false;
    }
  }

  // ---------- Settings: loaded once, saved automatically ----------
  let config = $state(null);
  let configError = $state(null);
  let saveState = $state(''); // '' | 'pending' | 'saving' | 'saved' | error text
  let lastSaved = '';

  async function loadConfig() {
    configError = null;
    try {
      const data = await getJson(API.config);
      lastSaved = JSON.stringify(toPayload(data));
      config = data;
      loadStandard().catch((e) => console.error('Failed to load the standard:', e));
    } catch (e) {
      configError = await handleError(t('err.loadSettings'), e);
    }
  }
  $effect(() => {
    if (!config) return;
    const json = JSON.stringify(toPayload(config));
    if (json === lastSaved) return;
    saveState = 'pending';
    const timer = setTimeout(() => saveConfig(json), 600);
    return () => clearTimeout(timer);
  });
  async function saveConfig(json) {
    saveState = 'saving';
    try {
      const res = await fetch(API.config, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: json });
      if (!res.ok) throw res;
      lastSaved = json;
      saveState = 'saved';
    } catch (e) {
      saveState = await handleError(t('err.saveSettings'), e);
    }
  }
  // Global settings (Settings panel) survive a reset
  function keepGlobal(defaults) {
    if (config) {
      defaults.processing.output.keep_versions = config.processing.output.keep_versions;
      defaults.processing.max_workers = config.processing.max_workers;
    }
    return defaults;
  }
  async function resetToDefaults() {
    if (!confirm(t('confirm.reset'))) return;
    try {
      config = keepGlobal(await getJson(API.configDefaults));
    } catch (e) {
      saveState = await handleError(t('err.defaults'), e);
    }
  }
  let saveText = $derived(
    { '': '', pending: t('save.pending'), saving: t('save.saving'), saved: t('save.saved') }[saveState] ?? saveState
  );
  let saveFailed = $derived(!['', 'pending', 'saving', 'saved'].includes(saveState));

  // ---------- Job, WebSocket (same logic as the classic view) ----------
  let jobStatus = $state(JOB_STATUS.idle);
  let progress = $state({ completed: 0, total: 0, message: '' });
  let starting = $state(false);
  let historyFolder = $state(null); // folder opened from the history
  let resultStamp = $state(Date.now());
  let ws = null;
  let wsReconnectTimeout = null;

  let busy = $derived(
    jobStatus === JOB_STATUS.running || jobStatus === JOB_STATUS.compiling || jobStatus === JOB_STATUS.cancelling
  );
  // The run on the server, also one started from another browser: shown on
  // top and in step 9 even when no person is picked here
  let jobActive = $derived(busy || !!progress.awaiting_review);
  let jobName = $derived(progress.person_name || progress.person_id || t('common.unnamed'));
  let stopping = $state(false);
  async function cancelJob() {
    if (!confirm(t('job.confirmCancel', { name: jobName }))) return;
    stopping = true;
    try {
      const res = await fetch(API.cancel, { method: 'POST' });
      if (!res.ok) throw res;
    } catch (e) {
      await showErrorAlert(t('job.errCancel'), e);
    } finally {
      stopping = false;
    }
  }
  function showJob() {
    if (pane !== 'create') openPane('create');
  }
  let completedFolderName = $derived(
    progress.output_folder ??
      (progress.person_name || progress.person_id ? sanitizeFolderName(progress.person_name, progress.person_id) : null)
  );
  // A run that waits for the photo pick has no video yet
  let resultFolder = $derived(
    historyFolder ?? (jobStatus === JOB_STATUS.completed && !progress.awaiting_review ? completedFolderName : null)
  );
  let histInfo = $derived(outputFolders.find((f) => f.name === histDetail) ?? null);
  let histTitle = $derived(
    histInfo ? `${histInfo.display_name ?? histInfo.person ?? histInfo.name}${histInfo.version ? ' · ' + formatFolderVersion(histInfo.version) : ''}` : (histDetail ?? '')
  );
  let resultInfo = $derived(outputFolders.find((f) => f.name === resultFolder) ?? null);
  // Title suggested for a new link: the person's name when the result belongs to them
  let shareTitle = $derived.by(() => {
    const p = resultInfo?.person ?? '';
    const name = resultInfo?.display_name ?? (person?.name && sanitizeFolderName(person.name) === p ? person.name : p);
    return name ? t('share.defaultTitle', { name }) : t('share.untitled');
  });

  function connectWebSocket() {
    if (ws && (ws.readyState === WebSocket.CONNECTING || ws.readyState === WebSocket.OPEN)) return;
    ws = new WebSocket(WS.getUrl());
    ws.onmessage = (event) => {
      try {
        const data = JSON.parse(event.data);
        const previous = jobStatus;
        const active =
          data.status === JOB_STATUS.running || data.status === JOB_STATUS.compiling || data.status === JOB_STATUS.cancelling;
        if (active || data.awaiting_review || jobStatus !== JOB_STATUS.idle) {
          jobStatus = data.status;
          progress = data;
        }
        const wasActive =
          previous === JOB_STATUS.running || previous === JOB_STATUS.compiling || previous === JOB_STATUS.cancelling;
        const finished =
          data.status === JOB_STATUS.completed || data.status === JOB_STATUS.cancelled || data.status === JOB_STATUS.error;
        if (finished && wasActive) {
          loadOutputFolders();
          resultStamp = Date.now();
          if (data.status === JOB_STATUS.completed && !data.awaiting_review) {
            rememberResult(completedFolderName, editState());
            hpTrack('Erstellt', { quelle: 'app' });
          }
        }
      } catch (e) {
        console.error('Failed to parse WebSocket message:', e);
      }
    };
    ws.onclose = () => {
      ws = null;
      if (connected) scheduleReconnect();
    };
    ws.onerror = (error) => console.error('WebSocket error:', error);
  }
  function scheduleReconnect() {
    if (wsReconnectTimeout) return;
    wsReconnectTimeout = setTimeout(() => {
      wsReconnectTimeout = null;
      if (connected) connectWebSocket();
    }, WS.reconnectDelay);
  }
  // ===== Jobs row (hp-jobs.js from Smart Albums, decisions 173 to 176, O11) =====
  // The row «Jobs» in the Administration blade shows «x Probleme · y Jobs»;
  // its blades (Monitor, Jobs, Detail) take the place of the panels right of
  // the Administration blade. Face-Timelapse is one source without kiosks;
  // its job has no buttons (started by hand in the process).
  let jobsRowEl = $state(null);
  let jobsBladesEl = $state(null);
  let jobsSum = $state(null); // jobs.summary(): problems for the Administration box
  let jobs = null;
  // The row is in the page only once Immich is connected (the whole main
  // waits for it), so the building block starts when both places exist and
  // goes again with them
  $effect(() => {
    if (!window.hpJobs || !jobsRowEl || !jobsBladesEl) return;
    untrack(startJobs);
    return () => {
      jobs?.destroy();
      jobs = null;
      jobsSum = null;
      jobsOpen = false;
    };
  });
  function startJobs() {
    jobs = window.hpJobs.create({
      brand: 'ft',
      pane: { cls: '', text: '>' }, // [>] like FT's own panel buttons (.paneBtn, «>»)
      done: { wide: true }, // GD B6: «Fertig» full width like FT's own panels (FT's «Fertig» has no extra class)
      close: '×', // GD B6: same character as FT's own pane close button (.paneHead .x)
      lang: () => i18n.lang, // box texts follow the page language
      fetch: jobsFetch(() => i18n.lang), // server texts in English too
      sources: [{ id: 'timelapse', name: 'Face-Timelapse', base: '/api/jobs' }],
      row: jobsRowEl,
      blades: jobsBladesEl,
      onOpen() {
        closeRightOf('admin');
        jobsOpen = true;
        tick().then(() => jobs?.render()); // measure the blades once they are shown
      },
      onClose() {
        jobsOpen = false;
      },
      onChange() {
        if (jobs) jobsSum = jobs.summary();
      },
      // Link «in den Einstellungen ändern» (only shown for a job with notify;
      // Face-Timelapse has no notifications section yet)
      onSettings() {
        openPane('settings');
      },
    });
    jobsSum = jobs.summary();
  }
  // Re-render the row after a language switch; one or two blades follow the column width by themselves (hp-jobs ResizeObserver)
  $effect(() => {
    void i18n.lang;
    if (jobs) tick().then(() => jobs?.render());
  });
  // Box «Administration» (O11, decision 147): «x Probleme · <areas>», err
  // colour for errors and overdue jobs or no Immich, else warn colour;
  // without problems «Keine Probleme · <version>»
  let adminSum = $derived.by(() => {
    const areas = [];
    let n = 0;
    let level = 'ok';
    if (jobsSum?.n) {
      n += jobsSum.n;
      areas.push(jobsSum.area);
      level = jobsSum.level;
    }
    if (immich.status === 'error') {
      n += 1;
      areas.push('Immich');
      if (level !== 'err') level = 'warn'; // GD: Immich nicht erreichbar is warn, not red
    }
    if (!n) return { level, head: '', rest: t('admin.none', { version: appVersion || '…' }) };
    return { level, head: t(n === 1 ? 'admin.one' : 'admin.many', { n }), rest: areas.join(', ') };
  });

  onDestroy(() => {
    if (wsReconnectTimeout) clearTimeout(wsReconnectTimeout);
    wsReconnectTimeout = null;
    connected = false;
    ws?.close();
    ws = null;
  });

  // Immich connection: checked here (no header pill), shown in the About pane
  let immich = $state({ status: 'checking', version: null, error: null });

  async function checkConnection() {
    immich = { status: 'checking', version: immich.version, error: null };
    try {
      const res = await fetch(API.connection);
      const data = await res.json();
      if (data.connected) {
        immich = { status: 'connected', version: data.version, error: null };
        handleConnectionChange({ connected: true });
      } else {
        immich = { status: 'error', version: null, error: data.error || t('immich.failed') };
        handleConnectionChange({ connected: false });
      }
    } catch (e) {
      immich = { status: 'error', version: null, error: await handleError(t('immich.noBackend'), e) };
      handleConnectionChange({ connected: false });
    }
  }
  onMount(checkConnection);

  // ---------- Family switcher (Mosaik decision 21) ----------
  // GET /api/family: the active services from family.json and the own id. With
  // other services the first box asks "What would you like to create today?";
  // without them it stays as before (a question with one answer is none).
  // openMode (decision 44): same | tab | window, from family-settings.json
  let family = $state({ self: null, services: [], openMode: 'same' });
  let familyOthers = $derived(family.services.length > 0);
  onMount(async () => {
    try {
      const data = await getJson('/api/family');
      family = { self: data?.self ?? null, services: Array.isArray(data?.services) ? data.services : [], openMode: data?.openMode ?? 'same' };
    } catch {
      family = { self: null, services: [], openMode: 'same' };
    }
  });
  onMount(loadShares);
  // Statistics: numbers for the box (views and likes of the last 30 days)
  onMount(() => {
    loadStats();
  });
  const statsSummary = $derived.by(() => {
    const n = last30(stats.data);
    return n ? t('stats.box', { views: fmt(n.views), likes: fmt(n.likes) }) : stats.error ? t('stats.failed') : '…';
  });

  // Own version for the box "About" (decision 75)
  let appVersion = $state('');
  onMount(async () => {
    try {
      const res = await fetch(API.version);
      if (res.ok) appVersion = String((await res.json()).version ?? '').replace(/^v/, '');
    } catch {
      // without it the box shows only Immich
    }
  });

  function handleConnectionChange(data) {
    const was = connected;
    connected = data.connected;
    if (connected) {
      connectWebSocket();
      if (!was) {
        loadPeople();
        loadAlbums();
        loadRecipients();
        loadOutputFolders();
        loadMusic();
        if (!config) loadConfig();
      }
    }
  }

  async function startProcessing() {
    if (!person) return;
    // Each run creates a new versioned output folder; earlier runs are kept.
    starting = true;
    try {
      // The guided view always creates the video: switch it on (classic view may have turned it off)
      if (config && !config.video.enabled) {
        config.video.enabled = true;
        const json = JSON.stringify(toPayload(config));
        await saveConfig(json);
        if (lastSaved !== json) throw new Error(t('err.saveSettings'));
      }
      const res = await fetch(API.start, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          person_id: person.id,
          person_name: person.name || null,
          date_from: dateFrom || null,
          date_to: dateTo || null,
          album_ids: albums.map((a) => a.id),
          album_names: picked.map(pickedText),
          people_ids: others.filter((o) => o.kind === 'person').map((o) => o.id),
          recipient_ids: others.filter((o) => o.kind === 'recipient').map((o) => o.id),
          // Stop after preparing the photos so they can be picked before the video
          review: true,
          // Stored in run.json, so the history can take this selection over
          source: {
            person: { id: person.id, name: person.name || null },
            albums: albums.map((a) => ({ id: a.id, name: a.name })),
            others: others.map((o) => ({ id: o.id, kind: o.kind, name: o.name })),
            date_from: dateFrom || null,
            date_to: dateTo || null,
            details: { name: details.name.trim(), for_whom: details.forWhom.trim(), note: details.note.trim(), steps: ownSteps() },
          },
        }),
      });
      const data = await res.json();
      historyFolder = null;
      rememberResult(null);
      if (res.ok && data.success) {
        jobStatus = JOB_STATUS.running;
        progress = { status: JOB_STATUS.running, completed: 0, total: 0, message: t('create.starting') };
      } else {
        jobStatus = JOB_STATUS.error;
        progress = { status: JOB_STATUS.error, completed: 0, total: 0, message: data.message || t('err.start') };
      }
    } catch (e) {
      const message = await handleError(t('err.start'), e);
      jobStatus = JOB_STATUS.error;
      progress = { status: JOB_STATUS.error, completed: 0, total: 0, message };
    } finally {
      starting = false;
    }
  }

  // Make the video from the picked photos of the run that waits for it
  let finishing = $state(false);
  let reviewSave = null; // last save of the photo pick
  let pickSel = $state(null); // { folder, used, all } of the photo pick, for step 2
  async function finishVideo() {
    const folder = progress.output_folder;
    if (!folder) return;
    finishing = true;
    try {
      if (reviewOpen) closeRightOf('pane');
      await tick();
      await reviewSave;
      const res = await fetch(`${API.output}/${encodeURIComponent(folder)}/compile?finish=true`, { method: 'POST' });
      if (!res.ok) throw res;
      jobStatus = JOB_STATUS.compiling;
      progress = { ...progress, status: JOB_STATUS.compiling, awaiting_review: false, completed: 0, video_started_at: Date.now() };
    } catch (e) {
      await showErrorAlert(t('err.compile'), e);
    } finally {
      finishing = false;
    }
  }

  // Take a timelapse from the history over: person, sources, period and settings.
  // Creating it again makes a new version; the old one stays.
  // What the video of an opened timelapse was made from; global settings
  // (versions to keep, workers) do not change the video.
  function editState() {
    const skip = new Set(['keep_versions', 'max_workers']);
    return JSON.stringify(
      { p: person?.id ?? null, s: picked.map((x) => x.kind + ':' + x.id), dateFrom, dateTo, proc: config?.processing ?? null, video: config?.video ?? null },
      (k, v) => (skip.has(k) ? undefined : v)
    );
  }
  let editBase = $state(null); // editState() right after opening a timelapse to edit
  let resultStale = $derived(!!historyFolder && editBase !== null && editState() !== editBase);

  async function editFromRun(run) {
    // Its video stays reachable in step 10 without creating it again
    const opened = histInfo?.has_video ? histDetail : null;
    const src = run.source ?? {};
    const p = src.person?.id ? src.person : { id: run.person_id, name: run.person_name };
    if (p?.id) selectPerson(p);
    setPicked([
      ...(src.albums ?? []).map((a) => ({ id: a.id, name: a.name, kind: 'album' })),
      ...(src.others ?? []).filter((o) => o?.id && (o.kind === 'person' || o.kind === 'recipient')),
    ]);
    dateFrom = src.date_from ?? run.date_from ?? '';
    dateTo = src.date_to ?? run.date_to ?? '';
    if (config && run.processing && run.video) {
      const next = $state.snapshot(config);
      next.processing = $state.snapshot(run.processing);
      next.video = $state.snapshot(run.video);
      config = keepGlobal(next);
    }
    historyFolder = opened;
    editBase = null;
    if (!busy && jobStatus !== JOB_STATUS.idle) {
      jobStatus = JOB_STATUS.idle;
      progress = { completed: 0, total: 0, message: '' };
    }
    closeRightOf('left');
    pane = 'create';
    await tick();
    if (opened && config) editBase = editState();
    rememberResult(opened, editBase);
  }

  // Step 10 keeps its timelapse over a reload: a page loaded after a run (or
  // after a restart) sees the job as idle and would lock the result again.
  // The timelapse comes back as opened, with the state it was made from, so a
  // change of settings still shows "settings changed".
  function rememberResult(folder, base = null) {
    writeJson(STORAGE_KEYS.guidedResult, folder ? { folder, base, dateFrom, dateTo } : null);
  }
  let storedResult = readJson(STORAGE_KEYS.guidedResult, null);
  $effect(() => {
    if (!storedResult || !config || !outputFolders.length || jobActive) return;
    const stored = storedResult;
    storedResult = null;
    if (resultFolder) return;
    if (outputFolders.some((f) => f.name === stored.folder && f.has_video)) {
      // The period is not kept elsewhere; the rest of the state is
      if (!dateFrom && !dateTo) {
        dateFrom = stored.dateFrom ?? '';
        dateTo = stored.dateTo ?? '';
      }
      historyFolder = stored.folder;
      editBase = stored.base ?? null;
    } else rememberResult(null);
  });

  // Only the settings of an earlier run (filters, format, video, music, intro
  // and outro); person, sources and period stay as they are.
  function settingsFromRun(run) {
    if (!config || !run.processing || !run.video) return;
    const next = $state.snapshot(config);
    next.processing = $state.snapshot(run.processing);
    next.video = $state.snapshot(run.video);
    config = keepGlobal(next);
    closeRightOf('left');
    pane = 'create';
  }

  function handleFolderDeleted(name) {
    if (jobStatus === JOB_STATUS.completed && (name === null || name === completedFolderName)) {
      jobStatus = JOB_STATUS.idle;
      progress = { completed: 0, total: 0, message: '' };
    }
    if (historyFolder && (name === null || name === historyFolder)) {
      historyFolder = null;
      rememberResult(null);
    }
    if (histDetail && (name === null || name === histDetail)) closeRightOf('pane');
    loadOutputFolders();
  }
  // The result panel has nothing to show any more
  $effect(() => {
    if (!resultFolder && pane === 'result') closeRightOf('left');
  });

  // Start the next timelapse: no person, all photos, no period, back to step 1.
  // Intro and outro belong to the person and go back to the defaults; the
  // other settings stay (Advanced resets them).
  async function newTimelapse() {
    if (!confirm(t('confirm.new'))) return;
    // The settings and the step choice of the standard (Settings); global
    // values (versions to keep, workers) stay
    if (config) {
      try {
        await loadStandard();
        const next = $state.snapshot(config);
        next.processing = JSON.parse(JSON.stringify(std.config.processing));
        next.video = JSON.parse(JSON.stringify(std.config.video));
        config = keepGlobal(next);
      } catch (e) {
        saveState = await handleError(t('err.defaults'), e);
      }
    }
    details.name = '';
    details.forWhom = '';
    details.note = '';
    details.steps = null;
    saveDetails();
    closeRightOf('left');
    historyFolder = null;
    rememberResult(null);
    if (!busy && jobStatus !== JOB_STATUS.idle) {
      jobStatus = JOB_STATUS.idle;
      progress = { completed: 0, total: 0, message: '' };
    }
    person = null;
    writeJson(STORAGE_KEYS.selectedPerson, null);
    setPicked([]);
    dateFrom = '';
    dateTo = '';
    closed = new Set();
    writeJson(STORAGE_KEYS.guidedClosedBoxes, []);
    pane = 'details';
    await tick();
    document.querySelector('.guided .col')?.scrollTo({ top: 0, behavior: 'smooth' });
  }

  // ---------- Texts for the boxes on the left ----------
  let sharesSummary = $derived.by(() => {
    // As in Mosaik: active links and their views
    if (!shares.list.length) return t('shares.noneYet');
    const active = shares.list.filter((s) => !s.expires_at || new Date(s.expires_at).getTime() > Date.now());
    return t('shares.sum', { n: active.length, views: active.reduce((sum, s) => sum + (s.views ?? 0), 0) });
  });
  let lock = $derived(!person);
  // Tick after a step's title (Mosaik decision 10): the person is chosen; the
  // settings steps hold valid values as soon as a person is chosen; "Create"
  // once a video exists for the current settings.
  let settingsDone = $derived(!!person && !!config);
  let createDone = $derived(!!resultFolder && !resultStale && !jobActive);

  // Logo link: plain click resets the view to the start instead of reloading
  function goHome(e) {
    if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    closeRightOf('left');
    document.querySelector('.guided .col')?.scrollTo({ top: 0 });
  }
  let activeFilters = $derived(config ? FILTERS.filter((f) => config.processing[f.key].enabled) : []);
  let periodSummary = $derived.by(() => {
    const day = (d) => new Date(d + 'T00:00').toLocaleDateString(locale());
    let s =
      dateFrom || dateTo
        ? t('period.fromTo', { from: dateFrom ? day(dateFrom) : t('period.fromStart'), to: dateTo ? day(dateTo) : t('period.today') })
        : t('period.allDates');
    const ti = config?.processing.time_interval;
    if (ti?.enabled) s += t('period.atMostSum', { n: ti.max_photos, range: t('period.' + ti.time_range) });
    return s;
  });
  // Short summary of a step's settings, of the current timelapse or of the
  // standard (step 1 and Settings)
  function stepSum(step, fromStd) {
    const c = fromStd ? std.config : config;
    if (!c) return '';
    const p = c.processing;
    const v = c.video;
    switch (step) {
      case 'details':
        return details.name || t('det.noNameYet');
      case 'person':
        return person?.name || t('det.noPerson');
      case 'albums':
        return picked.length === 0 ? t('det.allAlbums') : t('det.nAlbums', { n: picked.length });
      case 'period': {
        const ti = p.time_interval;
        if (!ti?.enabled) return t('period.allDates');
        return t('det.atMost', { n: ti.max_photos, range: t('period.' + ti.time_range) });
      }
      case 'quality': {
        const on = FILTERS.filter((f) => p[f.key]?.enabled);
        return t('quality.active', { n: on.length, total: FILTERS.length });
      }
      case 'format': {
        const [fw, fh] = frameSize(p.output);
        return `${fw} × ${fh} px, ${p.timestamp?.enabled ? t('format.dateSum', { pos: POSITIONS[p.timestamp.position] ?? '' }) : t('format.noDate')}`;
      }
      case 'video': {
        const n = (v.music_tracks ?? []).length;
        return `${v.framerate} fps, ${n ? t('music.nTracks', { n }) : t('music.none')}`;
      }
      case 'intro':
      case 'outro': {
        const card = v[step];
        if (!card?.enabled) return t(step === 'intro' ? 'titles.offIntro' : 'titles.offOutro');
        return t('titles.boxSecs', { secs: Number(card.duration_secs) });
      }
    }
    return '';
  }
  // Step 1 "Use a template" (as Puzzle, decision 64): earlier timelapses with a video
  let templates = $derived(
    outputFolders
      .filter((f) => f.has_video && f.has_run)
      .map((f) => ({ id: f.name, label: `${f.display_name ?? f.person ?? f.name}${f.version ? ' · ' + formatFolderVersion(f.version) : ''}` }))
  );
  // Takes over the settings of an earlier timelapse, without person, sources and name
  // (as "Take over settings only"); steps that differ from the standard get a tick
  async function templateFromRun(name) {
    const res = await fetch(`${API.output}/${encodeURIComponent(name)}/run`);
    if (!res.ok) throw new Error(String(res.status));
    const run = await res.json();
    if (!config || !run.processing || !run.video) throw new Error('no settings');
    const next = $state.snapshot(config);
    next.processing = $state.snapshot(run.processing);
    next.video = $state.snapshot(run.video);
    config = keepGlobal(next);
    if (std.config) {
      const mine = $state.snapshot(config);
      details.steps = CHOOSABLE.filter((step) => {
        const a = structuredClone(mine);
        const b = structuredClone(mine);
        copyStep(step, mine, a);
        copyStep(step, std.config, b);
        return JSON.stringify(a) !== JSON.stringify(b);
      });
    } else details.steps = [...CHOOSABLE];
    saveDetails();
  }
  // A step was unticked in step 1: back to the values of the standard
  function onDetailsStep(step, on) {
    if (!on && std.config && config) {
      const next = $state.snapshot(config);
      copyStep(step, std.config, next);
      config = next;
    }
  }
  // Settings > Standard: the current timelapse as standard
  function currentAsStd() {
    const c = $state.snapshot(config);
    return { processing: c.processing, video: c.video };
  }

  // Preview stills of the intro and outro, shown in their boxes and panels
  let introBody = $derived(previewBody(config?.video.intro));
  let outroBody = $derived(previewBody(config?.video.outro));
  $effect(() => {
    const body = introBody;
    const timer = setTimeout(() => requestPreview('intro', body), 500);
    return () => clearTimeout(timer);
  });
  $effect(() => {
    const body = outroBody;
    const timer = setTimeout(() => requestPreview('outro', body), 500);
    return () => clearTimeout(timer);
  });
  let photoLine = $derived(
    loadingCount
      ? t('count.counting')
      : assetCount
        ? t('count.photosOf', { n: assetCount.assets_with_faces, name: person?.name || t('common.unnamed') })
        : ''
  );

  // The whole box opens its panel (as Puzzle 0.1.14): a click into a box with
  // [>] in its head, into a setting row or into a section head with [>] acts
  // like the click on the [>] (again: closes). Controls inside keep their own
  // click; the box does not become a button, keyboard and screen readers keep
  // using the [>].
  const BOX_SELECTOR = '.guided section.box, .guided .settingRow, .guided .sectionHead, .guided .clBox';
  const CONTROLS = 'a,button,input,label,select,textarea,summary,[contenteditable]:not([contenteditable="false"])';
  function boxLead(box) {
    return box.querySelector(':scope > .boxHead > .paneBtn, :scope > .settingOpen, :scope > .clBoxHead > .paneBtn');
  }
  function onBoxClick(e) {
    if (e.defaultPrevented || !(e.target instanceof Element)) return;
    if (e.target.closest(CONTROLS)) return;
    const box = e.target.closest(BOX_SELECTOR);
    const lead = box && boxLead(box);
    // Selected text: do not open
    if (!lead || lead.disabled || String(getSelection()).trim()) return;
    lead.click();
  }
</script>

{#snippet welcome()}
  <WelcomePane
    {dark}
    folders={outputFolders}
    shareList={shares.list}
    tracks={music.tracks?.length ?? 0}
    onopen={openPane}
    onchangelog={() => {
      openPane('about');
      openPane2('changelog');
    }}
    onfolder={openFromShares}
    onlink={(token) => {
      shareFocus = token;
      openPane('shares');
    }}
  />
{/snippet}

<svelte:window bind:innerWidth onkeydown={onKeydown} />
<svelte:document onclick={onBoxClick} />

<div class="guided">
  <header>
    <!-- Logo and title link to the start: all panels closed (Mosaik decision 6) -->
    <a class="brand" href="/" onclick={goHome}>
      <img class="logo" src={dark ? '/brand/icon-timelapse-dark.svg' : '/brand/icon-timelapse-light.svg'} alt="" />
      <span class="brandText">
        <h1>{t('app.name')}</h1>
        <!-- Family brand line, the same in every language (marken-uebersicht) -->
        <span class="tagline">Face timelapses from your Immich library</span>
      </span>
    </a>
    <!-- Always there: it also pushes the controls to the right -->
    <nav class="crumbs" aria-label={t('crumb.path')}>
      {#if stack.length > 1}
        {#each stack as p, i (p.id)}
          {#if i === stack.length - 1}
            <span class="now">{p.label}</span>
          {:else}
            <button type="button" onclick={() => closeRightOf(p.id)}>{p.label}</button><span class="sep">&gt;</span>
          {/if}
        {/each}
      {/if}
    </nav>
    <ProfileButton view="guided" onview={onswitch} />
  </header>

  {#if !connected}
    <div class="card notConnected">
      <p>{t('conn.title')}</p>
      {#if immich.status === 'checking'}
        <p class="muted">{t('immich.checking')}</p>
      {:else if immich.error}
        <p class="err">{immich.error}</p>
        <p><button type="button" onclick={checkConnection}>{t('immich.retry')}</button></p>
      {/if}
      <p class="muted">{t('conn.backend')}</p>
      <p class="muted">
        {t('conn.key')}
        <code>asset.download</code>, <code>asset.read</code>, <code>asset.view</code>, <code>person.read</code>,
        <code>album.read</code>, <code>server.about</code>.
        <a href="https://immich.app/docs/features/command-line-interface#obtain-the-api-key" target="_blank" rel="noopener noreferrer">{t('conn.docs')}</a>
      </p>
      <p class="mt"><button type="button" onclick={() => onswitch('classic')}>{t('conn.back')}</button></p>
    </div>
  {:else}
    <main bind:clientWidth={pageW} style:grid-template-columns={narrow ? null : fit.cols}>
      <!-- Left: the process -->
      <div class="col" class:offLeft={off('left')}>
        {#if narrow && !pane && !admin}
          <section class="card welcomeTop welcomeBody">{@render welcome()}</section>
        {/if}
        {#if jobActive}
          {@const video = jobStatus === JOB_STATUS.compiling}
          <section class="card jobBar" role="status">
            <p>
              <strong>{busy ? t('job.running', { name: jobName }) : t('job.waiting', { name: jobName })}</strong>
              {#if jobStatus === JOB_STATUS.cancelling}
                <span class="muted">· {t('create.cancelling')}</span>
              {:else if busy}
                <span class="muted"
                  >· {video ? t('create.phase2') : t('create.phase1')}{progress.total && (!video || progress.completed)
                    ? `: ${t('create.xOfY', { x: fmt(progress.completed), y: fmt(progress.total) })}`
                    : ''}</span
                >
              {/if}
            </p>
            <div class="btnRow">
              <button type="button" onclick={showJob}>{t('job.show')}</button>
              {#if busy}
                <button type="button" class="danger" disabled={stopping || jobStatus === JOB_STATUS.cancelling} onclick={cancelJob}
                  >{t('common.cancel')}</button
                >
              {/if}
            </div>
          </section>
        {/if}
        <section class="card kind">
          <!-- As Puzzle and Reels: what to make today; guided or classic lives in the profile menu -->
          <h2>{t('family.ask')}</h2>
          <div class="btnRow">
            <button type="button" class="primary" disabled={busy} title={busy ? t('job.newBusy') : null} onclick={newTimelapse}>{t('view.new')}</button>
            {#if familyOthers}
              <button type="button" class="familyBtn" class:on={pane === 'family'} title={t('family.openTitle')} onclick={() => openPane('family')}>{t('family.open')}</button>
            {/if}
          </div>
          {#if configError}<p class="err mt">{configError}</p>{/if}
          {#if saveText}<p class="mt" class:muted={!saveFailed} class:err={saveFailed}>{saveText}</p>{/if}
        </section>

        <div id="g-box-history">
          <Box title={t('history.title')} paneOpen={pane === 'history'} onopen={() => openPane('history')}>
            <p class="muted">
              {outputFolders.length === 0 ? t('history.noneYet') : lastMade ? t('history.sum', { n: outputFolders.length, date: lastMade }) : t('history.n', { n: outputFolders.length })}
            </p>
          </Box>
        </div>

        <div id="g-box-details">
          <Box title={stepL('details')} done={!!details.name.trim()} paneOpen={pane === 'details'} onopen={() => openPane('details')}>
            <p><strong>{details.name || t('det.noNameYet')}</strong>{#if details.forWhom}<br /><span class="muted">{details.forWhom}</span>{/if}</p>
            <p class="muted">{t('det.ownSum', { n: ownSteps().length, total: CHOOSABLE.length })}</p>
          </Box>
        </div>

        <div id="g-box-person">
          <Box title={stepL('person')} done={!!person} paneOpen={pane === 'person'} onopen={() => openPane('person')}>
            {#if person}
              <div class="sumPerson">
                <span class="avatar sm">
                  {(person.name || '?').charAt(0).toUpperCase()}
                  <img src="/api/people/{encodeURIComponent(person.id)}/thumbnail" alt="" onerror={(e) => e.currentTarget.remove()} />
                </span>
                <span><strong>{person.name || t('common.unnamed')}</strong><br /><span class="muted">{photoLine}</span></span>
              </div>
            {:else}
              <p class="muted">{t('person.none')}</p>
            {/if}
          </Box>
        </div>

        <div id="g-box-albums">
          <Box
            title={stepL('albums')}
            toggle
            closed={closed.has('albums')}
            ontoggle={() => toggleBox('albums')}
            locked={lock}
            done={settingsDone}
            paneOpen={pane === 'albums'}
            onopen={() => openPane('albums')}
            summary={picked.length === 0 ? t('albums.all') : picked.map(pickedText).join(', ')}
          >
            <fieldset disabled={lock || busy}>
              <label class="check" style="margin-top:0">
                <input
                  type="checkbox"
                  checked={picked.length === 0}
                  onchange={(e) => {
                    if (e.currentTarget.checked) setPicked([]);
                    else {
                      e.currentTarget.checked = true; // choosing albums happens in the panel
                      if (pane !== 'albums') openPane('albums');
                    }
                  }}
                />
                {t('albums.all')}
              </label>
              {#if picked.length > 0}
                <p class="lbl">{t('albums.chosen')}</p>
                {#each picked as a (a.id)}
                  <div class="pickedRow">
                    <span>{pickedText(a)}</span>
                    <button type="button" title={t('common.remove')} aria-label={t('albums.remove', { name: a.name })} onclick={() => setPicked(picked.filter((x) => x.id !== a.id))}>×</button>
                  </div>
                {/each}
              {/if}
              {#if photoLine}<p class="mt">{photoLine}</p>{/if}
            </fieldset>
          </Box>
        </div>

        <div id="g-box-period">
          <Box title={stepL('period')} locked={lock} done={!!person} paneOpen={pane === 'period'} onopen={() => openPane('period')}>
            {#if !isOwn('period')}<span class="stdTag" title={t('det.stdTagT')}>{t('det.stdTag')}</span>{/if}
            <p class:muted={lock}>{periodSummary}</p>
          </Box>
        </div>

        <div id="g-box-quality">
          <Box title={stepL('quality')} locked={lock || !config} done={settingsDone} paneOpen={pane === 'quality'} onopen={() => openPane('quality')}>
            {#if !isOwn('quality')}<span class="stdTag" title={t('det.stdTagT')}>{t('det.stdTag')}</span>{/if}
            {#if config}
              <p>{t('quality.active', { n: activeFilters.length, total: FILTERS.length })}</p>
              <p class="muted">{activeFilters.map((f) => f.title).join(', ') || t('quality.allUsed')}</p>
            {:else}
              <p class="muted">{t('common.loadingSettings')}</p>
            {/if}
          </Box>
        </div>

        <div id="g-box-format">
          <Box title={stepL('format')} locked={lock || !config} done={settingsDone} paneOpen={pane === 'format'} onopen={() => openPane('format')}>
            {#if !isOwn('format')}<span class="stdTag" title={t('det.stdTagT')}>{t('det.stdTag')}</span>{/if}
            {#if config}
              {@const p = config.processing}
              {@const [fw, fh] = frameSize(p.output)}
              <p class="muted">
                {p.output.aspect_ratio ?? '1:1'}, {fw} × {fh} px, {t('format.eyesSum', { n: (Number(p.alignment.eye_distance) * 100).toFixed(0) })}<br />
                {p.timestamp.enabled ? t('format.dateSum', { pos: POSITIONS[p.timestamp.position] ?? '' }) : t('format.noDate')}
              </p>
            {:else}
              <p class="muted">{t('common.loadingSettings')}</p>
            {/if}
          </Box>
        </div>

        <div id="g-box-video">
          <Box title={stepL('video')} locked={lock || !config} done={settingsDone} paneOpen={pane === 'video'} onopen={() => openPane('video')}>
            {#if !isOwn('video')}<span class="stdTag" title={t('det.stdTagT')}>{t('det.stdTag')}</span>{/if}
            {#if config}
              {@const v = config.video}
              <p class="muted">
                {v.fit_to_duration
                  ? t('video.fpsDuration', { len: formatDuration(Number(v.target_duration_secs)) })
                  : v.fit_to_music && (v.music_tracks ?? []).length
                    ? t('video.fpsMusic')
                    : `${v.framerate} fps`},
                {CODECS[v.codec] ?? v.codec}, CRF {v.crf}<br />
                {(v.music_tracks ?? []).length ? t('music.nTracks', { n: v.music_tracks.length }) : t('music.none')}
              </p>
            {:else}
              <p class="muted">{t('common.loadingSettings')}</p>
            {/if}
          </Box>
        </div>

        <div id="g-box-intro">
          <Box title={stepL('intro')} locked={lock || !config} done={settingsDone} paneOpen={pane === 'intro'} onopen={() => openPane('intro')}>
            {#if !isOwn('intro')}<span class="stdTag" title={t('det.stdTagT')}>{t('det.stdTag')}</span>{/if}
            {#if config}
              <TitleCardSummary card={config.video.intro} which="intro" />
            {:else}
              <p class="muted">{t('common.loadingSettings')}</p>
            {/if}
          </Box>
        </div>

        <div id="g-box-outro">
          <Box title={stepL('outro')} locked={lock || !config} done={settingsDone} paneOpen={pane === 'outro'} onopen={() => openPane('outro')}>
            {#if !isOwn('outro')}<span class="stdTag" title={t('det.stdTagT')}>{t('det.stdTag')}</span>{/if}
            {#if config}
              <TitleCardSummary card={config.video.outro} which="outro" />
            {:else}
              <p class="muted">{t('common.loadingSettings')}</p>
            {/if}
          </Box>
        </div>

        <div id="g-box-create">
          <Box title={stepL('create')} locked={lock && !jobActive} done={createDone} paneOpen={pane === 'create'} onopen={() => openPane('create')}>
            {#if jobStatus === JOB_STATUS.cancelling}
              <p class="muted">{t('create.cancelling')}</p>
            {:else if busy}
              {@const video = jobStatus === JOB_STATUS.compiling}
              <p class="muted">
                {video ? t('create.phase2') : t('create.phase1')}{progress.total && (!video || progress.completed)
                  ? `: ${t('create.xOfY', { x: fmt(progress.completed), y: fmt(progress.total) })}`
                  : ''}
              </p>
              {#if progress.total && (!video || progress.completed)}
                <progress max={progress.total} value={progress.completed}></progress>
              {:else}
                <progress></progress>
              {/if}
            {:else if jobStatus === JOB_STATUS.error}
              <p class="err">{progress.message || t('create.failed')}</p>
            {:else if jobStatus === JOB_STATUS.completed && progress.video_millis != null}
              <p class="muted">{t('create.doneSum', { took: formatDuration(progress.video_millis / 1000), len: formatDuration(progress.video_secs) })}</p>
            {:else if !person}
              <p class="muted">{t('create.choosePerson')}</p>
            {:else}
              <p class="muted">{photoLine || person.name} · {t('create.ready')}</p>
            {/if}
          </Box>
        </div>

        <div id="g-box-result">
          <Box title={stepL('result')} locked={!resultFolder} paneOpen={pane === 'result'} onopen={() => openPane('result')}>
            <p class="muted">
              {#if !resultFolder}
                {t('result.noneYet')}
              {:else if historyFolder}
                {t('result.opened')} {resultFolder}
                {#if resultStale}<br /><em>{t('result.staleShort')}</em>{/if}
              {:else}
                {t('result.finished')} {resultFolder}
              {/if}
            </p>
          </Box>
        </div>

        <div id="g-box-shares">
          <Box title={t('shares.title')} paneOpen={pane === 'shares'} onopen={() => openPane('shares')}>
            <p class="muted">{sharesSummary}</p>
          </Box>
        </div>

        <!-- O11: one box for everything about the app itself -->
        <div id="g-box-admin">
          <Box title={t('admin.title')} paneOpen={admin} onopen={toggleAdmin}>
            <p class="muted adminSum">
              {#if adminSum.head}<span class={adminSum.level}>{adminSum.head}</span>{' · '}{/if}{adminSum.rest}
            </p>
          </Box>
        </div>
      </div>

      <!-- Blade «Administration» (O11): always in the page, the Jobs row lives in it -->
      <Pane title={t('admin.title')} level={1} hidden={!admin} offLeft={off('admin')} onclose={() => closeRightOf('left')}>
        <p class="adminIntro">{t('admin.intro')}</p>
        <div class="adminRows">
          {#snippet adminRow(name, title, sum, warn = '')}
            <div class="hpj-box hpj-arow">
              <!-- the whole row opens the panel (as the Jobs row); keys use the [>] button -->
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <div class="hpj-brow" class:on={pane === name} onclick={() => openPane(name)}>
                <span class="hpj-bl">{title}</span>
                <button type="button" class="paneBtn" aria-label={t('box.open', { title })} onclick={(e) => { e.stopPropagation(); openPane(name); }}>&gt;</button>
                <p class="hpj-sum">{sum}{#if warn}{' · '}<span class="warn">{warn}</span>{/if}</p>
              </div>
            </div>
          {/snippet}
          {@render adminRow('settings', t('settings.title'), t('settings.sum'))}
          {@render adminRow('stats', t('stats.title'), statsSummary)}
          <div id="g-row-jobs" bind:this={jobsRowEl}></div>
          {@render adminRow('protocol', t('log.title'), t('log.sum'))}
          {@render adminRow(
            'about',
            t('about.title'),
            (appVersion || '…') + (immich.version && immich.status !== 'error' ? ' · Immich ' + immich.version.replace(/^v/, '') : ''),
            immich.status === 'error' ? t('admin.noImmich') : '',
          )}
        </div>
      </Pane>

      <!-- Start page while no panel is open (as Puzzle) -->
      <!-- Blades of the Jobs box (filled by hp-jobs.js, so always in the page) -->
      <div class="jobsArea" class:offLeft={off('jobs')} style:display={jobsOpen ? null : 'none'} bind:this={jobsBladesEl}></div>

      {#if !pane && !admin && !narrow}
        <aside class="pane l1 welcomePane" aria-label={t('home.welcome')}>
          <div class="panel welcomeBody">{@render welcome()}</div>
        </aside>
      {/if}

      <!-- Level 1: the panel of a step -->
      {#if pane}
        <Pane title={paneTitle(pane)} level={1} offLeft={off('pane')} steps={stepNav(pane)} onclose={() => closeRightOf(ADMIN_PANES.has(pane) ? 'admin' : 'left')}>
          {#if pane === 'family'}
            <FamilyPane {family} />
          {:else if pane === 'details'}
            <DetailsPane stepLabel={stepL} {stepSum} onstep={onDetailsStep} {templates} ontemplate={templateFromRun} onstart={() => openPane('person')} disabled={busy} />
          {:else if pane === 'protocol'}
            <ProtocolPane />
          {:else if pane === 'stats'}
            <StatsPane />
          {:else if pane === 'about'}
            <AboutPane {immich} onretry={checkConnection} changelogOpen={pane2 === 'changelog'} onchangelog={() => openPane2('changelog')} />
          {:else if pane === 'settings'}
            {#if config}
              <!-- Decision 76: standard first, then own settings, then the address of the live links -->
              <StandardSection stepLabel={stepL} {stepSum} current={currentAsStd} />
              <SettingsPane bind:config />
            {:else}<p class="muted">{t('common.loading')}</p>{/if}
          {:else if pane === 'shares'}
            <SharesPane folders={outputFolders} onopen={openFromShares} bind:focus={shareFocus} />
          {:else if pane === 'history'}
            <HistoryPane
              folders={outputFolders}
              current={histDetail ?? resultFolder}
              running={jobActive ? (progress.output_folder ?? null) : null}
              disabled={busy} onopen={openHistDetail} ondeleted={handleFolderDeleted} />
          {:else if pane === 'person'}
            <PeoplePane
              {people}
              loading={peopleState.loading}
              error={peopleState.error}
              selectedId={person?.id}
              disabled={busy}
              onselect={selectPerson}
            />
          {:else if pane === 'albums'}
            <AlbumsPane
              albums={albumList}
              people={otherPeople}
              {recipients}
              {recipientsError}
              counts={coCounts}
              loading={albumState.loading || peopleState.loading}
              error={albumState.error}
              {picked}
              disabled={busy}
              onchange={setPicked}
              onpeopletab={loadCoCounts}
            />
          {:else if pane === 'period'}
            <PeriodPane bind:dateFrom bind:dateTo bind:config disabled={busy} />
          {:else if pane === 'quality' && config}
            <fieldset disabled={busy}><QualityPane bind:config open2={pane2} onopen={openPane2} {selection} /></fieldset>
          {:else if pane === 'format' && config}
            <fieldset disabled={busy}>
              <FormatPane bind:config dateOpen={pane2 === 'date'} ondate={() => openPane2('date')} />
            </fieldset>
          {:else if pane === 'video' && config}
            <fieldset disabled={busy}>
              <VideoPane bind:config {music} musicOpen={pane2 === 'music'} onmusic={() => openPane2('music')} />
            </fieldset>
          {:else if (pane === 'intro' || pane === 'outro') && config}
            <fieldset disabled={busy}>
              {#key pane}
                <TitlesPane bind:config which={pane} pickOpen={pane2 === 'pick'} onpick={() => openPane2('pick')} />
              {/key}
            </fieldset>
          {:else if pane === 'create'}
            <CreatePane
              {person}
              albums={picked.map((p) => ({ id: p.id, name: pickedText(p) }))}
              {dateFrom}
              {dateTo}
              bind:config
              {assetCount}
              {loadingCount}
              {jobStatus}
              {progress}
              {busy}
              {starting}
              onstart={startProcessing}
              onresult={() => goStep(STEPS.length - 1)}
              openedResult={historyFolder && !busy && jobStatus === JOB_STATUS.idle ? historyFolder : null}
              stale={resultStale}
              {reviewOpen}
              onreview={toggleReview}
              onfinish={finishVideo}
              {finishing}
              {pickSel}
            />
          {:else if pane === 'result' && resultFolder}
            <ResultPane folderName={resultFolder} folder={resultInfo} stamp={resultStamp} photosOpen={right} onphotos={togglePhotos} {shareOpen} onshare={toggleShare} stale={resultStale} onrecreate={() => openPane('create')} />
          {:else}
            <p class="muted">{t('common.loading')}</p>
          {/if}
        </Pane>
      {/if}

      <!-- Level 2: details of a setting -->
      {#if pane2 === 'changelog'}
        <Pane title={pane2Title(pane2)} level={2} offLeft={off('pane2')} onclose={() => closeRightOf('pane')}>
          <ChangelogPane />
        </Pane>
      {:else if pane2 && config}
        <Pane title={pane2Title(pane2)} level={2} offLeft={off('pane2')} onclose={() => closeRightOf('pane')}>
          <fieldset disabled={busy}>
            {#if pane2 === 'adv'}
              <AdvancedPane bind:config onreset={resetToDefaults} />
            {:else if pane2 === 'date'}
              <DatePane bind:config />
            {:else if pane2 === 'pick'}
              <ImagePickerPane bind:config which={titleWhich} albums={albumList} openAlbumId={pickAlbum?.id} onalbum={openPickAlbum} />
            {:else if pane2 === 'music'}
              <MusicPane bind:config {music} loading={musicState.loading} error={musicState.error} onrefresh={loadMusic} />
            {:else}
              <FilterDetail bind:config key={pane2.slice(2)} {selection} />
            {/if}
          </fieldset>
        </Pane>
      {/if}

      <!-- Level 2: details of a timelapse from the history -->
      {#if histDetail && histInfo}
        <Pane title={histTitle} level={2} offLeft={off('hist')} onclose={() => closeRightOf('pane')}>
          <HistoryDetail folder={histInfo} disabled={busy} watchOpen={histSub === 'video'} onwatch={() => toggleHistSub('video')} photosOpen={histSub === 'photos'} onphotos={() => toggleHistSub('photos')} onedit={editFromRun} onsettings={settingsFromRun} />
        </Pane>
      {/if}

      <!-- Level 3: video of the timelapse from the history; Done goes back to its details -->
      {#if histDetail && histInfo && histSub === 'video'}
        <Pane title={t('hist.watch')} level={3} offLeft={off('histVideo')} onclose={() => closeRightOf('hist')}>
          {#key histDetail}
            <video
              controls
              autoplay
              playsinline
              src={`/output/${encodeURIComponent(histDetail)}/${encodeURIComponent(histDetail)}.mp4?v=${resultStamp}`}
            >
              <track kind="captions" />
            </video>
          {/key}
          <p class="muted mt">{histTitle}</p>
        </Pane>
      {/if}

      <!-- Level 3: used photos of the timelapse from the history; Done goes back to its details -->
      {#if histDetail && histInfo && histSub === 'photos'}
        <Pane title={t('common.usedPhotos')} level={3} wide offLeft={off('histPhotos')} onclose={() => closeRightOf('hist')}>
          {#key histDetail}
            <GalleryView folderName={histDetail} onBack={() => closeRightOf('hist')} disabled={busy} />
          {/key}
        </Pane>
      {/if}

      <!-- Level 2: pick the prepared photos before the video is made -->
      {#if reviewOpen && progress.awaiting_review && progress.output_folder}
        <Pane title={t('review.title')} level={2} offLeft={off('review')} onclose={() => closeRightOf('pane')}>
          {#key progress.output_folder}
            <ReviewPane
              folderName={progress.output_folder}
              onsaving={(p) => (reviewSave = p)}
              onchange={(sel) =>
                (pickSel = { folder: progress.output_folder, used: sel.images.length, all: sel.images.length + sel.excluded.length })}
            />
          {/key}
        </Pane>
      {/if}

      <!-- Level 3: photos of the album opened in the image picker -->
      {#if pane2 === 'pick' && pickAlbum && config}
        <Pane title={pickAlbum.name} level={3} offLeft={off('album')} onclose={() => closeRightOf('pane2')}>
          <fieldset disabled={busy}>
            <AlbumPhotosPane bind:config which={titleWhich} album={pickAlbum} />
          </fieldset>
        </Pane>
      {/if}

      <!-- Level 3: share the result -->
      {#if shareOpen && resultFolder}
        <Pane title={t('share.title')} level={3} offLeft={off('share')} onclose={() => closeRightOf('pane')}>
          {#key resultFolder}
            <SharePane folderName={resultFolder} defaultTitle={shareTitle} />
          {/key}
        </Pane>
      {/if}

      <!-- Level 3: the used photos -->
      {#if right && resultFolder}
        <Pane title={t('common.usedPhotos')} level={3} wide offLeft={off('right')} onclose={() => closeRightOf('pane')}>
          {#key resultFolder}
            <GalleryView folderName={resultFolder} onBack={() => closeRightOf('pane')} disabled={busy} />
          {/key}
        </Pane>
      {/if}
    </main>
  {/if}
  {#if toast}<div class="toast" role="status">{toast}</div>{/if}
</div>
