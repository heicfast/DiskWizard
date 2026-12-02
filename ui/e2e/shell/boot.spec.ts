import { expect, test, type Page } from '@playwright/test';

/**
 * SHELL BOOT GATE — boots the PRODUCTION bundle in a simulated Tauri shell.
 *
 * The simulated `__TAURI_INTERNALS__` is injected with `context.addInitScript`
 * (runs before any page script — the same guarantee WebView2 gives Tauri's
 * init scripts). It implements exactly what @tauri-apps/api v2 reads:
 *   - `invoke(cmd, args, options)`  (core.js)
 *   - `transformCallback(cb, once)` (core.js — used by Channel)
 *   - `metadata.currentWindow/currentWebview/currentWebviewWindow.label`
 *     (window.js — getCurrentWindow()/getCurrentWebviewWindow())
 *
 * Responders are per-test; unknown commands REJECT (the connector maps every
 * rejection to a typed ConnectorError — the UI must surface an error state,
 * never fabricate data). The invoke log stays on window so the specs can
 * assert the REAL adapter is live (v1.0.0's failure mode was the simulator
 * answering instead of IPC; v1.0.1's was a blank window).
 */

interface ShellHarness {
  readonly calls: Array<{ readonly cmd: string; readonly args: unknown }>;
}

declare global {
  interface Window {
    readonly __DW_SHELL_TEST__?: ShellHarness;
  }
}

async function installShell(page: Page, responses: Record<string, unknown>): Promise<void> {
  // NOTE: the callback below is serialized and re-created inside the page —
  // it must be fully self-contained (no outer-scope references except the
  // `serialized` argument).
  await page.context().addInitScript((serialized: { responses: Record<string, unknown> }) => {
    const harness: ShellHarness = { calls: [] };
    (window as { __DW_SHELL_TEST__?: ShellHarness }).__DW_SHELL_TEST__ = harness;

    let callbackId = 0;
    const internals = {
      invoke: (cmd: string, args: unknown) => {
        harness.calls.push({ cmd, args });
        const response = serialized.responses[cmd];
        if (response !== undefined) {
          // The rejection marker: { __reject__: "message" }
          if (
            typeof response === 'object' &&
            response !== null &&
            typeof (response as { readonly __reject__?: unknown }).__reject__ === 'string'
          ) {
            return Promise.reject(
              new Error((response as { readonly __reject__: string }).__reject__),
            );
          }
          return Promise.resolve(response);
        }
        return Promise.reject(new Error(`shell-boot test: no responder for '${cmd}'`));
      },
        transformCallback: (callback: (data: unknown) => void) => {
          callbackId += 1;
          const name = `__DW_SHELL_CB_${callbackId}`;
          Object.defineProperty(window, name, {
            value: callback,
            writable: false,
            configurable: true,
          });
          return callbackId;
        },
        metadata: {
          currentWindow: { label: 'main' },
          currentWebview: { label: 'main' },
          currentWebviewWindow: { label: 'main' },
        },
        plugins: {},
      };
      Object.defineProperty(window, '__TAURI_INTERNALS__', {
        value: internals,
        writable: false,
        configurable: true,
      });
    },
    { responses },
  );
}

/** Fail the test if the page ever throws unhandled (the blank-window class). */
function collectPageErrors(page: Page): string[] {
  const pageErrors: string[] = [];
  page.on('pageerror', (error) => {
    pageErrors.push(error.message);
  });
  return pageErrors;
}

test('the production bundle mounts inside the Tauri shell', async ({ page }) => {
  const pageErrors = collectPageErrors(page);
  await installShell(page, {
    // The real shell answers the tauri core plugins too (window chrome state,
    // close-guard event listen) — the harness models the full boot surface.
    'plugin:window|is_maximized': false,
    'plugin:event|listen': 1,
    list_devices: [],
    list_sessions: [],
    get_driver_status: { installed: false, version: null, running: false },
    get_app_info: {
      name: 'DiskWizard',
      version: '1.0.1',
      connectorMode: 'tauri',
      engineVersion: 'test-shell',
      platform: 'windows',
    },
  });

  await page.goto('/');
  await expect
    .poll(async () => page.locator('#root').evaluate((el) => el.childElementCount), {
      timeout: 15_000,
      message: 'the app never mounted — this is a blank window for the user',
    })
    .toBeGreaterThan(0);

  // The app rendered real UI (not a bare error card): substantial text.
  await expect
    .poll(async () => page.evaluate(() => document.body.textContent?.trim().length ?? 0))
    .toBeGreaterThan(200);

  // The REAL connector is live: IPC was actually invoked (the simulator would
  // answer from fixtures without ever touching invoke).
  const invokedCommands = await page.evaluate(
    () => (window.__DW_SHELL_TEST__?.calls ?? []).map((c) => c.cmd),
  );
  expect(invokedCommands, `invoke log: ${JSON.stringify(invokedCommands)}`).toContain(
    'list_devices',
  );

  // The boot watchdog stayed silent: the app mounted, so no failure card.
  const bodyText = await page.evaluate(() => document.body.textContent ?? '');
  expect(bodyText).not.toContain('failed to start');

  // No unhandled error survived boot (a thrown module error = blank window).
  expect(pageErrors).toEqual([]);
});

test('outside the shell the production build shows a typed error, not a blank', async ({
  page,
}) => {
  const pageErrors = collectPageErrors(page);
  // No __TAURI_INTERNALS__ injected: a plain browser with the production
  // bundle. The connector must fail with a typed, VISIBLE error state —
  // never silently blank, never simulated data.
  await page.goto('/');

  await expect
    .poll(async () => page.locator('#root').evaluate((el) => el.childElementCount), {
      timeout: 15_000,
      message: 'nothing rendered — production outside the shell must show a typed error state',
    })
    .toBeGreaterThan(0);

  // The devices query fails with the bridge's typed not-implemented error
  // (after its single retry) and the home page renders its error card —
  // honest, visible, non-blank.
  await expect
    .poll(async () => page.evaluate(() => document.body.textContent ?? ''), {
      timeout: 15_000,
      message: 'the typed bridge error never surfaced',
    })
    .toContain('That did not work');
  const text = await page.evaluate(() => document.body.textContent ?? '');
  expect(text).toContain('Tauri runtime');
  expect(pageErrors).toEqual([]);
});
