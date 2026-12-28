// The demo of the page against the command: every order of every choice of directories in PATH, for every name.
// With the command built and bwrap there, it is asked; without them, its recorded answers are used.
//   cargo build --release -p lsinstalled && node --test site/test/     RECORD=1 writes the answers again
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { test } from 'node:test';
import { FILES, NAMES, lookup } from '../public/assets/lookup.js';
import { ask, build } from './world.mjs';

const binary = new URL('../../target/release/lsinstalled', import.meta.url).pathname;
const recorded = new URL('answers.json', import.meta.url);
const orders = (left) => left.flatMap((d) => [[d], ...orders(left.filter((x) => x !== d)).map((o) => [d, ...o])]);
const all = orders(Object.keys(FILES));

function real() {
  const bwrap = () => { try { execFileSync('bwrap', ['--version']); return true; } catch { return false; } };
  if (!existsSync(binary) || !bwrap()) return null;
  const root = build(binary);
  try {
    return Object.fromEntries(all.map((dirs) => [dirs.join(':'), ask(root, dirs, ['--json', ...NAMES]).trim().split('\n').map((l) => JSON.parse(l))]));
  } finally { rmSync(root, { recursive: true }); }
}

test('the page answers as the command does', (t) => {
  const asked = real();
  if (asked && process.env.RECORD) writeFileSync(recorded, JSON.stringify(asked) + '\n');
  t.diagnostic(asked ? 'asked the command' : 'used its recorded answers');
  const want = asked ?? JSON.parse(readFileSync(recorded, 'utf8'));
  let n = 0;
  for (const dirs of all) for (const [i, name] of NAMES.entries()) {
    assert.deepEqual(lookup(name, dirs), want[dirs.join(':')][i], `${name} with PATH=${dirs.join(':')}`);
    n++;
  }
  t.diagnostic(`${n} answers`);
  assert.equal(n, 512);
});

test('the page is the one site/page.html gives', async () => {
  const { FILE, page } = await import('../build.mjs');
  assert.ok(readFileSync(FILE, 'utf8') === page(), 'run node site/build.mjs');
});
