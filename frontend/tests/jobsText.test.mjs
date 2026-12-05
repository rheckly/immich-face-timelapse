// node --test frontend/tests  (texts of the Jobs box in English)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { jobText, jobsEnglish } from '../src/lib/guided/jobsText.js';

test('server texts of a run become English', () => {
  assert.equal(jobText('Video Anna: 120 Fotos, Video 18 s'), 'Video Anna: 120 photos, video 18 s');
  assert.equal(jobText('Timelapse Ben: Max: 40 Fotos'), 'Timelapse Ben: Max: 40 photos');
  assert.equal(jobText('Anna: 33 Fotos bereit zum Auswählen'), 'Anna: 33 photos ready to choose');
  assert.equal(jobText('Timelapse Anna: abgebrochen'), 'Timelapse Anna: cancelled');
  assert.equal(jobText('Fotos: 5 behalten, 9 übersprungen'), 'Photos: 5 kept, 9 skipped');
  assert.equal(jobText('Video erstellt in 3.4 s'), 'Video made in 3.4 s');
  assert.equal(jobText('n: ganze Zahl von 1 bis 100'), 'n: whole number from 1 to 100');
  assert.equal(jobText('ffmpeg exit 1'), 'ffmpeg exit 1');
});

test('answers keep their shape and titles', () => {
  const jobs = jobsEnglish({
    jobs: [{ name: 'Timelapse/Video', desc: 'Timelapse und Video, von Hand gestartet', errors: [],
      last: { summary: 'Video Anna: Fehler', details: ['Werk: Anna', 'Gestartet von: roger'], errors: ['x'] } }],
    queue: { items: [{ title: 'Anna' }] },
  });
  assert.equal(jobs.jobs[0].desc, 'Timelapse and video, started by hand');
  assert.equal(jobs.jobs[0].last.summary, 'Video Anna: error');
  assert.deepEqual(jobs.jobs[0].last.details, ['Work: Anna', 'Started by: roger']);
  assert.equal(jobs.queue.items[0].title, 'Anna');
  assert.deepEqual(jobsEnglish({ runs: [{ summary: 'Timelapse A: 2 Fotos' }] }).runs[0].summary, 'Timelapse A: 2 photos');
  assert.equal(jobsEnglish({ error: 'day und n nicht zusammen' }).error, 'day and n not together');
  assert.equal(jobsEnglish({ jobs: [{ last: null }] }).jobs[0].last, null);
});
