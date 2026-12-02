import { defineConfig, devices } from '@playwright/test';

/**
 * SHELL BOOT GATE — the release-bundle smoke.
 *
 * The e2e suite (playwright.config.ts) drives the labeled dev SIMULATOR in
 * mock mode; this config does the opposite: it boots the PRODUCTION bundle
 * (the exact artifact the desktop shell ships — simulator excluded at build
 * time) inside a simulated Tauri shell (a faithful `__TAURI_INTERNALS__`
 * injected before any page script, the same semantics as WebView2's
 * AddScriptToExecuteOnDocumentCreated) and proves:
 *
 *   1. the app MOUNTS (a boot crash is a blank window for the user — v1.0.1);
 *   2. the connector is the REAL IPC adapter (list_devices actually invoked);
 *   3. no unhandled page errors during boot;
 *   4. outside the shell, the production build surfaces a typed error state
 *      instead of a silent blank.
 *
 * This gate exists because v1.0.0 shipped the simulator inside the shell and
 * v1.0.1 shipped a blank window — both would have been caught here.
 */
export default defineConfig({
  testDir: './e2e/shell',
  timeout: 120_000,
  fullyParallel: false,
  retries: process.env.CI ? 1 : 0,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: 'http://localhost:4174',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    ...devices['Desktop Chrome'],
    viewport: { width: 1280, height: 832 },
  },
  outputDir: './test-results/shell',
  webServer: {
    // Serves the PRODUCTION dist/ (built by `pnpm build` — the same
    // beforeBuildCommand the desktop bundle uses). The suite refuses to run
    // against a stale/mock bundle: the boot specs assert the simulator stub
    // is what's in the bundle.
    // `npx` is on PATH everywhere pnpm's shim isn't (the CI runner invokes
    // this webServer through the OS shell, where the pnpm shim may be absent
    // — v1.1.1 run failed with exit 127 'pnpm: not found').
    command: 'npx vite preview --port 4174 --strictPort',
    url: 'http://localhost:4174',
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});
