import { afterEach, describe, expect, it, vi } from 'vitest';

/*
 * T9 + v1.1.0 + v1.0.2 connector-selection semantics (merged):
 *
 * 1. PRODUCTION builds decide the backend at BUILD time — the real engine,
 *    unconditionally (no runtime marker race: v1.0.0's late-marker bug
 *    shipped the simulator's fake disks; v1.0.1's exclusion turned the same
 *    race into a blank window).
 * 2. Dev/test keeps the runtime check, with NO silent fallback: outside the
 *    shell without an explicit opt-in the module hard-throws.
 * 3. The simulator is reachable ONLY via explicit VITE_CONNECTOR=mock
 *    (vitest/Playwright/build:mock) — never by omission, never in prod.
 */

type WindowWithInternals = { __TAURI_INTERNALS__?: unknown };

async function importMode(): Promise<() => string> {
  vi.resetModules();
  const mod = await import('@/connector');
  return mod.connectorMode;
}

/** Toggle import.meta.env.PROD for the shipped-build branch (restored after). */
function withProd(prod: boolean, fn: () => void): void {
  const env = import.meta.env as { PROD: boolean };
  const was = env.PROD;
  env.PROD = prod;
  try {
    fn();
  } finally {
    env.PROD = was;
  }
}

describe('connector selection — real engine inside the Tauri shell (T9)', () => {
  afterEach(() => {
    vi.unstubAllEnvs();
    vi.unstubAllGlobals();
    delete (window as WindowWithInternals).__TAURI_INTERNALS__;
  });

  it('browser runtime with NO opt-in THROWS — no silent simulator fallback', async () => {
    delete (window as WindowWithInternals).__TAURI_INTERNALS__;
    // Explicitly clear the opt-in (the vitest config sets it globally for
    // the OTHER tests — this one proves the no-opt-in behavior). The hard
    // stop fires at MODULE LOAD (the factory builds the backend eagerly)
    // — exactly where a silent fallback would have faked the engine.
    vi.stubEnv('VITE_CONNECTOR', '');
    vi.resetModules();
    await expect(import('@/connector')).rejects.toThrow(/requires the desktop shell/);
  });

  it('browser runtime + explicit VITE_CONNECTOR=mock opts into the simulator', async () => {
    delete (window as WindowWithInternals).__TAURI_INTERNALS__;
    vi.stubEnv('VITE_CONNECTOR', 'mock');
    const mode = await importMode();
    expect(mode()).toBe('mock');
  });

  it('Tauri runtime selects the REAL engine when no override is set', async () => {
    vi.stubGlobal('__TAURI_INTERNALS__', {});
    const mode = await importMode();
    expect(mode()).toBe('tauri');
  });

  it('Tauri runtime + VITE_CONNECTOR=mock still selects the REAL engine (the shell never simulates)', async () => {
    vi.stubGlobal('__TAURI_INTERNALS__', {});
    vi.stubEnv('VITE_CONNECTOR', 'mock');
    const mode = await importMode();
    // v1.1.0: inside the Tauri shell the real engine is unconditional —
    // no override can swap in a simulator there (production rule).
    expect(mode()).toBe('tauri');
  });

  describe('shipped builds — the mode is fixed at build time (v1.0.0/v1.0.1 regression)', () => {
    it('PROD selects the real engine even when the runtime marker is ABSENT (late/missing init script)', async () => {
      delete (window as WindowWithInternals).__TAURI_INTERNALS__;
      const mode = await importMode();
      withProd(true, () => {
        expect(mode()).toBe('tauri');
      });
    });

    it('PROD + the build:mock opt-in (MODE=mock) keeps the simulator — the e2e/dev artifact', async () => {
      // `pnpm build:mock` = `vite build --mode mock` → MODE='mock' (loads
      // .env.mock: VITE_CONNECTOR=mock). This is the ONE shipped-ish build
      // that includes the simulator, and it is never a release artifact.
      vi.stubEnv('VITE_CONNECTOR', 'mock');
      vi.stubEnv('MODE', 'mock');
      const mode = await importMode();
      withProd(true, () => {
        expect(mode()).toBe('mock');
      });
    });
  });
});
