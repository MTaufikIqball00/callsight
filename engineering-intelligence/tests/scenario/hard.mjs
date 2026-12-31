// Two harder synthetic tasks in a repository of about 1,200 files, full of
// functions that share names with the relevant ones.
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const MODULES = 400;
const writer = (dir) => (p, s) => {
  mkdirSync(dirname(join(dir, p)), { recursive: true });
  writeFileSync(join(dir, p), s);
};
const helpers = (name, n) => Array.from({ length: n }, (_, i) => `
export function ${name}Extra${i}(value) {
  const text = String(value).trim();
  if (text === '') return null;
  return text.padStart(${i + 2}, '0');
}
`).join('');

// Unrelated modules. Each defines its own versions of the names that matter.
function noise(w) {
  for (let i = 0; i < MODULES; i++) {
    const d = `src/unit${i}`;
    w(`${d}/calendar.js`, `export function daysIn(month) {
  return month === 2 ? 28 : 30 + (month % 2);
}
export function occupancy${i}(booked, rooms, month) {
  return booked / (rooms * daysIn(month));
}
${helpers(`cal${i}`, 8)}`);
    w(`${d}/labels.js`, `${i % 5 === 0 ? `import { normalize } from '../legacy/strings.js';\n` : `function normalize(value) {
  return String(value).toLowerCase();
}
`}export function label${i}(value) {
  return normalize(value) + ':${i}';
}
export function region${i}(name) {
  return normalize(name).slice(0, 5);
}
${helpers(`lab${i}`, 8)}`);
    w(`${d}/index.js`, `export * from './calendar.js';\nexport * from './labels.js';\n`);
  }
  w('src/legacy/strings.js', `export function normalize(value) {\n  return String(value).trim();\n}\n`);
}

const CAUSE = 'src/core/dates.js';

/** A wrong number in a report. The failing test shows only the final value. */
export const report = {
  skill: 'debug',
  prompt: 'Users say the occupancy report shows 96.8% for the north region in April 2026, although every room was booked every night. Find the root cause, fix it with a minimal change, and run the tests (npm test).',
  create(dir) {
    const w = writer(dir);
    w('package.json', '{"name":"stay","type":"module","scripts":{"test":"node --test"}}\n');
    noise(w);
    w('src/core/dates.js', `const LONG = [1, 3, 4, 5, 7, 8, 10, 12];

export function monthLength(year, month) {
  if (month === 2) return year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0) ? 29 : 28;
  return LONG.includes(month) ? 31 : 30;
}
${helpers('date', 60)}`);
    w('src/core/period.js', `import { monthLength } from './dates.js';

export function nights({ year, month }) {
  return monthLength(year, month);
}
${helpers('period', 60)}`);
    w('src/stay/closures.js', `const CLOSED = { south: 2 };

export function closedNights(region) {
  return CLOSED[region] ?? 0;
}
${helpers('closure', 60)}`);
    w('src/stay/rooms.js', `const ROOMS = { north: 10, south: 4 };

export function roomCount(region) {
  return ROOMS[region];
}
${helpers('room', 60)}`);
    w('src/stay/capacity.js', `import { nights } from '../core/period.js';
import { closedNights } from './closures.js';
import { roomCount } from './rooms.js';

export function capacity(region, period) {
  return roomCount(region) * (nights(period) - closedNights(region));
}
${helpers('capacity', 60)}`);
    w('src/stay/bookings.js', `const SOLD = { 'north-2026-4': 300, 'north-2026-5': 155 };

export function soldNights(region, { year, month }) {
  return SOLD[region + '-' + year + '-' + month] ?? 0;
}
${helpers('booking', 60)}`);
    w('src/stay/report.js', `import { soldNights } from './bookings.js';
import { capacity } from './capacity.js';

export function occupancyReport(region, period) {
  const rate = soldNights(region, period) / capacity(region, period);
  return region + ' ' + (rate * 100).toFixed(1) + '%';
}
${helpers('report', 60)}`);
    w('test/report.test.js', `import test from 'node:test';
import assert from 'node:assert/strict';
import { occupancyReport } from '../src/stay/report.js';

test('north is full in April', () => {
  assert.equal(occupancyReport('north', { year: 2026, month: 4 }), 'north 100.0%');
});
test('north is half full in May', () => {
  assert.equal(occupancyReport('north', { year: 2026, month: 5 }), 'north 50.0%');
});
`);
  },
  fix: [CAUSE, '3, 4, 5', '3, 5'],
  score: ({ changed, testsPass }) => ({ testsPass, onlyCauseChanged: changed === CAUSE }),
};

const USERS = [];
/** Who calls one particular `normalize`, among hundreds of the same name. */
export const callers = {
  skill: 'codebase-index',
  prompt: 'We want to change the function `normalize` exported by src/core/text.js. List every function in this repository that calls that exact function, including through re-exports or import aliases, and excluding other functions that merely share the name. Do not change any file. End your answer with one line: a JSON array of strings in the form "path#functionName".',
  create(dir) {
    USERS.length = 0;
    const w = writer(dir);
    w('package.json', '{"name":"stay","type":"module"}\n');
    noise(w);
    w('src/core/text.js', `export function normalize(value) {\n  return String(value).normalize('NFC').trim();\n}\n${helpers('text', 60)}`);
    w('src/core/index.js', `export { normalize } from './text.js';\n`);
    const use = (i, imp, call) => {
      const p = `src/unit${i * 17 + 3}/import${i}.js`;
      w(p, `${imp}\n${helpers(`imp${i}`, 15)}
export function load${i}(row) {
  return { id: row.id, name: ${call}(row.name) };
}
${helpers(`post${i}`, 15)}`);
      USERS.push(`${p}#load${i}`);
    };
    for (let i = 0; i < 14; i++) use(i, `import { normalize } from '../core/text.js';`, 'normalize');
    for (let i = 14; i < 18; i++) use(i, `import { normalize } from '../core/index.js';`, 'normalize');
    for (let i = 18; i < 21; i++) use(i, `import * as text from '../core/text.js';`, 'text.normalize');
    for (let i = 21; i < 23; i++) use(i, `import { normalize as clean } from '../core/text.js';`, 'clean');
  },
  expected: () => USERS,
  score({ answer, changed }) {
    let got = [];
    try { got = JSON.parse(answer.match(/\[[^\[\]]*\](?=[^\[\]]*$)/)[0]); } catch { /* scored as empty */ }
    got = new Set(got.map((s) => s.replaceAll('\\', '/').replace(/^\.\//, '')));
    const hit = USERS.filter((u) => got.has(u)).length;
    return { found: `${hit}/${USERS.length}`, wrong: got.size - hit, untouched: changed === '' };
  },
};
