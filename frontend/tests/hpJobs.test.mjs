// node --test frontend/tests  (hp-jobs.* stay byte-equal to Smart Albums)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const pub = join(dirname(fileURLToPath(import.meta.url)), '..', 'public');
const md5 = (f) => createHash('md5').update(readFileSync(join(pub, f))).digest('hex');

test('hp-jobs.js and hp-jobs.css are the copies of Smart Albums (f6948f4 plus framed close and back, timeline labels by space, close option)', () => {
  assert.equal(md5('hp-jobs.js'), '8fe1849d7d2f28837f5528349f645436');
  assert.equal(md5('hp-jobs.css'), '2f5986e8e40b5ddb4284ab0eee3d73a9');
});
