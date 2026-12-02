/* Diagnostic: boot the production bundle in the simulated Tauri shell and
 * dump the invoke log, console messages and page errors. Not a CI gate —
 * the repro harness for the v1.0.1 blank-window investigation.
 *
 * The window/document references live inside page.evaluate callbacks (they
 * execute in the BROWSER context, not Node) — hence the globals below.
 */
/* global window, document */
import { chromium } from '@playwright/test';

const responses = {
  list_devices: [],
  get_driver_status: { installed: false, version: null, running: false },
  get_app_info: {
    name: 'DiskWizard',
    version: '1.0.1',
    connectorMode: 'tauri',
    engineVersion: 'diag',
    platform: 'windows',
  },
};

const browser = await chromium.launch();
const context = await browser.newContext({ viewport: { width: 1280, height: 832 } });
await context.addInitScript((serialized) => {
  const harness = { calls: [] };
  window.__DW_SHELL_TEST__ = harness;
  let callbackId = 0;
  const internals = {
    invoke: (cmd, args) => {
      harness.calls.push({ cmd, args });
      const response = serialized.responses[cmd];
      if (response !== undefined) return Promise.resolve(response);
      return Promise.reject({ message: `diag: no responder for '${cmd}'` });
    },
    transformCallback: (callback) => {
      callbackId += 1;
      const name = `__DW_SHELL_CB_${callbackId}`;
      Object.defineProperty(window, name, { value: callback, configurable: true });
      return callbackId;
    },
    metadata: {
      currentWindow: { label: 'main' },
      currentWebview: { label: 'main' },
      currentWebviewWindow: { label: 'main' },
    },
    plugins: {},
  };
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: internals, configurable: true });
}, { responses });

const page = await context.newPage();
page.on('console', (msg) => {
  if (msg.type() === 'error' || msg.type() === 'warning')
    console.log(`[console.${msg.type()}]`, msg.text());
});
page.on('pageerror', (err) => console.log('[pageerror]', err.message, '\n  stack:', err.stack));
await page.goto('http://localhost:4174/');
await page.waitForTimeout(5000);

const mounted = await page.evaluate(() => document.querySelector('#root')?.childElementCount ?? 0);
console.log('\n#root childElementCount:', mounted);
const calls = await page.evaluate(() => window.__DW_SHELL_TEST__?.calls.map((c) => c.cmd));
console.log('invoke log:', JSON.stringify(calls));
const text = await page.evaluate(() => document.body.textContent?.slice(0, 300));
console.log('body text head:', JSON.stringify(text));
await browser.close();
