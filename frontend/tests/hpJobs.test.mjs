// node --test frontend/tests  (hp-jobs.* stay byte-equal to Smart Albums)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const pub = join(dirname(fileURLToPath(import.meta.url)), '..', 'public');
const md5 = (f) => createHash('md5').update(readFileSync(join(pub, f))).digest('hex');

test('hp-jobs.js and hp-jobs.css are the copies of Smart Albums 5e90aa8 (v1.0.179)', () => {
  assert.equal(md5('hp-jobs.js'), '9b69f772ae041d9449ea55da09bbf0f6');
  assert.equal(md5('hp-jobs.css'), 'cb4954175dfee5c785de9e7b5e616a77');
});
