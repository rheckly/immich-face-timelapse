// Changelog of the fork (rheckly/immich-face-timelapse, branch
// happy-pc) since it split from the original by ArnaudCrl.
//
// Newest version first. Each change: type NEW (feature), CHG (change), FIX
// (bug fix) or LNG (language / translation) and one sentence in German (Swiss spelling, "ss") and English.
// Work that is not pushed yet goes into the entry with `released: false`; on
// a release (push to happy-pc) set `released: true`, the date and the version
// from Cargo.toml, and start a new unreleased entry when the next change comes.
// The GitHub release of a version tag (ft-v1.2.3) gets its notes from here
// (scripts/release-notes.mjs, job "GitHub release" in ghcr.yml).

export const CHANGELOG = [
  {
    version: '1.0.39',
    date: '2026-12-05',
    released: true,
    changes: [
      { type: 'CHG', de: `Zwei Jobs-Blades nebeneinander haben den Abstand und die Trennlinie aus dem gemeinsamen Baustein (hp-jobs.css aus Smart Albums 674e68e, byte-gleich); auf dem Handy bleibt das Blade ohne Linie am linken Rand.`, en: `Two jobs blades side by side have the gap and the separator line of the shared building block (hp-jobs.css from Smart Albums 674e68e, byte-equal); on the phone the blade stays without a line on the left edge.` },
    ],
  },
  {
    version: '1.0.38',
    date: '2026-12-05',
    released: true,
    changes: [
      { type: 'CHG', de: `Auf dem Handy füllen die Blades «Jobs», «Monitor» und das Detail den ganzen Bildschirm, ohne Rand, Rahmen und runde Ecken, gleich wie die Administration.`, en: `On the phone the blades "Jobs", "Monitor" and the detail fill the whole screen, without margin, border or rounded corners, like the administration.` },
    ],
  },
  {
    version: '1.0.37',
    date: '2026-12-05',
    released: true,
    changes: [
      { type: 'CHG', de: `Jobs-Blades so hoch wie die eigenen Panels (GD B7, hp-jobs.js/hp-jobs.css aus Smart Albums neu übernommen, byte-gleich): «Jobs», «Monitor» und das Detail beginnen und enden auf der gleichen Höhe wie die Administration; das gilt auch, wenn nur ein Blade Platz hat. FT legt dafür die Variable --paneTop (Kopfzeile und Rand) an und verwendet sie für die Panels und den Baustein. Der Pfad steht klein im Blade-Kopf; Titel, ✕ und ‹, Fussleiste «Fertig» und Kopf ohne Linie sind wie bei der Administration. «Jobs» und «Monitor» zeigen ihre Zeilen als Karten, und bei schmalen Fenstern (ab 1280 px abwärts) erscheint nur noch ein Blade statt einer Seite, die quer scrollt (Stand Smart Albums 5e90aa8).`, en: `Jobs blades as high as the own panels (GD B7, hp-jobs.js/hp-jobs.css taken over again from Smart Albums, byte-equal): "Jobs", "Monitor" and the detail start and end at the same height as the administration; this also holds when only one blade fits. For this FT has the variable --paneTop (header and margin) and uses it for the panels and the building block. The path sits small in the blade head; title, ✕ and ‹, the «Done» footer and the head without a line are like the administration. «Jobs» and «Monitor» show their rows as cards, and in narrow windows (1280 px and below) only one blade appears instead of a page that scrolls sideways (Smart Albums 5e90aa8).` },
      { type: 'CHG', de: `Bei offener Administration ist die Startspalte immer ausgeblendet, unabhängig von der Fensterbreite; die Administration ist dafür so breit wie sonst die Startspalte. Der erste Eintrag im Pfad oben holt die Startspalte zurück und schliesst alle Blades. Bleibt nur ein Panel oder Blade sichtbar, nimmt es die ganze Breite (Entscheid 181).`, en: `With the administration open the start column is always hidden, whatever the window width; the administration has the width the start column has otherwise. The first entry of the path at the top brings the start column back and closes all blades. When only one panel or blade is visible, it takes the whole width (decision 181).` },
      { type: 'FIX', de: `Die Seite selbst scrollt nicht mehr: versteckte Vorlese-Texte der Schritte ragten unter der Schrittspalte hinaus und gaben eine zweite Scrollleiste.`, en: `The page itself no longer scrolls: hidden screen-reader texts of the steps reached below the step column and gave a second scrollbar.` },
    ],
  },
  {
    version: '1.0.36',
    date: '2026-12-05',
    released: true,
    changes: [
      { type: 'CHG', de: `Box «Administration» (O11): Sie ersetzt auf der Startseite die Boxen Einstellungen, Statistik, Protokoll und Über; «Geteilte Timelapse» bleibt. Die Box meldet zuerst Probleme («x Probleme · Jobs, Immich», orange oder bei Fehlern rot), sonst «Keine Probleme · <Version>». Ein Klick öffnet das Blade «Administration» mit einer Zeile pro Bereich (Einstellungen, Statistik, Jobs, Protokoll, Über); eine Zeile öffnet ihr bisheriges Panel rechts daneben. Das Profilmenü öffnet die Einstellungen weiter direkt, die alten Adressen (#settings, #stats, #protocol, #about) gelten weiter, neu ist #admin. Auf dem Handy ist jede Stufe ein eigener Bildschirm.`, en: `Box "Administration" (O11): on the start page it replaces the boxes Settings, Statistics, Protocol and About; "Shared timelapses" stays. The box reports problems first ("x problems · Jobs, Immich", orange or red for errors), else "No problems · <version>". A click opens the blade "Administration" with one row per area (Settings, Statistics, Jobs, Protocol, About); a row opens its former panel right of it. The profile menu still opens the settings directly, the old addresses (#settings, #stats, #protocol, #about) still work, #admin is new. On the phone each level is a screen of its own.` },
      { type: 'NEW', de: `Zeile «Jobs» in der Administration (gemeinsamer Baustein hp-jobs.js/hp-jobs.css aus Smart Albums, Stand f6948f4 mit Rahmen für «✕» und «‹», Zeitachse nach Platz und Option close, byte-gleich): Sie zeigt «x Probleme · y Jobs»; ein Klick öffnet rechts «Monitor» und «Jobs» und darin das Detail des Jobs «Timelapse/Video» mit seinen Läufen nach Tag. Die Blades sind bildschirmhoch, ihr Inhalt scrollt, unten steht «Fertig»; Esc schliesst das oberste Blade, auf dem Telefon zeigt die erste Ebene «✕» rechts. «×» und «‹» sind gerahmt und gleich gross wie der Schliessen-Knopf der FT-Panels, mit dem gleichen Zeichen «×», «Fertig» geht über die ganze Breite. Die Zeile folgt der Sprache der Seite, auch die Texte des Servers (Zusammenfassung, Einzelheiten). Ohne Knöpfe, denn Face-Timelapse startet seine Arbeit von Hand im Ablauf.`, en: `Row "Jobs" in the administration (shared building block hp-jobs.js/hp-jobs.css from Smart Albums, state f6948f4 with a frame for "✕" and "‹" , a timeline that fits its space and the option close, byte-equal): it shows "x problems · y jobs"; a click opens "Monitor" and "Jobs" on the right and in them the detail of the job "Timelapse/Video" with its runs by day. The blades are screen-high, their content scrolls, "Done" sits at the bottom; Esc closes the top blade, on the phone the first level shows "✕" on the right. "×" and "‹" are framed and sized like the close button of the FT panels, with the same character "×", "Done" spans the full width. The row follows the language of the page, the texts of the server too (summary, details). Without buttons, as Face-Timelapse starts its work by hand in the process.` },
      { type: 'NEW', de: `Läufe nach Tag (gleicher Vertrag wie Smart Albums): GET /api/internal/jobs/runs?job=&day=JJJJ-MM-TT gibt alle Läufe eines Tages, ?since= die Läufe danach (n bis 1000, ohne since bis 100; day mit since oder n gibt 400). Neu GET /api/internal/jobs/days?job= mit Läufen, Fehlern und Dauer pro Tag. Die Box liest dasselbe unter /api/jobs mit der Anmeldung der App.`, en: `Runs by day (same contract as Smart Albums): GET /api/internal/jobs/runs?job=&day=JJJJ-MM-TT gives all runs of a day, ?since= the runs after it (n up to 1000, without since up to 100; day with since or n gives 400). New GET /api/internal/jobs/days?job= with runs, errors and duration per day. The box reads the same under /api/jobs with the login of the app.` },
      { type: 'CHG', de: `Die Läufe liegen neu in job-runs/JJJJ-MM-TT.jsonl neben config.toml, eine Datei pro Tag, 90 Tage lang. Die bisherige job-runs.jsonl wird beim ersten Start einmal übernommen und bleibt als job-runs.jsonl.bak liegen.`, en: `Runs are now stored in job-runs/JJJJ-MM-TT.jsonl next to config.toml, one file per day, for 90 days. The former job-runs.jsonl is taken over once at the first start and stays as job-runs.jsonl.bak.` },
      { type: 'CHG', de: `hp-umami.js neu aus Smart Albums übernommen (6c19fea): das Beispiel im Kopfkommentar ist neutral («marke» statt «mosaic»); nur Kommentar, der Code bleibt gleich.`, en: `hp-umami.js taken over again from Smart Albums (6c19fea): the example in the header comment is neutral ("marke" instead of "mosaic"); comment only, the code is unchanged.` },
    ],
  },
  {
    version: '1.0.35',
    released: false,
    changes: [
      { type: 'CHG', de: `Der Schlüssel der internen Schnittstelle heisst nur noch SMART_HUB_API_KEY; der frühere Name SHARES_API_KEY wird nicht mehr gelesen. Das Startlog sagt «SMART_HUB_API_KEY: neu» oder «fehlt», ohne Werte.`, en: `The key of the internal interface is only SMART_HUB_API_KEY now; the former name SHARES_API_KEY is no longer read. The start log says "SMART_HUB_API_KEY: neu" or "fehlt", without values.` },
      { type: 'NEW', de: `Protokoll für Smart Albums (Vertrag api 1): GET /api/internal/protocol?n=&since= liefert das Protokoll als deutsche Sätze, die neusten zuerst, dazu das Ende jedes Laufs (fertig oder Fehler). Wer: der Name in der App, sonst «Smart Albums», «Gast» oder «System». Ohne Link-Codes, eingetippte Namen und Adressen. Nur auf dem App-Port mit dem Schlüssel SMART_HUB_API_KEY wie die Jobs-Schnittstelle.`, en: `Protocol for Smart Albums (contract api 1): GET /api/internal/protocol?n=&since= delivers the protocol as German sentences, newest first, plus the end of every run (done or error). Who: the name in the app, else "Smart Albums", "Gast" or "System". Without link codes, typed names and addresses. Only on the app port with the key SMART_HUB_API_KEY like the jobs interface.` },
    ],
  },
  {
    version: '1.0.34',
    released: false,
    changes: [
      { type: 'CHG', de: `Die Stack-Variable SHARES_API_KEY heisst neu SMART_HUB_API_KEY (Schlüssel für Link-Liste und Jobs-Hub von Smart Albums). Der alte Name gilt vorerst weiter, wenn der neue fehlt; sind beide gesetzt und verschieden, gilt der neue und das Log warnt. Beim Start steht im Log ohne Werte «SMART_HUB_API_KEY: neu», «alt (veraltet)» oder «fehlt».`, en: `The stack variable SHARES_API_KEY is now called SMART_HUB_API_KEY (key for the link list and the jobs hub of Smart Albums). The old name still works for now when the new one is missing; when both are set and differ, the new one wins and the log warns. At start the log says, without values, "SMART_HUB_API_KEY: neu", "alt (veraltet)" or "fehlt".` },
    ],
  },
  {
    version: '1.0.33',
    released: false,
    changes: [
      { type: 'NEW', de: `Statistik mit Umami über den gemeinsamen Baustein hp-umami.js aller Marken: Er kommt vom eigenen Server (/hp-umami.js, auf dem Link-Port auch unter dem Präfix) und steht vor dem Tracker, der über data-before-send="hpSend" jede Meldung durch ihn schickt. Gemeldet werden nur feste Pfade ohne Titel, mit dem Tag face-timelapse, auf Link-Seiten ohne Herkunft.`, en: `Statistics with Umami through the shared building block hp-umami.js of all brands: it comes from our own server (/hp-umami.js, on the link port also under the prefix) and sits before the tracker, which sends every report through it with data-before-send="hpSend". Only fixed paths are reported, without title, with the tag face-timelapse, on link pages without referrer.` },
      { type: 'NEW', de: `Neue Ereignisse in der App: «Erstellt», wenn ein Face-Timelapse fertig ist, «Geteilt» beim Erstellen eines Links (art link) und beim Herunterladen des QR-Codes (art qr), «Gespeichert» beim Herunterladen des Videos, jeweils mit quelle app. Auf der Link-Seite zählen «Like» (nur beim Einschalten) und «Gespeichert» beim Download.`, en: `New events in the app: "Erstellt" when a timelapse is finished, "Geteilt" when a link is created (art link) and when the QR code is downloaded (art qr), "Gespeichert" when the video is downloaded, each with quelle app. On the link page "Like" (only when switched on) and "Gespeichert" on a download count.` },
      { type: 'NEW', de: `Neue Variable UMAMI_DOMAINS (optional, durch Komma getrennt): Nur Besuche auf diesen Hosts zählen, Tests und Testumgebungen nicht.`, en: `New variable UMAMI_DOMAINS (optional, comma separated): only visits on these hosts count, tests and test setups do not.` },
      { type: 'CHG', de: `Die App meldet ihre Bereiche als /app/<panel> (/app/start ohne Panel, /app/klassisch in der klassischen Ansicht), Link-Seiten als /link/ und Hinweisseiten als /link/hinweis statt <präfix>/. Ein gesperrter Passwort-Link meldet den Grund «gesperrt» statt «passwort».`, en: `The app reports its areas as /app/<panel> (/app/start without a panel, /app/klassisch in the classic view), link pages as /link/ and hint pages as /link/hinweis instead of <prefix>/. A locked password link reports the reason "gesperrt" instead of "passwort".` },
    ],
  },
  {
    version: '1.0.32',
    released: false,
    changes: [
      { type: 'NEW', de: `Schnittstelle für den Jobs-Hub in Smart Albums (Vertrag api 1): GET /api/internal/jobs meldet den Job «render» (Timelapse/Video, extern, ohne Takt) mit Status running, ok oder error und dem letzten Lauf sowie das laufende Werk (Face-Timelapse oder Video) mit Fortschritt, Start und Abbrechen als Auftrag in der Warteschlange, GET /api/internal/jobs/runs liefert die letzten Läufe mit Dauer, Ergebnis und Einzelheiten, POST /api/internal/queue/{id}/cancel bricht das Werk ab. Nur auf dem App-Port und mit dem Schlüssel SHARES_API_KEY wie die Link-Liste; ohne Variable gibt es die Routen nicht. Jedes fertige, abgebrochene oder fehlgeschlagene Werk steht in job-runs.jsonl neben config.toml (die letzten 300), ohne Pfade und Adressen.`, en: `Interface for the jobs hub in Smart Albums (contract api 1): GET /api/internal/jobs reports the job "render" (timelapse/video, external, no beat) with status running, ok or error and the last run, plus the running work (timelapse or video) with progress, start and cancel as an order in the queue, GET /api/internal/jobs/runs delivers the last runs with duration, result and details, POST /api/internal/queue/{id}/cancel cancels the work. Only on the app port and with the key SHARES_API_KEY like the link list; without the variable the routes do not exist. Every finished, cancelled or failed work is written to job-runs.jsonl next to config.toml (the last 300), without paths and addresses.` },
    ],
  },
  {
    version: '1.0.31',
    released: false,
    changes: [
      { type: 'NEW', de: `Musik vorhören wie in Reels: Jeder Titel im Panel «Musik» hat ▶. Während ein Titel spielt, stehen «Spielt: Name» und der Player oben über der Liste und scrollen nicht mit. Der ▶ der spielenden Zeile ist gefüllt in der Akzentfarbe und stoppt und blendet den Player aus, ein anderer ▶ wechselt; es spielt immer nur ein Titel. Neu GET /api/music/{name} hinter dem Login, mit derselben Namensprüfung wie beim Hochladen und mit Spulen.`, en: `Preview music as in Reels: every track in the "Music" panel has ▶. While a track plays, "Playing: name" and the player sit at the top above the list and do not scroll with it. The ▶ of the playing row is filled in the accent colour and stops and hides the player, another ▶ switches; only one track plays at a time. New GET /api/music/{name} behind the login, with the same name check as the upload and with seeking.` },
      { type: 'CHG', de: `Panel «Musik» aufgebaut wie der Musikordner in Reels: oben «Titel suchen» und «Aktualisieren», pro Titel eine Zeile mit Rahmen (Häkchen, Platznummer bei mehreren gewählten, Name, Dauer, ▶), unten «Titel hochladen» und ein Satz, woher die Titel kommen und welche Formate gehen. Anzahlen heissen «Titel» statt «Stück». Während die Liste lädt, steht «Lädt …» statt «Musikordner nicht gefunden». Der Hinweis unten nennt keine falsche Schrittnummer mehr («stellst du links ein»).`, en: `Panel "Music" laid out like the music folder in Reels: "Search tracks" and "Refresh" at the top, one framed row per track (tick, position number when several are picked, name, duration, ▶), "Upload a track" at the bottom and a sentence on where the tracks come from and which formats work. While the list loads it says "Loading …" instead of "Music folder not found". The note at the bottom no longer names a wrong step number ("set on the left").` },
    ],
  },
  {
    version: '1.0.30',
    released: false,
    changes: [
      { type: 'NEW', de: `Box und Panel «Statistik» in der linken Spalte direkt über «Über» (wie Smart Albums), das Panel breit wie in Mosaik: Zeitraum 7 Tage, 30 Tage, 12 Monate, Alles oder von–bis in Zürcher Tagen; Kacheln Werke, aktive Links, Aufrufe, ♥ Likes und Tage mit Aufrufen mit Vergleich zur Vorperiode; Säulen «Aufrufe pro Tag», «Aufrufe nach Wochentag» und «Likes pro Tag»; Einstellungen der aktiven Links; Speicher mit Total, Ø pro Werk und den fünf grössten Werken; die zehn meistgesehenen Links, sortierbar. In der klassischen Ansicht steht die Statistik am Ende der Seite.`, en: `Box and panel "Statistics" in the left column right above "About" (as Smart Albums), the panel wide as in Mosaik: period 7 days, 30 days, 12 months, all or from–to in Zurich days; tiles works, active links, views, ♥ likes and days with views with a comparison to the previous period; columns "Views per day", "Views by weekday" and "Likes per day"; settings of the active links; storage with total, Ø per work and the five largest works; the ten most viewed links, sortable. In the classic view the statistics sit at the end of the page.` },
      { type: 'NEW', de: `Downloads werden gezählt, pro Link und Tag, wenn die Seite einen Download-Knopf hat (Video oder Fotos), mit denselben Regeln wie Aufrufe: keine Bots, einmal pro Adresse und halbe Stunde, ein fortgesetzter Download zählt nicht nochmals. Die Link-Liste für Smart liefert dazu Werke, Speicher und Downloads; neu gibt es GET /api/stats hinter dem Login.`, en: `Downloads are counted, per link and day, when the page has a download button (video or photos), with the rules of views: no bots, once per address and half hour, a resumed download does not count again. The link list for Smart also delivers works, storage and downloads; new GET /api/stats behind the login.` },
      { type: 'CHG', de: `«Über» ist in allen Marken gleich (Vorlage Puzzle): Die Box zeigt nur noch «Version · Immich Version», ohne Statuspunkt. Das Panel hat ohne Untertitel die Abschnitte Version, Immich mit Status, Dienste mit Punkt und Version (ohne «diese App»), Herkunft als Tabelle (Original, Stand, Branch), Lizenzen (Face-Timelapse selbst, danach alphabetisch die direkten Laufzeit-Abhängigkeiten, die mitgelieferten Programme und Svelte mit ihrer Lizenz), Mitgelieferte Daten (Modelle und Schriften) und Changelog mit «>» rechts; Linien nur zwischen den Abschnitten. Auch in der klassischen Ansicht gibt es jetzt «Über», unter der Statistik.`, en: `"About" is the same in all brands (template Puzzle): the box only shows "Version · Immich version", without a status dot. The panel, without a subtitle, has the sections Version, Immich with status, Services with dot and version (without "this app"), Origin as a table (original, based on, branch), Licenses (Face-Timelapse itself, then alphabetically the direct runtime dependencies, the shipped programs and Svelte with their licence), Bundled data (models and fonts) and Changelog with ">" on the right; lines only between the sections. The classic view now has "About" too, below the statistics.` },
      { type: 'CHG', de: `Textlinks ohne eigene Gestaltung haben die Akzentfarbe statt Browser-Blau, auch besucht, sind immer unterstrichen (beim Darüberfahren kräftiger) und zeigen beim Ansteuern mit der Tastatur einen Rahmen in der Akzentfarbe.`, en: `Text links without a style of their own take the accent colour instead of browser blue, visited too, are always underlined (thicker on hover) and show an outline in the accent colour when reached with the keyboard.` },
      { type: 'FIX', de: `«Über»: «Erstellt» zeigt Datum und Uhrzeit in Zürcher Zeit ohne Sekunden, z. B. «25.11.2026, 18:42», in beiden Sprachen gleich.`, en: `"About": "Built" shows date and time in Zurich time without seconds, e.g. "25.11.2026, 18:42", the same in both languages.` },
      { type: 'FIX', de: `Der Untertitel «Face timelapses from your Immich library» in der Kopfzeile wird wie in allen Marken erst unter 600 px ausgeblendet (bisher 640 px).`, en: `The subtitle "Face timelapses from your Immich library" in the header is hidden below 600 px as in all brands (was 640 px).` },
    ],
  },
  {
    version: '1.0.29',
    released: false,
    changes: [
      { type: 'FIX', de: `Eingabefelder sehen aus wie in Puzzle: Text, Passwort, Suche, Datum, E-Mail, Web-Adresse, Zahl, Auswahl und mehrzeilige Felder wie «Interne Notiz» haben denselben Hintergrund, Rahmen, Radius und Abstand, in hell und dunkel; Platzhalter sind gedämpft; Farbfelder haben denselben Rahmen und Radius.`, en: `Input fields look as in Puzzle: text, password, search, date, email, URL, number, select and multi-line fields such as "Internal note" share the same background, border, radius and padding, in light and dark; placeholders are muted; colour fields have the same border and radius.` },
      { type: 'NEW', de: `Schritt 1 «Face-Timelapse Details»: «Vorlage übernehmen» übernimmt die Einstellungen eines bisherigen Face-Timelapse, ohne Person, Quellen und Name, und hakt die Schritte an, die vom Standard abweichen (wie Puzzle). Die Auswahl erscheint erst, wenn es schon ein Face-Timelapse mit Video und gespeicherten Einstellungen gibt.`, en: `Step 1 "Timelapse details": "Use a template" takes over the settings of an earlier timelapse, without person, sources and name, and ticks the steps that differ from the default (as Puzzle). The choice only appears once there is a timelapse with a video and saved settings.` },
      { type: 'NEW', de: `Schritt 1 hat unten einen Startknopf «Person wählen ›» zum ersten Schritt, zusätzlich zur Fussleiste (wie Puzzle). Den Schnellweg «… und gleich teilen» gibt es hier nicht: Ein Face-Timelapse hat erst nach dem Erstellen des Videos einen Link zum Teilen.`, en: `Step 1 has a start button "Choose person ›" at the bottom that goes to the first step, in addition to the footer (as Puzzle). There is no shortcut "… and share right away": a timelapse only has a link to share once its video is made.` },
      { type: 'LNG', de: `Schritt 1 mit dem Wortlaut von Puzzle: «Für wen / Anlass (optional)», «Welche Schritte stellst du selber ein?» und «Schrittwahl als Standard speichern».`, en: `Step 1 uses the wording of Puzzle: "For whom / occasion (optional)", "Which steps do you set yourself?" and "Save step choice as default".` },
    ],
  },
  {
    version: '1.0.28',
    released: false,
    changes: [
      { type: 'CHG', de: `Das Panel «Willkommen» ist 680 px breit (wie Puzzle), damit die fünf Kacheln in einer Reihe Platz haben.`, en: `The "Welcome" panel is 680 px wide (as Puzzle), so the five tiles fit in one row.` },
      { type: 'CHG', de: `Die Ansicht «Geführt / Klassisch» steht jetzt im Profilmenü oben rechts (wie Reels), in beiden Ansichten. Die linke Spalte beginnt mit «Was möchtest du heute erstellen?».`, en: `The "Guided / Classic" view now sits in the profile menu at the top right (as Reels), in both views. The left column starts with "What would you like to create today?".` },
      { type: 'CHG', de: `Die Beschriftung der Kacheln auf der Startseite trennt lange Wörter mit Bindestrich nach der angezeigten Sprache, statt sie irgendwo abzuschneiden; auf dem Handy greifen die kleineren Schriften jetzt wirklich.`, en: `The tile labels on the start page break long words with a hyphen in the shown language instead of anywhere; on phones the smaller fonts now really apply.` },
    ],
  },
  {
    version: '1.0.27',
    released: false,
    changes: [
      { type: 'FIX', de: `«Gültig bis TT.MM.» heisst jetzt immer bis 23:59:59 Zürcher Zeit an diesem Tag, auch im Sommer, egal welche Zeitzone der Container hat; die Seite der Empfänger und die Verwaltung zeigen dasselbe Datum. Bestehende Links behalten ihr Ende.`, en: `"Valid until DD.MM." now always means until 23:59:59 Zurich time on that day, also in summer, whatever time zone the container has; the recipient page and the admin show the same date. Existing links keep their end.` },
      { type: 'NEW', de: `Like auf der Seite eines geteilten Links (wie Puzzle): ♡ oben rechts, ein Klick setzt ♥ und zählt mit, nochmals nimmt es zurück. Jeder Browser zählt einmal; gespeichert wird nur ein Kürzel, nicht wer. Likes stehen in «Auf einen Blick», in «Geteilte Links» (wenn es welche gibt), im Teilen-Panel und im Protokoll («Like gesetzt», «Like zurückgenommen»).`, en: `Like on the page of a shared link (as Puzzle): ♡ at the top right, a click sets ♥ and counts, again takes it back. Each browser counts once; only a short hash is stored, not who. Likes show in "At a glance", in "Shared timelapses" (when there are some), in the share panel and in the protocol ("Like added", "Like removed").` },
      { type: 'CHG', de: `Neue Seite für die Empfänger eines Links (wie Puzzle): dunkel, Titel oben, «Gültig bis» darunter, Video bis 960 px, Download-Knöpfe unten und die Fusszeile «Erstellt mit Face-Timelapse». Deutsch oder Englisch nach der Sprache des Browsers.`, en: `New page for the recipients of a link (as Puzzle): dark, title at the top, "Valid until" below, video up to 960 px, download buttons at the bottom and the footer "Made with Face-Timelapse". German or English by the language of the browser.` },
      { type: 'NEW', de: `Einstellungen › «Erstellt mit»: Adresse und Text eines Links, der auf der Seite der Empfänger nach «Erstellt mit Face-Timelapse» steht.`, en: `Settings › "Made with": address and text of a link shown on the recipient page after "Made with Face-Timelapse".` },
      { type: 'NEW', de: `QR-Code im Teilen-Panel: weiss, 180 px, direkt im Browser erzeugt, mit «QR-Code herunterladen» (SVG). Ist der Link abgelaufen oder aus, ist der Code grau mit Hinweis.`, en: `QR code in the share panel: white, 180 px, made right in the browser, with "Download QR code" (SVG). If the link has expired or is switched off, the code is grey with a hint.` },
      { type: 'NEW', de: `Die Links-API liefert je Link «likes» und «likeDays» (Likes pro Tag, wie «viewDays»).`, en: `The links API returns "likes" and "likeDays" (likes per day, as "viewDays") for each link.` },
      { type: 'CHG', de: `Startseite wie Puzzle: fünf Kacheln in einer Reihe (Face-Timelapses, aktive Links, Aufrufe, ♥ Likes, eigene Musik), auch auf dem Handy; Panel 620 px breit; «So funktioniert es» und «Jetzt bist du dran». Die Schritte links tragen runde Nummern, «Bisherige Face-Timelapses» zeigt «{n} Face-Timelapses, zuletzt TT.MM.JJJJ».`, en: `Start page as Puzzle: five tiles in one row (timelapses, active links, views, ♥ likes, own music), also on the phone; panel 620 px wide; "How it works" and "Now it's your turn". The steps on the left carry round numbers, "Previous timelapses" shows "{n} timelapses, last DD.MM.YYYY".` },
      { type: 'NEW', de: `Die Fusszeile der Schritt-Panels heisst «‹ Vorheriger | Nächster › | Fertig» und springt zum Schritt davor oder danach. Auf dem Handy zeigen die Knöpfe nur « und » (52 px breit), und das Panel gleitet beim Wechsel seitlich (wie Puzzle).`, en: `The footer of the step panels reads "‹ Previous | Next › | Done" and jumps to the step before or after. On the phone the buttons show only « and » (52 px wide) and the panel slides sideways on the change (as Puzzle).` },
      { type: 'NEW', de: `«Über» zeigt unter Immich jeden aktivierten Dienst der Familie mit Version und Status: grün läuft, rot nicht erreichbar, grau wird noch geprüft. Face-Timelapse selbst ist immer grün und trägt «(diese App)». Ohne Register steht dort nur Immich.`, en: `"About" lists below Immich every enabled family service with version and status: green running, red not reachable, grey still checking. Face-Timelapse itself is always green and carries "(this app)". Without a register only Immich is shown.` },
      { type: 'NEW', de: `Startseite (wie Puzzle): Solange kein Panel offen ist, zeigt Face-Timelapse rechts, was die App macht, die drei Schritte, einen Knopf in Schritt 1, Zahlen (Face-Timelapses, aktive Links, Aufrufe, Musik), unter «Zuletzt» die letzten Face-Timelapses und Links (jede Zeile öffnet ihr Face-Timelapse oder ihren Link) und die Version mit «Was ist neu». Auf dem Handy steht sie oben über den Schritten.`, en: `Start page (as Puzzle): while no panel is open, Face-Timelapse shows on the right what the app does, the three steps, a button into step 1, figures (timelapses, active links, views, music), under "Recent" the last timelapses and links (each row opens its timelapse or link) and the version with "What's new". On the phone it sits above the steps.` },
      { type: 'NEW', de: `Protokoll (wie Puzzle): Wer hat was wann gemacht – Durchläufe, Videos, Löschen, Uploads, Einstellungen, Standard, Links, Aufrufe, Passwort und Anmeldung. Suche über alle Wörter, Filter nach Person, CSV; es bleiben die letzten 2000 Einträge.`, en: `Protocol (as Puzzle): who did what when – runs, videos, deletions, uploads, settings, default, links, views, password and sign-in. Search over every word, filter by person, CSV; the last 2000 entries are kept.` },
      { type: 'NEW', de: `Neuer Schritt 1 «Face-Timelapse Details»: Name, für wen, interne Notiz und welche Schritte man selber einstellt. Schritte ohne Haken nehmen die Werte des Standards und tragen in der Box «Standard». Die Details kommen mit in den Durchlauf.`, en: `New step 1 "Timelapse details": name, for whom, internal note and which steps you set yourself. Steps without a tick take the values of the default and show "Default" in their box. The details go into the run.` },
      { type: 'NEW', de: `«Als Standard» in der Fusszeile der Schritte speichert nur die Einstellungen dieses Schritts als Standard für neue Face-Timelapses (Schritt 1: die Schrittauswahl).`, en: `"As default" in the footer of the steps saves only the settings of this step as the default for new timelapses (step 1: the step choice).` },
      { type: 'NEW', de: `Einstellungen › «Standard für neue Face-Timelapses» (zuoberst): die Werte, mit denen «Neues Face-Timelapse» beginnt, welche Schritte man selber einstellt, das aktuelle Face-Timelapse übernehmen oder zurück auf die Werkseinstellung.`, en: `Settings › "Default for new timelapses" (at the top): the values "New timelapse" starts with, which steps you set yourself, take over the current timelapse or go back to the factory settings.` },
      { type: 'CHG', de: `«Neues Face-Timelapse» leert jetzt auch die Details und übernimmt alle Einstellungen aus dem Standard (bisher nur Vorspann und Abspann); behalten werden nur die globalen Werte (Versionen, Worker).`, en: `"New timelapse" now also clears the details and takes all settings from the default (before only intro and outro); only the global values (versions, workers) stay.` },
      { type: 'LNG', de: `Auf Deutsch heisst das Werk jetzt überall «Face-Timelapse» (das Face-Timelapse, Mehrzahl Face-Timelapses) statt «Zeitraffer»: «Neues Face-Timelapse», «Bisherige Face-Timelapses», «Face-Timelapse Details». Englisch bleibt «timelapse».`, en: `In German the work is now called "Face-Timelapse" everywhere instead of "Zeitraffer": "Neues Face-Timelapse", "Bisherige Face-Timelapses", "Face-Timelapse Details". English stays "timelapse".` },
      { type: 'CHG', de: `Die offenen Panels stehen in der Adresse (z. B. …/#quality/adv): Neu laden bleibt im offenen Panel, Zurück und Vor gehen Panel für Panel. Panels, die eine Auswahl brauchen (Details eines Face-Timelapse, Album, Fotos, Link), werden nicht wiederhergestellt.`, en: `The open panels are in the address (e.g. …/#quality/adv): reloading stays in the open panel, Back and Forward go panel by panel. Panels that need a selection (details of a timelapse, album, photos, link) are not restored.` },
      { type: 'CHG', de: `Die Box «Über» zeigt «● Version · Immich Version», der Punkt in der Farbe des Status.`, en: `The box "About" shows "● version · Immich version", the dot in the colour of the status.` },
      { type: 'CHG', de: `In «Über» ist der Changelog eine Box «Changelog» mit «N Änderungen in M Versionen»; die ganze Box öffnet ihn.`, en: `In "About" the changelog is a box "Changelog" with "N changes in M versions"; the whole box opens it.` },
      { type: 'CHG', de: `Einstellungen in neuer Reihenfolge: «Standard für neue Face-Timelapses», dann Versionen und parallele Abläufe, zuletzt «Adresse der Live-Links» (bisher «Teilen»).`, en: `Settings in a new order: "Default for new timelapses", then versions and parallel runs, last "Address of the live links" (before "Sharing").` },
      { type: 'LNG', de: `Links: «Download erlauben (Video)» und «Download erlauben (Fotos)» statt «Herunterladen erlauben» und «Bearbeitete Fotos zum Herunterladen anbieten»; «Gültig bis» statt «Link gültig».`, en: `Links: "Allow download (video)" and "Allow download (photos)" instead of "Allow download" and "Offer the edited photos for download"; "Valid until" instead of "Link valid".` },
    ],
  },
  {
    version: '1.0.26',
    released: false,
    changes: [
      { type: 'CHG', de: `Ein Klick irgendwo in eine Box mit [>] öffnet ihr Panel rechts (nochmals: zu), nicht nur der Klick auf [>]; das gilt für die Boxen links, die Einstellungszeilen und die Abschnitte mit [>] in den Panels. Knöpfe, Schalter und Felder darin behalten ihren eigenen Klick, markierter Text öffnet nichts (wie Puzzle).`, en: `A click anywhere in a box with [>] opens its panel on the right (again: closes), not only the click on [>]; this holds for the boxes on the left, the setting rows and the sections with [>] in the panels. Buttons, switches and fields inside keep their own click, selected text opens nothing (as Puzzle).` },
      { type: 'CHG', de: `Die Fusszeile der Panels (Vorheriger, Nächster, Fertig) hat oben eine Linie über die ganze Breite; der Inhalt scrollt darunter durch (wie Puzzle).`, en: `The footer of the panels (previous, next, done) has a line over the full width on top; the content scrolls under it (as Puzzle).` },
      { type: 'CHG', de: `TRUSTED_PROXIES hat keine Vorgabe mehr: Nur die Adressen aus der Variable gelten als Reverse Proxy, deren X-Real-IP / X-Forwarded-For zählen. Ohne Variable (oder leer) gilt kein Proxy, auch nicht im privaten Netz; Login-Sperre und Zählung nehmen dann die Adresse der Verbindung. Hinter einem Reverse Proxy die Variable setzen (wie Mosaik 0.5.20).`, en: `TRUSTED_PROXIES has no default any more: only the addresses in the variable count as reverse proxy whose X-Real-IP / X-Forwarded-For are used. Without the variable (or empty) no proxy counts, not even in a private network; the login lock and the counts then use the address of the connection. Behind a reverse proxy, set the variable (as Mosaik 0.5.20).` },
    ],
  },
  {
    version: '1.0.25',
    released: false,
    changes: [
      { type: 'FIX', de: `Smart Alben bekommt das Vorschaubild eines Links nur noch, wenn der Link offen ist (aktiv, gültig, «Gültig ab» erreicht, ohne Passwort); sonst bleibt das Bild hinter dem gesperrten Link gesperrt.`, en: `Smart Albums only gets the preview image of a link while the link is open (active, valid, "valid from" reached, no password); otherwise the image stays locked behind the link.` },
      { type: 'NEW', de: `GET /health ist ohne Login erreichbar und liefert nur «ok» und die laufende Version, damit die anderen Dienste sie im Panel «Andere Dienste» anzeigen können.`, en: `GET /health works without login and returns only "ok" and the running version, so the other services can show it in the panel "Other services".` },
    ],
  },
  {
    version: '1.0.24',
    released: false,
    changes: [
      { type: 'CHG', de: `Geteilte Links, die nichts zeigen dürfen, haben eine einheitliche Hinweisseite wie alle Dienste: Karte mit Wortmarke, «Face-Timelapse», Titel, Satz und Hilfesatz, darunter der Satz zum Dienst und ein Link zur anderen Sprache. Alle Fälle gibt es deutsch und englisch (erster Eintrag der Browsersprache, der Deutsch oder Englisch ist, sonst Deutsch): ungültig oder gelöscht 404, abgelaufen 410, nicht aktiv 403, noch nicht gültig 403 mit Datum, Passwort, Basisadresse ohne Code 404. Video, Vorschaubild und ZIP geben nur den Status ohne Seite. Die Seiten enthalten nie den Code des Links; mit Statistik melden sie sich ohne Code und Referrer, mit dem Ereignis «Hinweis» und dem Grund. Bei «Zu viele Versuche» zählt der Knopf die Wartezeit herunter.`, en: `Shared links that may show nothing have one hint page like all services: a card with word mark, "Face-Timelapse", title, sentence and help sentence, below it the sentence about the service and a link to the other language. All cases come in German and English (the first browser language that is German or English, else German): invalid or deleted 404, expired 410, not active 403, not valid yet 403 with the date, password, base address without a code 404. Video, preview image and ZIP give only the status, without a page. The pages never contain the link's code; with statistics they report without code and referrer, with the event "Hinweis" and the reason. With "Too many attempts" the button counts the wait down.` },
      { type: 'CHG', de: `Neben dem Schalter «Metadaten anzeigen» steht, dass eingeblendetes Datum und Titelkarten Teil des Videos sind; sie bleiben auch bei ausgeschalteten Metadaten.`, en: `Next to the switch "Show metadata" a note says that the burned-in date and title cards are part of the video; they stay even with metadata off.` },
    ],
  },
  {
    version: '1.0.23',
    released: false,
    changes: [
      { type: 'NEW', de: `Geteilte Links können ein Passwort haben: Schalter «Passwort geschützt» beim neuen Link, im Teilen-Panel und in «Geteilte Zeitraffer» (mindestens 4 Zeichen, ändern und entfernen jederzeit). Wer den Link öffnet, gibt zuerst das Passwort ein; danach gilt es 30 Tage für Seite, Video, Poster und Fotos. Ohne Passwort gibt es keinen Inhalt, keine Vorschau und keine Zählung. Nach 5 falschen Versuchen ist die Eingabe 5 Minuten gesperrt. Gespeichert wird nur ein Hash, nie das Passwort. Smart Albums sieht, ob ein Link geschützt ist, und kann das Passwort setzen oder entfernen.`, en: `Shared links can have a password: switch "Password protected" for a new link, in the share panel and in "Shared timelapses" (at least 4 characters, change and remove any time). Whoever opens the link enters the password first; it then holds for 30 days for page, video, poster and photos. Without the password there is no content, no preview and no count. After 5 wrong tries, entry is locked for 5 minutes. Only a hash is stored, never the password. Smart Albums sees whether a link is protected and can set or remove the password.` },
      { type: 'NEW', de: `Jeder geteilte Link hat einen Schalter «Metadaten anzeigen» (neuer Link, Teilen-Panel und «Geteilte Zeitraffer», dort auch «Herunterladen erlauben»). Aus: Seitentitel und Dateinamen ohne Personennamen (ein eigener Titel bleibt), die Fotos im ZIP heissen Foto-001.jpg usw. statt Aufnahmedatum und Immich-ID und sind ohne EXIF/GPS, das Vorschaubild ohne Metadaten. Ein ins Video eingebranntes Datum und Text auf den Titelkarten bleiben. Bestehende Links zeigen die Metadaten weiter. Smart Albums sieht und ändert den Schalter (metadata).`, en: `Every shared link has a switch "Show metadata" (new link, share panel and "Shared timelapses", there also "Allow download"). Off: page title and file names without the person's name (an own title stays), the photos in the ZIP are named Foto-001.jpg etc. instead of date and Immich ID and have no EXIF/GPS, the preview image has no metadata. A date burned into the video and text on the title cards stay. Existing links keep showing the metadata. Smart Albums sees and changes the switch (metadata).` },
    ],
  },
  {
    version: '1.0.22',
    released: false,
    changes: [
      { type: 'NEW', de: `Smart Albums kann Links von Face-Timelapse direkt ändern: Gültigkeit (bis, ab wann), Herunterladen und Ein- und Ausschalten. Die Linkliste für Smart Albums meldet dazu pro Link, was sich ändern lässt (actions), ob er aktiv ist (seit wann aus) und ob Herunterladen erlaubt ist. Die Adresse des Links bleibt dabei immer gleich.`, en: `Smart Albums can change Face-Timelapse links directly: validity (until, from when), download and switching on and off. For this, the link list for Smart Albums says per link what can be changed (actions), whether it is active (since when it is off) and whether download is allowed. The address of the link always stays the same.` },
      { type: 'NEW', de: `Jeder geteilte Link hat einen Schalter «Aktiv». Ausgeschaltet bleibt die Adresse gleich, wer sie öffnet, sieht nur «Link nicht aktiv»: kein Video, keine Fotos, keine Vorschau, und der Aufruf wird nicht gezählt. Wieder eingeschaltet geht derselbe Link wieder. «Herunterladen erlauben» und die Fotos sind jetzt ebenfalls Schalter wie in Smart Albums.`, en: `Every shared link has a switch "Active". Switched off, the address stays the same; whoever opens it only sees "Link not active": no video, no photos, no preview, and the visit is not counted. Switched on again, the same link works again. "Allow download" and the photos are now switches too, as in Smart Albums.` },
    ],
  },
  {
    version: '1.0.21',
    released: false,
    changes: [
      { type: 'NEW', de: `Das Panel «Andere Dienste» öffnet einen Dienst so, wie es in Smart Albums für die ganze Familie eingestellt ist: im gleichen Fenster (Standard), in einem neuen Tab oder in einem neuen Fenster. Die App liest dazu family-settings.json im Ordner FAMILY_STATE_DIR; fehlt die Datei, gilt das gleiche Fenster. Klicks mit Ctrl, Cmd oder Shift und Mittelklicks bleiben beim Browser.`, en: `The panel "Other services" opens a service the way Smart Albums sets it for the whole family: in the same window (default), in a new tab or in a new window. The app reads family-settings.json in the folder FAMILY_STATE_DIR for it; without the file the same window applies. Clicks with Ctrl, Cmd or Shift and middle clicks stay with the browser.` },
    ],
  },
  {
    version: '1.0.20',
    released: false,
    changes: [
      { type: 'FIX', de: `«Zurück» nach der Anmeldung zeigt nie mehr das Anmeldeformular: Die Anmeldeseite bleibt nicht im Verlauf, auch nicht nach dem Abmelden oder einer abgelaufenen Sitzung, und prüft die Sitzung erneut, wenn der Browser sie aus dem Speicher zurückholt (iPhone).`, en: `"Back" after signing in never shows the login form again: the login page does not stay in the history, also not after signing out or an expired session, and checks the session again when the browser restores it from memory (iPhone).` },
    ],
  },
  {
    version: '1.0.19',
    released: false,
    changes: [
      { type: 'CHG', de: `Im Panel «Andere Dienste» sieht jede Zeile aus wie die Marke oben links: Symbol, Name und darunter der englische Claim, z. B. «Smart Albums / Share your moments», statt «Neues …». Der eigene Dienst steht mit Rahmen und «Du bist hier». Den Claim liest die App aus family.json (Feld claim), sonst nimmt sie den bekannten.`, en: `In the panel "Other services" each row looks like the brand at the top left: icon, name and the English claim below, e.g. "Smart Albums / Share your moments", instead of "New …". The own service is framed and marked "You are here". The app reads the claim from family.json (field claim), otherwise it uses the known one.` },
    ],
  },
  {
    version: '1.0.18',
    released: false,
    changes: [
      { type: 'CHG', de: `Links kopiert man jetzt mit einem Kopier-Symbol direkt beim Link statt mit dem Knopf «Link kopieren»: im Schritt Ergebnis, im Panel Teilen und in der Liste der geteilten Timelapses. 1,5 Sekunden lang zeigt es ein Häkchen oder bei einem Fehler ein ×.`, en: `Links are now copied with a copy symbol right at the link instead of the "Copy link" button: in the Result step, in the Share panel and in the list of shared timelapses. For 1.5 seconds it shows a tick, or an × on an error.` },
    ],
  },
  {
    version: '1.0.17',
    released: false,
    changes: [
      { type: 'NEW', de: `Neues Feld «Gültig ab» bei geteilten Links (vorgewählt: heute): Der Link gilt ab 00:00 Lokalzeit des gewählten Tages. Vorher zeigt er nur «Dieser Link ist ab 24.12.2026 gültig.» in der Sprache des Browsers, ohne Video und ohne Aufruf zu zählen. Ein Ende vor dem Start wird abgelehnt, der Start lässt sich später ändern, die Listen zeigen «ab 24.12.2026». Die Linkliste für Smart Albums liefert dazu validFrom.`, en: `New field "Valid from" for shared links (preselected: today): the link is valid from 00:00 local time of the chosen day. Before that it only shows "This link is valid from 24 Dec 2026." in the browser's language, without the video and without counting a view. An end before the start is refused, the start can be changed later, and the lists show "from 24.12.2026". The link list for Smart Albums gives validFrom for it.` },
      { type: 'CHG', de: `Die Adresse von Immich heisst wie in den anderen Apps der Familie IMMICH_URL. Der bisherige Name IMMICH_BASE_URL gilt weiter, wenn IMMICH_URL fehlt.`, en: `The address of Immich is called IMMICH_URL as in the other apps of the family. The former name IMMICH_BASE_URL still works when IMMICH_URL is missing.` },
    ],
  },
  {
    version: '1.0.16',
    released: false,
    changes: [
      { type: 'CHG', de: `Die Auswahl «Link gültig» ist in allen Marken gleich: Heute, bis Morgen, 7 Tage (vorgewählt), 30, 60 und 90 Tage, 1 Jahr, unbegrenzt und bis Datum… mit Datumsfeld. Jeder Link läuft um 23:59:59 Lokalzeit ab. Bestehende Links bleiben, wie sie sind.`, en: `The choice "Link valid" is the same in all brands: Today, Until tomorrow, 7 days (preselected), 30, 60 and 90 days, 1 year, Unlimited and Until date… with a date field. Every link ends at 23:59:59 local time. Existing links stay as they are.` },
      { type: 'NEW', de: `Die Linkliste für Smart Albums liefert pro Link die Aufrufe pro Tag (viewDays): lokaler Tag, nur Tage mit Aufrufen, neueste zuerst, höchstens ein Jahr. Gezählt wird wie bisher ohne Bots, Vorschauen und IP-Adressen.`, en: `The link list for Smart Albums gives the views per day for each link (viewDays): local day, only days with views, newest first, at most one year. Counting works as before, without bots, previews and IP addresses.` },
    ],
  },
  {
    version: '1.0.15',
    released: false,
    changes: [
      { type: 'CHG', de: `Die Anmeldesperre gilt für die ganze Familie: Fehlversuche zählen alle Dienste gemeinsam im Ordner FAMILY_STATE_DIR (Standard /family-state), die Adresse nur als HMAC mit FAMILY_SECRET. Gesperrt wird nach 5 Fehlversuchen bis 5 Minuten nach dem letzten. Ohne Ordner oder Familien-Login zählt der Dienst wie bisher allein.`, en: `The sign-in lock applies to the whole family: all services count failed attempts together in the folder FAMILY_STATE_DIR (default /family-state), the address only as an HMAC with FAMILY_SECRET. After 5 failed attempts the lock lasts until 5 minutes after the last one. Without the folder or the family login, the service counts on its own as before.` },
      { type: 'CHG', de: `Die Adresse für die Sperre kommt hinter einem Proxy aus X-Real-IP, sonst aus dem letzten X-Forwarded-For-Eintrag. Mit TRUSTED_PROXIES gelten nur diese Proxys.`, en: `Behind a proxy, the address for the lock comes from X-Real-IP, else from the last X-Forwarded-For entry. With TRUSTED_PROXIES only these proxies count.` },
    ],
  },
  {
    version: '1.0.14',
    released: false,
    changes: [
      { type: 'NEW', de: `Smart Albums kann Freigabelinks widerrufen: DELETE /api/internal/shares/<id> mit dem Schlüssel SHARES_API_KEY, nur auf dem Port der Oberfläche. Wirkt wie «Widerrufen» in der App: Der Link ist weg, der Zeitraffer bleibt. Die Linkliste meldet dafür jeden Link mit «revocable».`, en: `Smart Albums can revoke share links: DELETE /api/internal/shares/<id> with the key SHARES_API_KEY, only on the web interface port. Works like "Revoke" in the app: the link is gone, the timelapse stays. The link list marks each link as "revocable" for this.` },
    ],
  },
  {
    version: '1.0.13',
    released: false,
    changes: [
      { type: 'CHG', de: `Anmeldesperre wie in der ganzen Familie: Nach 5 Fehlversuchen ist die Anmeldung 5 Minuten gesperrt (bisher bis 10 Minuten). Die Login-Karte zeigt «Zu viele Anmeldeversuche. Bitte in 5 Minuten wieder versuchen.» über dem Knopf, und der Knopf zählt die Wartezeit herunter, z. B. «Anmelden (4:59)». Der Server liefert die Wartezeit in Sekunden (Retry-After) und verrät nicht, ob ein Benutzer existiert.`, en: `Sign-in lock as in the whole family: after 5 failed attempts, signing in is locked for 5 minutes (before: up to 10 minutes). The login card shows "Too many sign-in attempts. Please try again in 5 minutes." above the button, and the button counts the wait down, e.g. "Sign in (4:59)". The server sends the waiting time in seconds (Retry-After) and does not reveal whether a user exists.` },
    ],
  },
  {
    version: '1.0.12',
    released: false,
    changes: [
      { type: 'CHG', de: `Einheitlicher Name «Face-Timelapse» ohne «Immich»: Die Seite «Link nicht gefunden» zeigt in Kleinzeile und Tab-Titel «Face-Timelapse» statt «Timelapse-Share»; README und Programmbeschreibung angepasst.`, en: `One name "Face-Timelapse" without "Immich": the "link not found" page shows "Face-Timelapse" instead of "Timelapse-Share" in its small heading and tab title; README and program description adjusted.` },
    ],
  },
  {
    version: '1.0.11',
    released: false,
    changes: [
      { type: 'CHG', de: `Statistik getrennt: Die öffentlichen Freigabeseiten zählen neu in einer eigenen Umami-Website (Umgebungsvariable UMAMI_LINKS_ID, Tag «face-timelapse»), die App weiter in UMAMI_WEBSITE_ID. Ohne die jeweilige ID wird dieser Teil nicht gezählt.`, en: `Statistics split: the public share pages now count in their own Umami website (environment variable UMAMI_LINKS_ID, tag "face-timelapse"), the app still in UMAMI_WEBSITE_ID. Without the respective id that part is not counted.` },
    ],
  },
  {
    version: '1.0.10',
    released: false,
    changes: [
      { type: 'CHG', de: `Freigabelinks haben eine einheitliche Form: <öffentliche Adresse>/<Code>/, z. B. https://links.example.com/face-timelapses/<Code>/. Ohne Pfad in der Adresse gilt /face-timelapses. Links der alten Form …/s/<Code> gelten nicht mehr und zeigen «Dieser Link gilt nicht (mehr)».`, en: `Share links have one form: <public address>/<code>/, e.g. https://links.example.com/face-timelapses/<code>/. An address without a path gets /face-timelapses. Links of the old form …/s/<code> no longer work and show "link not valid".` },
      { type: 'NEW', de: `Öffentliche Adresse als Vorgabe aus dem Stack: Die Variable SHARE_PUBLIC_URL (mit Pfad) füllt das Feld unter Einstellungen vor. Ein dort gespeicherter Wert ersetzt sie, ein leeres Feld stellt sie wieder her.`, en: `Public address as default from the stack: the variable SHARE_PUBLIC_URL (with path) prefills the field under Settings. A value saved there replaces it, an empty field restores it.` },
      { type: 'NEW', de: `Linkliste für Immich Smart Albums: GET /api/internal/shares liefert alle Freigabelinks mit Titel, Link, Person, Gültigkeit, Aufrufen und Vorschaubild, geschützt mit dem Schlüssel SHARES_API_KEY aus dem Stack. Die Adresse /?open=<Ordner> öffnet einen Zeitraffer direkt im Verlauf.`, en: `Link list for Immich Smart Albums: GET /api/internal/shares returns all share links with title, link, person, validity, views and preview image, protected by the key SHARES_API_KEY from the stack. The address /?open=<folder> opens a timelapse directly in the history.` },
      { type: 'CHG', de: `robots.txt der Freigabe erlaubt nur noch den Linkbereich, Umami zählt Freigabeseiten unter dem Pfad der Links.`, en: `The share robots.txt only allows the links area; Umami counts share pages under the links path.` },
    ],
  },
  {
    version: '1.0.9',
    released: false,
    changes: [
      { type: 'NEW', de: `Titel von Freigabelinks nachträglich ändern: In der Übersicht «Geteilte Zeitraffer» hat jeder Link «Titel ändern». Der Titel steht auf der Freigabeseite als Überschrift, im Browser-Tab und in der Linkvorschau (og:title, neu auch twitter:title).`, en: `Change the title of a share link later: in the overview "Shared timelapses" each link has "Change title". The title is the heading of the share page, the browser tab and the link preview (og:title, now also twitter:title).` },
      { type: 'CHG', de: `Links ohne Titel zeigen den Namen des Zeitraffers («Zeitraffer – Name») statt nur «Zeitraffer», auf der Seite wie in der Übersicht. Titel sind auf 120 Zeichen begrenzt.`, en: `Links without a title show the timelapse's name ("Timelapse – name") instead of just "Timelapse", on the page and in the overview. Titles are limited to 120 characters.` },
    ],
  },
  {
    version: '1.0.8',
    released: false,
    changes: [
      { type: 'FIX', de: `Schritt 10 «Ergebnis» bleibt nach dem Neuladen der Seite (oder einem Neustart) offen: Der zuletzt erstellte oder geöffnete Zeitraffer kommt samt Zeitraum zurück und lässt sich ansehen und teilen, ohne ihn nochmals zu erstellen.`, en: `Step 10 "Result" stays open after reloading the page (or a restart): the timelapse last created or opened comes back with its period and can be watched and shared without creating it again.` },
    ],
  },
  {
    version: '1.0.7',
    released: false,
    changes: [
      { type: 'NEW', de: `Freigabelinks auch unter einem Pfad: Steht unter Einstellungen eine öffentliche Adresse mit Pfad (z. B. https://links.example.com/face-timelapses), lauten die Links …/face-timelapses/s/<Code> und funktionieren auf einem Link-Host, den sich mehrere Immich-Dienste teilen. Links ohne Pfad (/s/<Code>) gehen weiter.`, en: `Share links also below a path: if the public address under Settings has a path (e.g. https://links.example.com/face-timelapses), links read …/face-timelapses/s/<code> and work on a links host shared by several Immich services. Links without a path (/s/<code>) keep working.` },
    ],
  },
  {
    version: '1.0.6',
    released: false,
    changes: [
      { type: 'NEW', de: `Familien-Umschalter wie bei Mosaik: Die erste Box fragt «Was möchtest du heute erstellen?» mit [Neuer Zeitraffer] und [Etwas anderes]; letzteres öffnet das Panel «Andere Dienste» mit den übrigen Immich-Diensten, ein Klick öffnet dort ein neues Projekt. Die Dienste stehen in einer gemeinsamen Datei family.json (Pfad FAMILY_FILE, Standard /family/family.json); ohne andere Dienste bleibt die Box wie bisher.`, en: `Family switcher as in Mosaik: the first box asks "What would you like to create today?" with [New timelapse] and [Something else]; the latter opens the "Other services" panel with the other Immich services, and a click starts a new project there. The services are listed in a shared family.json file (path FAMILY_FILE, default /family/family.json); without other services the box stays as before.` },
      { type: 'NEW', de: `Familien-Login: Mit FAMILY_SECRET (gleich in allen Diensten) setzt der Login zusätzlich ein gemeinsames Cookie, das auch die anderen Immich-Dienste unter FAMILY_COOKIE_DOMAIN anerkennen; einmal anmelden genügt. Gilt nur mit eigenem Login (LOGIN_PASSWORD); mit FAMILY_SSO=off abschaltbar. Abmelden meldet überall ab.`, en: `Family login: with FAMILY_SECRET (the same in all services) the login also sets a shared cookie that the other Immich services under FAMILY_COOKIE_DOMAIN accept; signing in once is enough. Only with the app's own login (LOGIN_PASSWORD); FAMILY_SSO=off turns it off. Signing out signs out everywhere.` },
    ],
  },
  {
    version: '1.0.5',
    released: false,
    changes: [
      { type: 'CHG', de: `Oben rechts steht nur noch der Profil-Kreis: mit Login deine Initialen, ohne Login ein «F». Im Menü wählst du Darstellung (Hell/Dunkel) und Sprache (Deutsch/English); die beiden Knöpfe dafür in der Kopfzeile entfallen. Gleich wie bei Mosaik, Reels und den übrigen Immich-Diensten.`, en: `Only the profile circle remains at the top right: your initials with login, an "F" without. Its menu lets you choose the appearance (light/dark) and language (Deutsch/English); the two buttons for this in the header are gone. The same as in Mosaik, Reels and the other Immich services.` },
      { type: 'CHG', de: `README mit Abschnitt «Disclaimer»: privates Hobbyprojekt ohne Gewähr; der API-Schlüssel soll in Immich nur lesen dürfen, und die App gehört nur mit Login und HTTPS-Proxy ins Internet.`, en: `README with a "Disclaimer" section: a personal hobby project without warranty; the API key should only be allowed to read from Immich, and the app should only face the internet with the login and an HTTPS proxy.` },
    ],
  },
  {
    version: '1.0.4',
    date: '2026-11-15',
    released: true,
    changes: [
      { type: 'NEW', de: `Optionaler Login mit einem Benutzer (Umgebungsvariablen LOGIN_USER und LOGIN_PASSWORD): Login-Seite im gleichen Aussehen wie Mosaik und Reels, «Angemeldet bleiben» für 30 Tage und Sperre nach 5 Fehlversuchen in 10 Minuten. Ohne LOGIN_PASSWORD bleibt alles offen wie bisher; die Share-Links auf Port 5001 brauchen nie einen Login. Die Einrichtung steht im README unter «Login».`, en: `Optional login with one user (environment variables LOGIN_USER and LOGIN_PASSWORD): login page with the same look as Mosaik and Reels, "Stay signed in" for 30 days and a lock after 5 failed attempts in 10 minutes. Without LOGIN_PASSWORD everything stays open as before; share links on port 5001 never need a login. The README explains the setup under "Login".` },
      { type: 'NEW', de: `Profil-Button oben rechts in der Kopfzeile: die Initialen des angemeldeten Benutzers, im Menü Name und «Abmelden». Den Anzeigenamen setzt die Umgebungsvariable LOGIN_NAME.`, en: `Profile button at the top right of the header: the initials of the signed-in user, with name and "Sign out" in its menu. The environment variable LOGIN_NAME sets the display name.` },
      { type: 'CHG', de: `Sprachschalter DE|EN in der Kopfzeile etwas flacher, wie bei Mosaik.`, en: `Language switch EN|DE in the header slightly lower, as in Mosaik.` },
      { type: 'NEW', de: `Login- und Share-Seiten zeigen im Browser-Tab das Timelapse-Logo als Icon.`, en: `Login and share pages show the Timelapse logo as icon in the browser tab.` },
      { type: 'NEW', de: `Neue Box «Geteilte Timelapse» unter den Einstellungen: alle geteilten Links mit Zeitraffer, Erstelldatum, Gültigkeit (Restzeit, «unbegrenzt» oder ausgegraut «abgelaufen») und Aufrufen; Link kopieren, öffnen, Gültigkeit ändern und löschen, Filter Aktiv/Abgelaufen/Alle und «Abgelaufene löschen».`, en: `New "Shared timelapses" box below Settings: every shared link with its timelapse, creation date, validity (time left, "unlimited" or greyed out "expired") and views; copy, open, change validity and delete, filter Active/Expired/All and "Delete expired".` },
      { type: 'NEW', de: `Geteilte Links zählen ihre Aufrufe mit Zeitpunkt des letzten Aufrufs. Es zählt nur das Öffnen der Seite, nicht Bots und Link-Vorschauen (z. B. WhatsApp, Slack), und dieselbe Adresse nur einmal pro 30 Minuten; IP-Adressen werden nicht gespeichert.`, en: `Shared links count their views, with the time of the last one. Only opening the page counts, not bots and link previews (e.g. WhatsApp, Slack), and the same address only once per 30 minutes; IP addresses are not stored.` },
      { type: 'CHG', de: `Wer einen Zeitraffer aus dem Verlauf zum Bearbeiten öffnet, kann direkt zum Ergebnis und das vorhandene Video ansehen, herunterladen und teilen, ohne es neu zu erstellen; sind die Einstellungen seither geändert, schlägt das Ergebnis vor, es neu zu erstellen.`, en: `When you open a timelapse from the history to edit it, you can go straight to the result and watch, download and share the existing video without creating it again; if the settings have changed since, the result suggests creating it again.` },
      { type: 'CHG', de: `Login-Seite und Share-Seiten in den Farben der App (hell und dunkel, Akzent Blaugrau wie Mosaik) statt immer dunkel mit hellblauem Akzent.`, en: `Login page and share pages use the app colours (light and dark, blue-grey accent as in Mosaik) instead of always dark with a light-blue accent.` },
      { type: 'CHG', de: `Neues Logo aus der gemeinsamen Vorlage mit Mosaik und Reels: als Icon in Kopfzeile und Browser-Tab (passend zu hell/dunkel), als Schriftzug auf Login- und Share-Seiten und als Vorschaubild, wenn man die App verlinkt.`, en: `New logo from the shared template with Mosaik and Reels: as icon in the header and browser tab (matching light/dark), as word mark on the login and share pages, and as preview image when the app is linked.` },
      { type: 'CHG', de: `Oben links steht unter dem Namen der Untertitel «Face timelapses from your Immich library», auch auf der Login-Seite; App und Browser-Tab heissen kurz «Face-Timelapse», wie bei den übrigen Immich-Diensten.`, en: `The subtitle "Face timelapses from your Immich library" now appears under the name at the top left and on the login page; the app and browser tab are simply called "Face-Timelapse", like the other Immich services.` },
      { type: 'CHG', de: `Logo und Name oben links führen zurück zum Anfang und schliessen alle Panels.`, en: `Logo and name at the top left lead back to the start and close all panels.` },
      { type: 'CHG', de: `Erledigte Schritte zeigen ein grünes Häkchen hinter dem Titel.`, en: `Completed steps show a green tick after their title.` },
      { type: 'CHG', de: `Die linke Spalte passt ihre Breite dem Fenster an (300 bis 380 Pixel), und alle Umschalter haben dieselbe Form wie bei Mosaik.`, en: `The left column adapts its width to the window (300 to 380 pixels), and all switches have the same shape as in Mosaik.` },
    ],
  },
  {
    version: '1.0.3',
    date: '2026-11-15',
    released: true,
    changes: [
      { type: 'NEW', de: `GitHub-Releases: Jeder Versions-Tag (ft-v…) bekommt nach dem Image-Build ein Release mit den Änderungen aus diesem Changelog, auf Englisch und Deutsch.`, en: `GitHub releases: every version tag (ft-v…) gets a release after the image build, with the changes from this changelog in English and German.` },
      { type: 'CHG', de: `README mit Abschnitt «How this was built»: Der Fork entsteht KI-gestützt, grösstenteils mit Claude (Anthropic, v. a. Claude Opus 5.5) über Claude Code, getestet, aber nicht Zeile für Zeile geprüft.`, en: `README with a section "How this was built": the fork is AI-assisted, written mostly with Claude (Anthropic, mostly Claude Opus 5.5) using Claude Code, tested but not audited line by line.` },
      { type: 'CHG', de: `Die Programmdatei im Container heisst neu «immich-face-timelapse»; wer sie für die Entwicklung per Volume ersetzt, muss den Pfad im Compose anpassen.`, en: `The program file in the container is now called "immich-face-timelapse"; if you replace it with a volume for development, update the path in your compose file.` },
    ],
  },
  {
    version: '1.0.2',
    date: '2026-11-14',
    released: true,
    changes: [
      { type: 'NEW', de: `Changelog mit Filtern: Release-Auswahl und Chips für die Art der Änderung (NEW, CHG, FIX, LNG) mit Anzahl.`, en: `Changelog with filters: release selection and chips for the type of change (NEW, CHG, FIX, LNG) with counts.` },
      { type: 'FIX', de: `«Neuer Zeitraffer» setzt Vorspann und Abspann auf die Standardwerte zurück, damit Titel und Bild der vorherigen Person nicht stehen bleiben.`, en: `"New timelapse" sets the intro and outro back to the defaults, so the title and image of the previous person do not stay.` },
      { type: 'CHG', de: `README mit Screenshots der geführten Ansicht: Schritte und Quellen, Qualitätsfilter mit Vorschau, Vorspann, verwendete Fotos und fertiges Video.`, en: `README with screenshots of the guided view: steps and sources, quality filters with preview, intro, used photos and the finished video.` },
      { type: 'CHG', de: `Cargo.toml verweist als Repository auf den Fork rheckly/immich-face-timelapse statt auf das Original.`, en: `Cargo.toml points to the fork rheckly/immich-face-timelapse as repository instead of the original.` },
    ],
  },
  {
    version: '1.0.1',
    date: '2026-11-14',
    released: true,
    changes: [
      { type: 'NEW', de: `Optionale Statistik mit Umami für die App und die öffentlichen Share-Seiten (Umgebungsvariablen UMAMI_URL und UMAMI_WEBSITE_ID); Share-Links werden ohne ihren geheimen Teil gemeldet.`, en: `Optional Umami statistics for the app and the public share pages (environment variables UMAMI_URL and UMAMI_WEBSITE_ID); share links are reported without their secret part.` },
      { type: 'FIX', de: `Veröffentlichung: Die Image-Builds für Branch und Versions-Tag laufen nacheinander, damit das Aufräumen des einen nicht die Teile des anderen löscht.`, en: `Publishing: the image builds for the branch and the version tag run one after another, so the cleanup of one does not delete the parts of the other.` },
      { type: 'CHG', de: `Repository, Docker-Image (ghcr.io/rheckly/immich-face-timelapse) und Container heissen neu «immich-face-timelapse», damit der Fork neben dem Original laufen kann; die Beispiele im README nutzen das eigene Image.`, en: `Repository, Docker image (ghcr.io/rheckly/immich-face-timelapse) and container are now called "immich-face-timelapse" so the fork can run next to the original; the README examples use the fork's own image.` },
      { type: 'CHG', de: `README neu geschrieben: Herkunft und Dank an das Original, Funktionen des Forks, Berechtigungen des Immich-API-Schlüssels, alle Umgebungsvariablen (optionale nur bei Bedarf), Teilen über Port 5001 und Unterschiede zum Original.`, en: `README rewritten: origin and thanks to the original, features of the fork, Immich API key permissions, all environment variables (optional ones only when needed), sharing via port 5001 and differences from the original.` },
      { type: 'NEW', de: `Lizenzhinweis im Panel «Über» (MIT, © Arnaud Cayrol und Änderungen von Roger Heckly) und eigene Copyright-Zeile für die Änderungen in der LICENSE.`, en: `License note in the "About" panel (MIT, © Arnaud Cayrol and modifications by Roger Heckly) and an own copyright line for the modifications in LICENSE.` },
    ],
  },
  {
    version: '1.0.0',
    date: '2026-11-14',
    released: true,
    changes: [
      // Name, look, language
      { type: 'CHG', de: `Umbenennung in «Immich Face-Timelapse» mit neuem Icon und Favicon und einem Hinweis auf das Original-Projekt im README; technische Namen bleiben gleich.`, en: `Renamed to "Immich Face-Timelapse" with a new icon and favicon and a note on the original project in the README; technical names stay the same.` },
      { type: 'CHG', de: `Die geführte Ansicht ist jetzt die Standardansicht; die klassische erscheint nur noch, wenn sie ausdrücklich gewählt wird.`, en: `The guided view is now the default; the classic view only appears when explicitly chosen.` },
      { type: 'LNG', de: `Die geführte Ansicht ist zweisprachig (Deutsch und Englisch) mit Sprachwahl in der Kopfzeile; ohne eigene Wahl gilt die Browsersprache.`, en: `The guided view is bilingual (German and English) with a language switch in the header; without a choice the browser language is used.` },
      { type: 'NEW', de: `Panel «Über» mit Version, Build-Datum, Commit, Herkunft und Status der Immich-Verbindung mit «Erneut versuchen».`, en: `"About" panel with version, build date, commit, origin and Immich connection status with "Retry".` },
      { type: 'NEW', de: `Changelog im Panel «Über»: alle Änderungen seit dem Fork, nach Version gruppiert.`, en: `Changelog in the "About" panel: all changes since the fork, grouped by version.` },
      { type: 'CHG', de: `Versionsanzeige wie bei Immich Mosaik unten links als «Version x · Datum», Commit und Build-Zeit im Tooltip.`, en: `Version display bottom left like Immich Mosaik as "Version x · date", with commit and build time in the tooltip.` },
      { type: 'NEW', de: `Panel «Einstellungen» für globale Werte: Anzahl Versionen pro Person, parallele Abläufe und öffentliche Adresse für geteilte Links.`, en: `"Settings" panel for global values: versions per person, parallel workers and public address for shared links.` },
      { type: 'NEW', de: `Knopf «Neuer Zeitraffer» leert Person, Quellen und Zeitraum; die Einstellungen bleiben (Zurücksetzen unter «Erweitert»). Während ein Zeitraffer läuft, ist er gesperrt.`, en: `"New timelapse" button clears person, sources and period; the settings stay (reset under "Advanced"). It is disabled while a timelapse is running.` },
      { type: 'NEW', de: `Ein laufender Zeitraffer ist immer sichtbar: Oben steht «Läuft: <Name>» mit Fortschritt, «Anzeigen» und «Abbrechen», auch in einem anderen Browser ohne gewählte Person; der Schritt «Zeitraffer erstellen» bleibt dann offen.`, en: `A running timelapse is always visible: on top it shows "Running: <name>" with progress, "Show" and "Cancel", also in another browser without a person picked; the "Create timelapse" step then stays open.` },

      // Photo selection and quality
      { type: 'NEW', de: `Fotos nach Quellen eingrenzen: Alben (Tabelle mit Anzahl und Datum), weitere Personen auf dem Foto und optional «Geteilt mit» aus Immich Smart Albums; es zählt jedes Foto, das zu mindestens einer Quelle passt.`, en: `Limit photos by sources: albums (table with count and date), other people in the photo and optionally "Shared with" from Immich Smart Albums; a photo counts if it matches at least one source.` },
      { type: 'NEW', de: `Eigener Schritt «Zeitraum»: Datumsbereich und Begrenzung der Fotos pro Tag, Woche oder Monat.`, en: `Separate "Period" step: date range and a limit of photos per day, week or month.` },
      { type: 'NEW', de: `Live-Vorschau der Qualitätsfilter an einem Beispielfoto: markiertes Gesicht, entstehendes Bild, Messwerte und Urteil jedes Filters, folgt den Schiebereglern sofort.`, en: `Live preview of the quality filters on a sample photo: marked face, resulting frame, measured values and each filter's verdict, following the sliders instantly.` },
      { type: 'NEW', de: `Fotos vor dem Video auswählen: Nach dem Vorbereiten lassen sich einzelne Fotos per Klick herausnehmen oder wieder aufnehmen; herausgenommene Fotos werden nicht gelöscht.`, en: `Pick photos before the video: after preparation, single photos can be taken out or put back with a click; removed photos are not deleted.` },
      { type: 'CHG', de: `Schritt «Fotos auswählen»: Ein Klick auf die Box öffnet die Auswahl, die Box zeigt danach, wie viele Fotos in den Zeitraffer kommen (z. B. 8 / 12); der Knopf «Video erstellen» steht neu im Schritt «Video erstellen».`, en: `"Pick photos" step: clicking the box opens the selection, which then shows how many photos go into the timelapse (e.g. 8 / 12); the "Create video" button now sits in the "Create video" step.` },
      { type: 'CHG', de: `«Video anschauen» bei früheren Zeitraffern öffnet das Video in einem eigenen Panel rechts von den Details; «Fertig» schliesst es und führt zurück zu den Details.`, en: `"Watch video" on earlier timelapses opens the video in its own panel to the right of the details; "Done" closes it and returns to the details.` },
      { type: 'NEW', de: `Die Details eines früheren Zeitraffers zeigen unter «Verwendete Fotos >» die Fotos in einem Panel rechts; «Fertig» führt zurück zu den Details.`, en: `The details of an earlier timelapse show the used photos under "Used photos >" in a panel to the right; "Done" returns to the details.` },
      { type: 'FIX', de: `«Video erstellen» nach dem Auswählen der Fotos schlug mit «Failed to deserialize query string» fehl.`, en: `"Create video" after picking the photos failed with "Failed to deserialize query string".` },
      { type: 'NEW', de: `Fotos eines fertigen Zeitraffers nachträglich an- oder abwählen und das Video neu erstellen.`, en: `Select or deselect photos of a finished timelapse afterwards and re-create the video.` },
      { type: 'FIX', de: `Albumfotos werden über /search/metadata geladen, weil neuere Immich-Versionen sie nicht mehr in GET /albums/{id} liefern.`, en: `Album photos are loaded via /search/metadata because newer Immich versions no longer list them in GET /albums/{id}.` },

      // Format and look of the video
      { type: 'NEW', de: `Wählbares Seitenverhältnis: Quadrat 1:1, Hochformat 4:5, Querformat 5:4, Breit 16:9 und Senkrecht 9:16; die Grösse gilt für die lange Seite.`, en: `Selectable aspect ratio: square 1:1, portrait 4:5, landscape 5:4, wide 16:9 and vertical 9:16; the size applies to the long edge.` },
      { type: 'CHG', de: `Gesichtsausrichtung und Zuschnitt funktionieren für jedes Seitenverhältnis: Augenposition und Augenabstand sind Anteile des Bildes, mit grafischer Anzeige von Ausrichtung und ergänztem Rand.`, en: `Face alignment and cropping work for every aspect ratio: eye position and eye distance are shares of the frame, with a graphical indicator of alignment and added padding.` },
      { type: 'NEW', de: `Datumseinblendung erweitert: Schriftgrösse, viele Datumsformate (auch mit Monats- und Wochentagsnamen auf Deutsch oder Englisch), TrueType-Schriften, Farbe und Schatten.`, en: `Date overlay extended: font size, many date formats (including month and weekday names in German or English), TrueType fonts, colour and shadow.` },
      { type: 'FIX', de: `Mit der Pixelschrift werden Datumsformate mit Monatsnamen automatisch mit DejaVu Sans Bold gezeichnet, weil die Pixelschrift keine Buchstaben kennt.`, en: `Date formats with month names are drawn with DejaVu Sans Bold automatically, because the pixel font has no letters.` },
      { type: 'CHG', de: `Zusätzliche Schriften im Docker-Image (u. a. DejaVu, Liberation, Open Sans, Lato, Roboto, Montserrat, Bebas Neue, Anton, Archivo Black); weitere Schriften werden auch in config/fonts samt Unterordnern gefunden.`, en: `Additional fonts in the Docker image (including DejaVu, Liberation, Open Sans, Lato, Roboto, Montserrat, Bebas Neue, Anton, Archivo Black); more fonts are also found in config/fonts and its subfolders.` },

      { type: 'NEW', de: `Weitere verspielte Schriften für Datum, Vorspann und Abspann: Lilita One, Fredoka, Chewy und Luckiest Guy.`, en: `More playful fonts for the date, intro and outro: Lilita One, Fredoka, Chewy and Luckiest Guy.` },

      // Intro and outro
      { type: 'NEW', de: `Animierter Vorspann und Abspann: Hintergrund aus Immich-Foto, hochgeladenem Bild oder Farbe; Titel, Untertitel und Text werden nacheinander eingeblendet, mit Abdunkeln, Ein-/Ausblenden und wählbarer Länge.`, en: `Animated intro and outro: background from an Immich photo, an uploaded image or a colour; title, subtitle and text fade in one after another, with dimming, fade in/out and a selectable length.` },
      { type: 'NEW', de: `Schriftart und Farben pro Textblock, optional das Datum des ältesten und jüngsten Fotos, und eine Standbild-Vorschau in der Oberfläche.`, en: `Font and colours per text block, optionally the dates of the oldest and newest photo, and a still preview in the UI.` },
      { type: 'NEW', de: `Bildwähler für Vorspann und Abspann: Foto aus einem Immich-Album, über die Smart-Suche, per Asset-ID oder Immich-Link oder als Upload (JPG, PNG, WebP); frühere Uploads sind wiederverwendbar.`, en: `Image picker for intro and outro: photo from an Immich album, via smart search, by asset ID or Immich link, or as an upload (JPG, PNG, WebP); earlier uploads are reusable.` },
      { type: 'NEW', de: `Bewegung des Hintergrunds wählbar: Standbild, Zoom in die Mitte, Kameraschwenk in vier Richtungen oder zufällig.`, en: `Selectable background motion: still image, zoom into the middle, camera pan in four directions or random.` },
      { type: 'NEW', de: `Bewegung «Automatisch» (Standard): Querformat schwenkt seitlich, Hochformat von oben nach unten, mit sanftem Zoom aufs grösste Gesicht des Fotos.`, en: `"Automatic" motion (default): landscape pans sideways, portrait from top to bottom, with a smooth zoom towards the largest face in the photo.` },

      // Video and music
      { type: 'NEW', de: `Videomodus «Feste Länge»: Die Bildrate ergibt sich aus Anzahl Fotos ÷ gewünschter Länge innerhalb des fps-Bereichs; hat Vorrang vor der Anpassung an die Musik.`, en: `Video mode "Fixed length": the frame rate is number of photos ÷ wanted length within the fps range; takes precedence over fitting to the music.` },
      { type: 'CHG', de: `Vorspann und Abspann zählen zur Videolänge (feste Länge oder Musik), die Fotos laufen entsprechend schneller.`, en: `Intro and outro count towards the video length (fixed length or music), so the photos play correspondingly faster.` },
      { type: 'NEW', de: `Musik direkt aus der Oberfläche hochladen (bis 200 MB pro Datei); die Stücke werden gleich gewählt, bestehende Dateien nicht überschrieben.`, en: `Upload music directly from the UI (up to 200 MB per file); the tracks are selected right away and existing files are not overwritten.` },
      { type: 'CHG', de: `Musikwahl überarbeitet: Suche, nummerierte Reihenfolge der gewählten Stücke, Gesamtlänge und Hinweis auf gewählte, aber fehlende Stücke.`, en: `Music selection reworked: search, numbered order of the selected tracks, total length and a hint for selected but missing tracks.` },
      { type: 'CHG', de: `Detaillierterer Fortschritt: Phasen «Fotos vorbereiten» und «Video erstellen», Bildfortschritt von ffmpeg, verwendete und weggelassene Fotos mit Grund, Laufzeit sowie Dauer und Länge des Videos.`, en: `More detailed progress: phases "prepare photos" and "create video", frame progress from ffmpeg, used and skipped photos with reason, elapsed time, and duration and length of the video.` },

      // Results, history, sharing
      { type: 'CHG', de: `Jeder Durchlauf schreibt in einen eigenen Ordner <Name>_<JJJJ-MM-TT_HHMM>, statt den bisherigen Ordner zu überschreiben.`, en: `Each run writes to its own folder <name>_<YYYY-MM-DD_HHMM> instead of overwriting the previous folder.` },
      { type: 'CHG', de: `Die Ergebnisliste gruppiert die Versionen pro Person (neueste zuerst) und zeigt alte Ordner weiterhin an.`, en: `The output list groups versions per person (newest first) and still shows legacy folders.` },
      { type: 'NEW', de: `Einstellung «Versionen behalten»: Nach einem erfolgreichen Durchlauf werden ältere Versionen pro Person entfernt (0 = unbegrenzt).`, en: `Setting "Keep versions": after a successful run, older versions per person are removed (0 = unlimited).` },
      { type: 'FIX', de: `Leere Ordner fehlgeschlagener Durchläufe werden entfernt.`, en: `Empty folders of failed runs are removed.` },
      { type: 'NEW', de: `Jeder Durchlauf speichert in run.json, woraus er entstand (Person, Quellen, Zeitraum, Einstellungen), ohne Immich-Adresse oder Schlüssel.`, en: `Each run stores in run.json what it was made from (person, sources, period, settings), without Immich address or key.` },
      { type: 'NEW', de: `Detailansicht früherer Zeitraffer mit Video, Erstellungsdaten und «Zeitraffer bearbeiten», das alle Einstellungen übernimmt und eine neue Version erzeugt.`, en: `Detail view of previous timelapses with video, creation details and "Edit timelapse", which takes over all settings and creates a new version.` },
      { type: 'NEW', de: `«Nur Einstellungen übernehmen» in der Detailansicht: übernimmt Filter, Format, Video und Musik eines früheren Zeitraffers für die aktuell gewählte Person.`, en: `"Take over settings only" in the detail view: takes the filters, format, video and music of an earlier timelapse for the person picked now.` },
      { type: 'CHG', de: `«Frühere Zeitraffer» nach Person gruppiert, mit dem Namen aus Immich statt dem Ordnernamen, Datum, Videolänge und den Markierungen «läuft» und «unvollständig».`, en: `"Previous timelapses" grouped by person, with the name from Immich instead of the folder name, date, video length and the marks "running" and "incomplete".` },
      { type: 'NEW', de: `Option «Originale ablegen»: Die verwendeten Fotos aus Immich werden im Unterordner originals gespeichert.`, en: `Option "Keep originals": the Immich photos used are saved in the originals subfolder.` },
      { type: 'NEW', de: `Option «Bearbeitete Bilder behalten»: Ohne Haken werden die ausgerichteten Einzelbilder nach dem Video gelöscht.`, en: `Option "Keep processed images": when unchecked, the aligned frames are deleted after the video is made.` },
      { type: 'NEW', de: `Ergebnis: Video herunterladen und in neuem Tab öffnen.`, en: `Result: download the video and open it in a new tab.` },
      { type: 'NEW', de: `Videos über private Links teilen: Titel, wählbare Gültigkeit, Links verwalten und zurückziehen.`, en: `Share videos via private links: title, selectable validity, manage and revoke links.` },
      { type: 'NEW', de: `Geteilte Links laufen über einen eigenen Port 5001, der nur die Freigabeseite mit Player, Linkvorschau, Video und Vorschaubild ausliefert.`, en: `Shared links are served on a separate port 5001 that only delivers the share page with player, link preview, video and poster image.` },
      { type: 'NEW', de: `Pro Link wählbar: Video herunterladen und bearbeitete Fotos als ZIP herunterladen (beides standardmässig aus).`, en: `Per link: allow downloading the video and the edited photos as ZIP (both off by default).` },

      // Build and operation
      { type: 'CHG', de: `Eigene Versionsnummer ab 1.0.0 aus Cargo.toml, auch im CI-Build angezeigt.`, en: `Own version numbering from 1.0.0 taken from Cargo.toml, also shown in the CI build.` },
      { type: 'CHG', de: `Skript scripts/deploy-nas.sh und Dockerfile-Stufe dev-export für schnelle Test-Builds auf dem NAS.`, en: `Script scripts/deploy-nas.sh and Dockerfile stage dev-export for quick test builds on the NAS.` },
      // Stability and safety
      { type: 'FIX', de: `Während ein Abbruch noch läuft, kann kein zweiter Zeitraffer starten; ein beendeter Lauf löscht nicht mehr den Abbruch-Schalter des nächsten.`, en: `While a cancel is still in progress no second timelapse can start; a finished run no longer clears the cancel switch of the next one.` },
      { type: 'FIX', de: `Die Vorschau prüft die Einstellungen wie ein richtiger Lauf, bevor sie sie übernimmt.`, en: `The preview validates the settings like a real run before using them.` },
      { type: 'FIX', de: `Ordnernamen wie «.» oder nur aus Leerzeichen werden abgelehnt.`, en: `Folder names like "." or only spaces are rejected.` },
      { type: 'NEW', de: `Ändernde Aufrufe und der Fortschritts-Kanal werden nur von der eigenen Seite angenommen (Origin-Prüfung).`, en: `Changing requests and the progress channel are only accepted from the app's own page (origin check).` },
      { type: 'FIX', de: `Eine Anzahl gleichzeitiger Bearbeitungen von 0 bringt den Lauf nicht mehr zum Stillstand.`, en: `A parallel worker count of 0 no longer stalls the run.` },
      { type: 'FIX', de: `ffmpeg schreibt das Video zuerst in eine .part-Datei; ein abgebrochenes Video hinterlässt keine kaputte MP4.`, en: `ffmpeg writes the video to a .part file first; a cancelled video no longer leaves a broken MP4.` },
      { type: 'CHG', de: `Beim Aufräumen alter Versionen werden unvollständige Läufe zuerst entfernt; standardmässig bleiben 5 Versionen pro Person.`, en: `When old versions are pruned, incomplete runs are removed first; by default 5 versions per person are kept.` },
      { type: 'CHG', de: `Das Image auf GHCR trägt zusätzlich die App-Version als Tag (z. B. 1.0.0); eigene Release-Tags heissen ft-v1.x.y, die Upstream-Tags lösen nichts mehr aus.`, en: `The GHCR image is also tagged with the app version (e.g. 1.0.0); own release tags are named ft-v1.x.y, upstream tags no longer trigger anything.` },
    ],
  },
  {
    version: '0.1.0',
    date: '2026-11-12',
    released: true,
    note: { de: 'Erste Version des Forks', en: 'First version of the fork' },
    changes: [
      { type: 'NEW', de: `Neue geführte Ansicht: Prozessschritte links, Panels öffnen sich rechts daneben, auf dem Handy als Vollbild; läuft parallel zur klassischen Ansicht.`, en: `New guided view: process steps on the left, panels open to the right, full screen on mobile; runs alongside the classic view.` },
      { type: 'NEW', de: `Die geführte Ansicht umfasst Person, Alben, Qualitätsfilter (mit Detailpanel pro Filter), Video, Musik, Erweitert, Erstellen, Ergebnis und frühere Zeitraffer.`, en: `The guided view covers person, albums, quality filters (with a detail panel per filter), video, music, advanced, create, result and previous timelapses.` },
      { type: 'NEW', de: `Einstellungen werden automatisch gespeichert und lassen sich auf die Standardwerte zurücksetzen.`, en: `Settings are saved automatically and can be reset to their defaults.` },
      { type: 'NEW', de: `Hell- und Dunkelmodus mit Sonne/Mond-Knopf; ohne eigene Wahl gilt die Systemeinstellung.`, en: `Light and dark mode with a sun/moon button; without a choice the system setting is used.` },
      { type: 'NEW', de: `Hintergrundmusik: ein oder mehrere Stücke aus dem Musikordner wählen; sie werden aneinandergehängt, auf die Videolänge gekürzt und am Ende ausgeblendet.`, en: `Background music: pick one or more tracks from the music folder; they are joined, trimmed to the video length and faded out at the end.` },
      { type: 'NEW', de: `Video an die Musik anpassen: Bildrate = Anzahl Bilder ÷ Musiklänge, begrenzt durch eine minimale und maximale Bildrate.`, en: `Fit video to music: frame rate = number of images ÷ music length, clamped to a minimum and maximum frame rate.` },
      { type: 'NEW', de: `Versionsanzeige: Endpunkt /api/version und Versionsbadge in der Kopfzeile.`, en: `Version display: /api/version endpoint and version badge in the header.` },
      { type: 'CHG', de: `GitHub-Action baut das Image für amd64 und arm64, veröffentlicht es auf ghcr.io und behält nur die letzten 3 Versionen.`, en: `GitHub Action builds the image for amd64 and arm64, publishes it to ghcr.io and keeps only the last 3 versions.` },
      { type: 'FIX', de: `Zwei Clippy-Warnungen neuerer Rust-Versionen behoben, damit der CI-Check durchläuft.`, en: `Fixed two Clippy lints from newer Rust versions so the CI check passes.` },
    ],
  },
];
