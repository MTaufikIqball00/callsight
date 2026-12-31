// Static consistency checks that `claude plugin validate` does not make.
//   node tests/check-plugin.mjs
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const read = (p) => readFileSync(join(root, p), 'utf8');
const errors = [];
const fail = (m) => errors.push(m);
const SKILL = new Set(['name', 'description', 'allowed-tools']);

function front(p, allowed) {
  const m = read(p).match(/^---\n([\s\S]*?)\n---\n/);
  if (!m) return fail(`${p}: no frontmatter`), {};
  const f = {};
  for (const l of m[1].split('\n')) {
    const [, k, v] = l.match(/^([\w-]+): (.*)$/) ?? [];
    if (!k || !allowed.has(k)) fail(`${p}: unexpected line "${l}"`);
    if (k === 'description' && !/^"[^"\\]*"$/.test(v)) fail(`${p}: quote the description`);
    f[k] = v;
  }
  return f;
}

const skills = readdirSync(join(root, 'skills')).map((d) => [d, `skills/${d}/SKILL.md`]);
let listing = 0;
for (const [name, p] of skills) {
  const f = front(p, SKILL);
  if (f.name !== name) fail(`${p}: name differs from file`);
  if (!f.description || f.description.length > 400) fail(`${p}: description missing or too long`);
  listing += f.description?.length ?? 0;
  const text = read(p);
  if (text.split('\n').length > 200) fail(`${p}: too long`);
  for (const [, r] of text.matchAll(/\$\{CLAUDE_PLUGIN_ROOT\}\/(references\/[\w-]+\.md)/g)) if (!existsSync(join(root, r))) fail(`${p}: missing ${r}`);
}

const cited = skills.map(([, p]) => read(p)).join('\n');
for (const r of readdirSync(join(root, 'references'))) if (!cited.includes(r)) fail(`references/${r} is never used`);

// Every CLI command named in the docs must exist.
const help = execFileSync(join(root, 'bin/engineering-intelligence'), ['--help'], { encoding: 'utf8' });
const docs = ['README.md', 'INSTALL.md', 'CONFIGURATION.md', 'TOKEN-OPTIMIZATION.md', 'SECURITY.md', 'templates/CLAUDE.md.snippet'].filter((p) => existsSync(join(root, p)));
for (const p of [...docs, ...skills.map((s) => s[1])])
  for (const [, c, sub] of read(p).matchAll(/engineering-intelligence(?:\.exe)?`? (doctor|[a-z]+)(?: ([a-z]+))?/g)) {
    if (/`$/.test(c)) continue;
    const known = new RegExp(`^  ${c}\\b`, 'm').test(help);
    if (['query', 'fact'].includes(c) && sub && !new RegExp(`^  ${c} ${sub}\\b`, 'm').test(help)) fail(`${p}: unknown subcommand ${c} ${sub}`);
    if (!known && read(p).includes(`\`engineering-intelligence ${c}`)) fail(`${p}: unknown command ${c}`);
  }

const hooks = JSON.parse(read('hooks/hooks.json')).hooks;
for (const h of Object.values(hooks).flat().flatMap((g) => g.hooks)) if (!h.args || !(h.timeout || h.async)) fail('hooks need exec form, and a timeout unless async');

console.log(`${skills.length} skills, ${listing} characters of always-listed descriptions`);
errors.forEach((e) => console.error('FAIL ' + e));
process.exit(errors.length ? 1 : 0);
