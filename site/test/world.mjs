// Builds the invented machine of site/public/assets/lookup.js as real files, and asks the real command about it.
// Nothing of the host is read: bwrap gives the command that directory as its whole file system.
import { execFileSync } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { FILES, HOME, PACKAGES } from '../public/assets/lookup.js';

export function build(binary) {
  const root = mkdtempSync(join(tmpdir(), 'lsinstalled-world-'));
  const put = (path, text, mode = 0o644) => {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text);
    chmodSync(join(root, path), mode);
  };
  put('/lsinstalled', '');
  copyFileSync(binary, join(root, 'lsinstalled')); chmodSync(join(root, 'lsinstalled'), 0o755);
  mkdirSync(join(root, 'bin')); copyFileSync(binary, join(root, 'bin/sh')); // any program that starts will do as `sh`
  for (const [dir, files] of Object.entries(FILES))
    for (const [name, { why }] of Object.entries(files))
      put(`${dir}/${name}`, why ? `#!${why.split(': ')[1]}\n` : '#!/bin/sh\n', 0o755);
  let status = '';
  for (const [name, { version, programs }] of Object.entries(PACKAGES)) {
    status += `Package: ${name}\nStatus: install ok installed\nMaintainer: Example <me@localhost>\nArchitecture: amd64\nVersion: ${version}\n\n`;
    put(`/var/lib/dpkg/info/${name}.list`, ['/.', '/usr', '/usr/bin', ...programs.map((n) => `/usr/bin/${n}`), ''].join('\n'));
  }
  put('/var/lib/dpkg/status', status);
  return root;
}

export function ask(root, dirs, args) {
  return execFileSync('bwrap', ['--unshare-all', '--uid', '1000', '--gid', '1000', '--clearenv', '--bind', root, '/',
    '--setenv', 'HOME', HOME, '--setenv', 'PATH', dirs.join(':'), '/lsinstalled', ...args], { encoding: 'utf8' });
}
