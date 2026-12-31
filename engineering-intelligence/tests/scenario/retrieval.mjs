// Deterministic retrieval benchmark. No model is involved: it measures how much
// source two fixed procedures return for the same bug, not how Claude behaves
// and not tokens.
//
//   node tests/scenario/retrieval.mjs
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { CAUSE, CONTROLS, FIX, create } from './fixture.mjs';

const bin = join(dirname(fileURLToPath(import.meta.url)), '../../bin/engineering-intelligence');
const dir = mkdtempSync(join(tmpdir(), 'ei-bench-'));
const ei = (args, input) => execFileSync(bin, args, { cwd: dir, encoding: 'utf8', input });
const walk = (d) => readdirSync(d, { withFileTypes: true }).flatMap((e) =>
  e.name.startsWith('.') ? [] : e.isDirectory() ? walk(join(d, e.name)) : [relative(dir, join(d, e.name)).replaceAll('\\', '/')]);

class Meter {
  files = new Set(); lines = 0; sourceBytes = 0; toolBytes = 0;
  read(p, a = 1, b = Infinity) {
    const part = readFileSync(join(dir, p), 'utf8').split('\n').slice(a - 1, b);
    this.files.add(p); this.lines += part.length; this.sourceBytes += part.join('\n').length;
  }
  out(s) { this.toolBytes += s.length; return s; }
  row(name) {
    return { workflow: name, files: this.files.size, lines: this.lines, sourceBytes: this.sourceBytes, toolOutputBytes: this.toolBytes,
      reachedCause: this.files.has(CAUSE), controlFiles: [...this.files].filter(CONTROLS).length };
  }
}

function scenario(label, padding) {
  create(dir, { padding });
  const test = spawnSync('node', ['--test'], { cwd: dir, encoding: 'utf8' });
  const trace = test.stdout + test.stderr;
  if (test.status === 0) throw new Error('fixture should fail');
  const all = walk(dir);

  // A: read every source file.
  const broad = new Meter();
  all.filter((p) => p.endsWith('.js')).forEach((p) => broad.read(p));

  // B: no index, competent: open the traced file, then follow imports by hand.
  const manual = new Meter();
  const queue = [...new Set([...trace.matchAll(/((?:src|test)[\\/][\w\\/.]+\.js):\d+/g)].map((m) => m[1].replaceAll('\\', '/')))];
  for (const p of queue) {
    if (manual.files.has(p)) continue;
    manual.read(p);
    for (const m of readFileSync(join(dir, p), 'utf8').matchAll(/from '(\.[^']+)'/g)) queue.push(join(dirname(p), m[1]).replaceAll('\\', '/'));
  }

  // C: index: trace -> symbols, then callees until nothing new, reading ranges.
  ei(['index']);
  const indexed = new Meter();
  const seen = new Set();
  const names = [];
  const visit = (path, span, name) => {
    const key = path + span;
    if (seen.has(key)) return;
    seen.add(key);
    const [a, b] = span.split('-').map(Number);
    indexed.read(path, a, b ?? a);
    if (name) names.push(name);
  };
  indexed.out(ei(['query', 'trace'], trace));
  for (const r of JSON.parse(ei(['query', 'trace', '--json'], trace)).results)
    if (r.symbol_lines) visit(r.path, r.symbol_lines, r.symbol.split(/[ .]/).pop());
  while (names.length) {
    const n = names.shift();
    if (!/^\w+$/.test(n)) continue;
    indexed.out(ei(['query', 'callees', n]));
    for (const r of JSON.parse(ei(['query', 'callees', n, '--json'])).results)
      if (r.link === 'linked') visit(r.path, r.lines, r.name);
  }
  console.log(`\n${label} (${all.length} files in the repository)`);
  console.table([broad.row('A read everything'), manual.row('B follow imports, no index'), indexed.row('C index')]);

  // Apply the known fix, run the tests, refresh.
  const [path, from, to] = FIX;
  writeFileSync(join(dir, path), readFileSync(join(dir, path), 'utf8').replace(from, to));
  const linked = JSON.parse(ei(['query', 'tests', path, '--json'])).results.map((r) => r.path);
  const pass = spawnSync('node', ['--test', ...linked], { cwd: dir }).status === 0;
  const run = JSON.parse(ei(['refresh', '--json']));
  const state = JSON.parse(ei(['status', '--json'])).state;
  console.log(`after the fix: linked tests ${linked.join(', ')} ${pass ? 'pass' : 'FAIL'}; refresh parsed ${run.files_parsed} file; index ${state}`);
  if (!indexed.files.has(CAUSE) || [...indexed.files].some(CONTROLS) || !pass || run.files_parsed !== 1 || state !== 'FRESH') process.exitCode = 1;
}

try {
  scenario('Small files', 0);
  scenario('Realistic files, 60 unrelated helpers in each relevant file', 60);
  console.log('\nBytes are not tokens. Building the index is a one-off local cost and is not shown.');
} finally {
  rmSync(dir, { recursive: true, force: true });
}
