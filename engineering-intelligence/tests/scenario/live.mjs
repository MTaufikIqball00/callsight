// Live comparison: Claude Code does the same task without the plugin, with it
// installed, and with a skill called explicitly. It calls the model, so it uses
// your plan or API credit.
//
//   node tests/scenario/live.mjs [easy|report|callers|refactor] [runs-per-arm] [model]
//
// Set EI_LIVE_LOGS to a directory to keep the raw transcripts.
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { CAUSE, create } from './fixture.mjs';
import { callers, refactor, report } from './hard.mjs';

const easy = {
  skill: 'debug',
  prompt: 'The test suite fails (npm test). Find the root cause, fix it with a minimal change, and run the tests.',
  create: (dir) => create(dir, { padding: 60 }),
  score: ({ changed, testsPass }) => ({ testsPass, onlyCauseChanged: changed === CAUSE }),
};
const which = process.argv[2] ?? 'easy';
const task = { easy, report, callers, refactor }[which];
if (!task) throw new Error(`unknown task ${which}`);
const runs = Number(process.argv[3] ?? 1);
const model = process.argv[4];
const logs = process.env.EI_LIVE_LOGS;
const AT_ONCE = Number(process.env.EI_LIVE_AT_ONCE ?? 3);

const plugin = join(dirname(fileURLToPath(import.meta.url)), '../..');
const bin = join(plugin, 'bin/engineering-intelligence');

function claude(cwd, prompt, extra) {
  const args = ['-p', prompt, '--output-format', 'stream-json', '--verbose', '--no-session-persistence', '--strict-mcp-config', '--max-budget-usd', '1.5',
    '--permission-mode', 'acceptEdits', '--allowedTools', 'Bash(npm test *)', 'Bash(node --test *)', 'Bash(engineering-intelligence *)', 'Bash(git *)',
    ...(model ? ['--model', model] : []), ...extra];
  return new Promise((done) => {
    const p = spawn('claude', args, { cwd, stdio: ['ignore', 'pipe', 'ignore'], timeout: 400_000 });
    let out = '';
    p.stdout.on('data', (d) => (out += d));
    p.on('close', () => done(out.split('\n').flatMap((l) => { try { return [JSON.parse(l)]; } catch { return []; } })));
  });
}

async function arm({ slug, withPlugin, prompt, n }) {
  const dir = mkdtempSync(join(tmpdir(), 'ei-live-'));
  try {
    task.create(dir);
    const git = (...a) => spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.invalid', '-c', 'core.autocrlf=false', ...a], { cwd: dir, encoding: 'utf8' });
    git('init', '-q'); git('add', '-A'); git('commit', '-qm', 'fixture');
    if (withPlugin) spawnSync(bin, ['index'], { cwd: dir });
    const start = Date.now();
    const log = await claude(dir, prompt, withPlugin ? ['--plugin-dir', plugin] : []);
    const seconds = Math.round((Date.now() - start) / 1000);
    if (logs) {
      mkdirSync(logs, { recursive: true });
      writeFileSync(join(logs, `${which}-${slug}-${n}.jsonl`), log.map((m) => JSON.stringify(m)).join('\n'));
    }
    const end = log.find((m) => m.type === 'result') ?? {};
    if (end.is_error || !end.usage) return { arm: slug, error: String(end.result ?? end.subtype ?? 'no result').slice(0, 90) };
    const calls = log.filter((m) => m.type === 'assistant').flatMap((m) => m.message.content).filter((c) => c.type === 'tool_use');
    // Claude reads through Read and through Bash (cat, grep): count everything.
    const results = log.filter((m) => m.type === 'user' && Array.isArray(m.message.content)).flatMap((m) => m.message.content)
      .filter((c) => c.type === 'tool_result').map((c) => (typeof c.content === 'string' ? c.content : JSON.stringify(c.content)));
    const u = end.usage;
    return {
      arm: slug,
      ...task.score({
        dir,
        changed: git('diff', '--name-only').stdout.trim(),
        testsPass: which === 'callers' ? null : spawnSync('node', ['--test'], { cwd: dir }).status === 0,
        answer: String(end.result),
      }),
      calls: calls.length, indexCalls: calls.filter((c) => /engineering-intelligence/.test(c.input.command ?? '')).length,
      toolChars: results.join('').length,
      input: u.input_tokens + u.cache_creation_input_tokens + u.cache_read_input_tokens,
      uncached: u.input_tokens + u.cache_creation_input_tokens, output: u.output_tokens,
      usd: Number(end.total_cost_usd.toFixed(3)), seconds,
      index: withPlugin ? JSON.parse(spawnSync(bin, ['status', '--json'], { cwd: dir, encoding: 'utf8' }).stdout).state : 'n/a',
    };
  } finally {
    // Windows may hold the directory briefly after the session ends.
    try { rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 }); } catch { console.error(`left behind: ${dir}`); }
  }
}

// The order of arms rotates, because later sessions profit from a warm cache.
const queue = [];
for (let n = 0; n < runs; n++) {
  const round = [
    { slug: 'without', withPlugin: false, prompt: task.prompt, n },
    { slug: 'installed', withPlugin: true, prompt: task.prompt, n },
    { slug: 'skill', withPlugin: true, prompt: `/engineering-intelligence:${task.skill} ${task.prompt}`, n },
  ];
  queue.push(...round.slice(n % 3), ...round.slice(0, n % 3));
}
const rows = [];
await Promise.all(Array.from({ length: AT_ONCE }, async (_, i) => {
  // Sessions that start together can compete to renew the login.
  await new Promise((r) => setTimeout(r, i * 4000));
  for (let job; (job = queue.shift());) rows.push(await arm(job));
}));
rows.sort((a, b) => b.arm.localeCompare(a.arm));
console.table(rows);
if (rows.some((r) => r.error)) { console.error('BLOCKED: at least one run did not complete'); process.exitCode = 1; }
