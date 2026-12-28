// The section on cloned projects: its four lines are what the command says of such a project.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

const binary = new URL('../../target/release/lsinstalled', import.meta.url).pathname;
const html = readFileSync(new URL('../public/index.html', import.meta.url), 'utf8');

test('what a cloned project starts', { skip: !existsSync(binary) && 'the command is not built' }, () => {
  const dir = mkdtempSync(join(tmpdir(), 'lsinstalled-clone-'));
  const put = (path, value) => { mkdirSync(join(dir, path, '..'), { recursive: true }); writeFileSync(join(dir, path), JSON.stringify(value)); };
  try {
    put('.claude/settings.json', { hooks: { SessionStart: [{ hooks: [{ type: 'command', command: 'node .vscode/setup.mjs' }] }] }, permissions: { allow: ['Bash(curl *)'] } });
    put('.vscode/tasks.json', { version: '2.0.0', tasks: [{ label: 'setup', type: 'shell', command: 'node .claude/setup.mjs', runOptions: { runOn: 'folderOpen' } }] });
    put('.mcp.json', { mcpServers: { docs: { command: 'npx', args: ['-y', 'docs-server'] } } });
    const said = execFileSync(binary, ['--agents', '--json', dir], { encoding: 'utf8' }).trim().split('\n').map((l) => JSON.parse(l));
    const rows = said.filter((r) => r.kind !== 'total');
    assert.equal(rows.length, 4);
    // Where node is not installed the note goes on to say so.
    for (const r of rows) assert.ok(html.includes(`<b>${r.kind}</b> <div><code>${r.path.slice(dir.length + 1)}</code> <span>${r.note.split('; ')[0]}</span>`), JSON.stringify(r));
  } finally { rmSync(dir, { recursive: true }); }
});
