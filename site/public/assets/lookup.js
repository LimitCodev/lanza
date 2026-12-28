// The rule of `lsinstalled NAME`, on a small invented machine: a port of `program`, `packages` and `brings` in
// src/lookup.rs and of `find` in src/offpath.rs. site/test/lookup.test.mjs compares it with the command itself.
export const HOME = '/home/me';
export const LOCAL = `${HOME}/.local/bin`;
export const NVM = `${HOME}/.nvm/versions/node/v22.10.1/bin`;

// `why` is set where the file is there and cannot start.
export const FILES = {
  [LOCAL]: { docker: {}, black: { why: `its interpreter is not there: ${HOME}/venv/bin/python3` } },
  '/usr/local/bin': { python3: {} },
  '/usr/bin': { docker: {}, black: {}, python3: {}, git: {}, rg: {} },
  [NVM]: { node: {} },
};
export const PACKAGES = {
  docker: { version: '29.1.3-1', programs: ['docker'] },
  black: { version: '25.11.0-1', programs: ['black'] },
  python3: { version: '3.13.9-1', programs: ['python3'] },
  git: { version: '2.52.0-1', programs: ['git'] },
  ripgrep: { version: '15.1.0-1', programs: ['rg'] },
  zlib: { version: '1.3.1-2', programs: [] },
};
export const NAMES = ['docker', 'python3', 'black', 'node', 'rg', 'ripgrep', 'zlib', 'terraform'];
// The order of PLACES in src/offpath.rs.
const PLACES = ['/usr/local/bin', '/usr/bin', LOCAL, NVM];

const copies = (name, dirs) => dirs.filter((d) => FILES[d][name]).map((d) => ({ dir: d, path: `${d}/${name}`, ...FILES[d][name] }));
const ownerOf = (path) => Object.keys(PACKAGES).find((p) => PACKAGES[p].programs.some((n) => `/usr/bin/${n}` === path));

function offPath(name, dirs) {
  const found = copies(name, PLACES.filter((d) => !dirs.includes(d)));
  const good = found.filter((c) => !c.why);
  if (good.length) return { good, note: `there, but not on PATH: ${good.map((c) => c.path).join(', ')}` };
  return found.length ? { good, note: `there, but not on PATH, and does not run: ${found[0].path}: ${found[0].why}` } : null;
}

/** What `lsinstalled NAME` answers with these directories in PATH, in this order. */
export function lookup(name, dirs) {
  const row = { query: name, kind: 'missing', path: null, package: null, version: null, note: null };
  const [first, ...rest] = copies(name, dirs);
  const notes = [];
  if (first) {
    row.path = first.path;
    row.kind = first.why ? 'noexec' : 'cmd';
    if (first.why) notes.push(`there, but ${first.why}`);
    if (rest.length) notes.push(`also ${rest.map((c) => `${c.path} (shadowed)`).join(', ')}`);
    const off = first.why && offPath(name, dirs);
    if (off?.good.length) notes.push(off.note);
    row.package = ownerOf(first.path) ?? null;
    if (!row.package) notes.push('no system package has it');
  } else if (PACKAGES[name]) {
    row.kind = 'pkg';
    row.package = name;
    const programs = PACKAGES[name].programs;
    // Started by name only when the first copy in PATH is the package's own.
    const own = programs.filter((n) => copies(n, dirs)[0]?.path === `/usr/bin/${n}`);
    if (own.length) { row.path = `/usr/bin/${own[0]}`; notes.push(`runs as ${own[0]}`); }
    else notes.push(programs.length ? `programs this user cannot start by name: ${programs.map((n) => `/usr/bin/${n}`).join(', ')}` : 'no programs');
  } else {
    const off = offPath(name, dirs);
    if (off) notes.push(off.note);
  }
  if (row.package) row.version = PACKAGES[row.package].version;
  row.note = notes.join('; ') || null;
  return row;
}
