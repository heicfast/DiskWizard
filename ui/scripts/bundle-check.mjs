#!/usr/bin/env node
/**
 * bundle-check.mjs — the shipped-bundle gate (grid #53 + the shipped-product
 * rule). Two assertions:
 *   1. gzip-size budget: main app chunk (index-*.js) and total initial JS.
 *   2. SIMULATOR ABSENCE: no dev-simulator string literal may appear in any
 *      shipped JS asset, and the exclusion stub's message must be present.
 *      String literals survive minification, so fixture model names /
 *      device ids / scenario ids are reliable markers. This gate exists
 *      because the simulator-exclusion alias silently failed on the Windows
 *      builder (run 46914546092: +30 kB simulator in the shipped bundle,
 *      size still within budget — a size gate alone cannot catch it).
 *      MOCK_OK=1 skips part 2 (used for `build:mock` bundles, which
 *      legitimately contain the labeled simulator).
 */
import { readFileSync, readdirSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

// fileURLToPath (not .pathname): URL pathnames keep a leading "/" before the
// drive letter on Windows, which breaks path resolution there.
const DIST = fileURLToPath(new URL('../dist/assets', import.meta.url));
const MAIN_BUDGET_KB = Number(process.env.BUDGET_MAIN_KB ?? 200);
const TOTAL_BUDGET_KB = Number(process.env.TOTAL_BUDGET_KB ?? 500);

/** Unique-to-the-simulator string literals (fixtures/mock world). */
const SIMULATOR_MARKERS = [
  'Samsung 970 EVO', // fixture device model
  'Seagate Barracuda', // fixture device model
  'WD Red Pro', // fixture device model
  'dev-recycle-bin', // fixture device id
  'LOC-RECYCLE', // fixture serial
  'large-ntfs', // MockScenarioId value
];
/** Present in a production build (the exclusion stub's constructor message). */
const STUB_MESSAGE = 'dev simulator is not part of this build';

const files = readdirSync(DIST).filter((f) => f.endsWith('.js'));
let mainGzipKb = 0;
let totalGzipKb = 0;
let stubPresent = false;
const foundMarkers = [];

for (const f of files) {
  const buf = readFileSync(join(DIST, f));
  const text = buf.toString('utf8');
  const gzipKb = gzipSync(buf).length / 1024;
  totalGzipKb += gzipKb;
  if (f.startsWith('index-')) mainGzipKb = gzipKb;
  if (text.includes(STUB_MESSAGE)) stubPresent = true;
  for (const marker of SIMULATOR_MARKERS) {
    if (text.includes(marker)) foundMarkers.push(`${f}: ${JSON.stringify(marker)}`);
  }
}

console.log(`bundle: main ${mainGzipKb.toFixed(1)} KB gzip (budget ${MAIN_BUDGET_KB} KB)`);
console.log(`bundle: total ${totalGzipKb.toFixed(1)} KB gzip (budget ${TOTAL_BUDGET_KB} KB)`);

const mockOk = process.env.MOCK_OK === '1';
let failed = false;
if (mainGzipKb > MAIN_BUDGET_KB) {
  console.error('FAIL: main chunk exceeds budget');
  failed = true;
}
if (totalGzipKb > TOTAL_BUDGET_KB) {
  console.error('FAIL: total initial JS exceeds budget');
  failed = true;
}
if (files.length === 0) {
  console.error('FAIL: no JS assets found — did `pnpm build` run?');
  failed = true;
}
if (!mockOk) {
  if (foundMarkers.length > 0) {
    console.error(`FAIL: dev-simulator markers in the shipped bundle (exclusion broken?):\n  ${foundMarkers.join('\n  ')}`);
    failed = true;
  } else {
    console.log('bundle: zero simulator markers in shipped JS ✓');
  }
  if (!stubPresent) {
    console.error('FAIL: the simulator-exclusion stub is absent from the bundle — the mock module may have replaced it');
    failed = true;
  } else {
    console.log('bundle: simulator-exclusion stub present ✓');
  }
}
process.exit(failed ? 1 : 0);
