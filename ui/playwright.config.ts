import { defineConfig, devices } from '@playwright/test';

/**
 * UI smoke — runs against the built frontend served by `vite preview`
 * (connector-isolated mock mode; the Tauri shell is exercised by cargo in
 * CI and the release workflow). Windows runner is the primary target.
 */
export default defineConfig({
  testDir: './e2e',
  // The shell-boot specs have their own config (playwright.shell.config.ts):
  // they boot the PRODUCTION bundle on :4174, not this mock-mode server.
  testIgnore: /shell/,
  timeout: 120_000,
  fullyParallel: false,
  retries: process.env.CI ? 1 : 0,
  workers: 1,
  reporter: process.env.CI ? [['html', { open: 'never' }], ['list']] : [['list']],
  use: {
    baseURL: process.env.SMOKE_BASE_URL ?? 'http://localhost:4173',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    video: 'off',
    ...devices['Desktop Chrome'],
    viewport: { width: 1280, height: 832 },
  },
  outputDir: './test-results',
  webServer: process.env.SMOKE_BASE_URL
    ? undefined
    : {
        // The e2e suite drives the labeled dev SIMULATOR (connector-isolated
        // mock mode); the build must explicitly include it (production builds
        // exclude the simulator — vite.config.ts mock-exclusion).
        // build:mock = `vite build --mode mock` (.env.mock) — cross-platform.
        command: 'npx vite build --mode mock && npx vite preview --port 4173 --strictPort',
        url: 'http://localhost:4173',
        reuseExistingServer: !process.env.CI,
        timeout: 60_000,
      },
});
