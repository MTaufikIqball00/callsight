// Synthetic repository with one planted defect.
//
// The exception surfaces in src/billing/invoice.js. The cause is in
// src/pricing/discount.js, which returns undefined for one customer tier.
// src/mail and the src/feature* modules are unrelated controls.
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

export const CAUSE = 'src/pricing/discount.js';
export const RELEVANT = ['src/pricing/discount.js', 'src/pricing/quote.js', 'src/billing/invoice.js', 'test/invoice.test.js'];
export const CONTROLS = (p) => p.startsWith('src/mail/') || p.startsWith('src/feature');

// Unrelated helpers appended to the relevant files, to give them a realistic size.
const pad = (name, n) => Array.from({ length: n }, (_, i) => `
export function ${name}Helper${i}(value) {
  const text = String(value).trim();
  if (text === '') return null;
  return text.padStart(${i + 2}, '0');
}
`).join('');

export const FIX = [CAUSE, 'silver: 0.05 }', 'silver: 0.05, gold: 0.1 }'];

export function create(dir, { features = 40, padding = 0 } = {}) {
  rmSync(dir, { recursive: true, force: true });
  const w = (p, s) => {
    mkdirSync(dirname(join(dir, p)), { recursive: true });
    writeFileSync(join(dir, p), s);
  };
  w('package.json', '{"name":"billing-demo","type":"module","scripts":{"test":"node --test"}}\n');
  w('README.md', '# Billing demo\n\nInvoices with tier discounts. Tiers: standard 0%, silver 5%, gold 10%.\n');
  w('src/pricing/discount.js', `const RATES = { standard: 0, silver: 0.05 };

// Fraction of the price taken off for a customer tier.
export function discountFor(tier) {
  return RATES[tier];
}
` + pad('discount', padding));
  w('src/pricing/quote.js', `import { discountFor } from './discount.js';

export function quote(customer, lines) {
  const gross = lines.reduce((sum, l) => sum + l.price * l.qty, 0);
  const off = discountFor(customer.tier);
  return { gross, net: gross - gross * off };
}
` + pad('quote', padding));
  w('src/billing/invoice.js', `import { quote } from '../pricing/quote.js';

function format(amount) {
  if (!Number.isFinite(amount)) throw new TypeError('amount is not a number');
  return amount.toFixed(2);
}

export function renderInvoice(customer, lines) {
  const q = quote(customer, lines);
  return customer.name + ': ' + format(q.net);
}
` + pad('invoice', padding));
  w('test/invoice.test.js', `import test from 'node:test';
import assert from 'node:assert/strict';
import { renderInvoice } from '../src/billing/invoice.js';

const lines = [{ price: 50, qty: 2 }];
test('standard customer pays full price', () => {
  assert.equal(renderInvoice({ name: 'Ann', tier: 'standard' }, lines), 'Ann: 100.00');
});
test('gold customer gets ten percent off', () => {
  assert.equal(renderInvoice({ name: 'Bo', tier: 'gold' }, lines), 'Bo: 90.00');
});
`);
  w('src/mail/sender.js', `export function sendInvoice(to, body) {
  return { to, body, amount: body.length };
}
`);
  for (let i = 0; i < features; i++) {
    const body = Array.from({ length: 12 }, (_, k) => `export function step${i}_${k}(amount, customer) {
  const invoice = { amount, customer, step: ${k} };
  if (!customer) throw new Error('customer missing');
  return invoice;
}
`).join('\n');
    w(`src/feature${i}/service.js`, body);
    w(`src/feature${i}/index.js`, `export * from './service.js';\n`);
  }
}
