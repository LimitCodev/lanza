// The section on --state and --since: what the page tells is what the command says after the same installation.
import assert from 'node:assert/strict';
import { appendFileSync, chmodSync, existsSync, mkdirSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { test } from 'node:test';
import { HOME, LOCAL } from '../public/assets/lookup.js';
import { ask, build } from './world.mjs';

const binary = new URL('../../target/release/lsinstalled', import.meta.url).pathname;

test('what changed after installing jq and tool', { skip: !existsSync(binary) && 'the command is not built' }, () => {
  const root = build(binary), units = `${HOME}/.config/systemd/user`;
  const run = (...args) => ask(root, [LOCAL, '/usr/local/bin', '/usr/bin'], ['--json', ...args]).trim().split('\n').map((l) => JSON.parse(l));
  const put = (path, text) => { writeFileSync(root + path, text); chmodSync(root + path, 0o755); };
  try {
    mkdirSync(`${root}${units}/default.target.wants`, { recursive: true });
    mkdirSync(`${root}/etc`);
    writeFileSync(`${root}/etc/passwd`, `me:x:1000:1000::${HOME}:/bin/sh\n`);
    writeFileSync(`${root}${HOME}/.bashrc`, 'a\n'.repeat(114));
    const [{ version: id }] = run('--state');
    assert.match(id, /^[0-9a-f]{16}$/);

    put('/usr/local/bin/tool', '#!/bin/sh\n');
    writeFileSync(`${root}${units}/tool.service`, '[Service]\nExecStart=/usr/local/bin/tool\n');
    symlinkSync('../tool.service', `${root}${units}/default.target.wants/tool.service`);
    writeFileSync(`${root}${HOME}/.bashrc`, 'a\n'.repeat(118));
    put('/usr/bin/jq', '#!/bin/sh\n');
    writeFileSync(`${root}/var/lib/dpkg/info/jq.list`, '/.\n/usr/bin/jq\n');
    appendFileSync(`${root}/var/lib/dpkg/status`, 'Package: jq\nStatus: install ok installed\nMaintainer: Example <me@localhost>\nArchitecture: amd64\nVersion: 1.8.1-1\n\n');

    const rows = run('--since', id).map((r) => [r.kind, r.path ?? `${r.package} ${r.version}`, r.note?.replace(/ \d{4}-.*/, '')]);
    assert.deepEqual(rows.slice(0, 5), [
      ['added', '/usr/local/bin/tool', 'last changed'],
      ['added', 'jq 1.8.1-1', undefined],
      ['added', `${units}/default.target.wants/tool.service`, 'starts by itself, with default.target'],
      ['added', `${units}/tool.service`, 'a unit: a link to it in a .wants directory says whether it starts by itself'],
      ['changed', `${HOME}/.bashrc`, 'read when a shell starts: 118 lines, was 114'],
    ]);
  } finally { rmSync(root, { recursive: true }); }
});
