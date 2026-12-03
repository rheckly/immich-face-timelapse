# Browser tests (Playwright)

Tests against a running server. They catch every request to `/api/send`, so
nothing reaches an Umami server.

Server environment for `tests/umami.spec.js`:

| Variable | Value |
| --- | --- |
| `UMAMI_URL` | URL of an Umami tracker script (only loaded, never sent to) |
| `UMAMI_WEBSITE_ID` / `UMAMI_LINKS_ID` | any test ids, also given to the tests as `E2E_APP_ID` / `E2E_LINKS_ID` |
| `UMAMI_DOMAINS` | `localhost` |
| `SHARE_PUBLIC_URL` | `http://localhost:5001/face-timelapses` |

and an output folder `e2e` with a short `e2e.mp4` in VP9 (the test Chromium plays no H.264), e.g. `ffmpeg -f lavfi -i color=c=blue:s=160x120:d=2 -c:v libvpx-vp9 e2e.mp4`. Then, with the server on
`localhost:5000` and `:5001` (e.g. in the Playwright image on the server's
network):

```sh
npm ci   # or npm install
npx playwright test
```
