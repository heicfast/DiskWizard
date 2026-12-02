import { afterEach, describe, expect, it, vi } from 'vitest';

/**
 * T9 regression: the backend-selection semantics in src/connector/index.ts.
 *
 * Real-first wiring, fixed at BUILD time for shipped builds: a production
 * build selects the real engine unconditionally (v1.0.0's runtime-marker
 * check ran before the webview's init script on some machines → the
 * simulator faked the whole app; v1.0.1's simulator exclusion turned the
 * same late marker into a blank window). Dev keeps the runtime check:
 * inside the shell the real engine, in a browser the labeled simulator,
 * mock only as an explicit VITE_CONNECTOR opt-in.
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

  it('browser runtime (no __TAURI_INTERNALS__) selects the simulator', async () => {
    delete (window as WindowWithInternals).__TAURI_INTERNALS__;
    const mode = await importMode();
    expect(mode()).toBe('mock');
  });

  it('Tauri runtime selects the REAL engine when no override is set', async () => {
    vi.stubGlobal('__TAURI_INTERNALS__', {});
    const mode = await importMode();
    expect(mode()).toBe('tauri');
  });

  it('Tauri runtime + explicit VITE_CONNECTOR=mock stays on the simulator (dev-only escape hatch)', async () => {
    vi.stubGlobal('__TAURI_INTERNALS__', {});
    vi.stubEnv('VITE_CONNECTOR', 'mock');
    const mode = await importMode();
    expect(mode()).toBe('mock');
  });

  describe('shipped builds — the mode is fixed at build time (v1.0.0/v1.0.1 regression)', () => {
    it('PROD selects the real engine even when the runtime marker is ABSENT (late/missing init script)', async () => {
      delete (window as WindowWithInternals).__TAURI_INTERNALS__;
      const mode = await importMode();
      withProd(true, () => {
        expect(mode()).toBe('tauri');
      });
    });

    it('PROD + explicit VITE_CONNECTOR=mock keeps the simulator (the build:mock opt-in)', async () => {
      vi.stubEnv('VITE_CONNECTOR', 'mock');
      const mode = await importMode();
      withProd(true, () => {
        expect(mode()).toBe('mock');
      });
    });
  });
});
