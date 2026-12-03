import { mount } from 'svelte';
import './styles/global.css';
import Root from './Root.svelte';
import { installAuthRedirect } from './lib/auth.js';
import { installUmami } from './lib/umami.js';

// With a login on the server, a 401 leads to the login page
installAuthRedirect();

// Optional Umami statistics of the app: on when the server has UMAMI_URL and UMAMI_WEBSITE_ID
fetch('/api/analytics')
  .then((r) => (r.ok ? r.json() : null))
  .then((u) => installUmami(u))
  .catch(() => {});

const target = document.getElementById('app');
if (target) {
  mount(Root, { target });
}
