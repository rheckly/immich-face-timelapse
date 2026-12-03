import { defineConfig } from '@playwright/test';

// The server runs outside (see README.md): app on FT_APP, share port on FT_LINKS.
export default defineConfig({
  testDir: './tests',
  timeout: 60_000,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: process.env.FT_APP || 'http://localhost:5000',
    locale: 'de-CH',
    timezoneId: 'Europe/Zurich',
    screenshot: 'only-on-failure',
  },
});
