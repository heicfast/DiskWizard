import { afterEach, describe, expect, it, vi } from 'vitest';

/**
 * T9 regression: the backend-selection semantics in src/connector/index.ts.
 *
 * Real engine inside the Tauri shell — unconditional (the shell never
 * simulates; no override swaps a simulator in). The simulator is reachable
 * ONLY by explicit build-time opt-in (VITE_CONNECTOR=mock).
 *
 * v1.1.1 hardening (both prior failure modes closed): a PRODUCTION build
 * selects the real engine at BUILD time (import.meta.env.PROD) — the
 * shipped decision never consults the runtime marker, whose timing is not
 * a contract. v1.0.0's late marker fell into the simulator (the faked
 * app); v1.1.0's hard-stop throw crashed the module graph (the blank
 * window). Now: outside the shell the bridge's typed not-implemented
 * errors surface in the UI — never a throw at module load, never
 * simulated data. Dev in a browser keeps the labeled simulator.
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

  it('PROD + browser + NO opt-in selects the REAL engine — typed errors surface, never a module-load throw, never the simulator', async () => {
    delete (window as WindowWithInternals).__TAURI_INTERNALS__;
    // Explicitly clear the opt-in (the vitest config sets it globally for
    // the OTHER tests — this one proves the no-opt-in shipped behavior).
    // v1.1.0 THREW here at module load: on a machine where the webview's
    // marker arrives late that throw IS the blank window (the module graph
    // dies before React mounts). The merged rule keeps the guarantee — no
    // silent simulator — without the crash: PROD selects the real bridge
    // and the typed not-implemented error surfaces in the UI instead.
    vi.stubEnv('VITE_CONNECTOR', '');
    const mode = await importMode();
    withProd(true, () => {
      expect(mode()).toBe('tauri');
    });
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
      // Clear the vitest-wide opt-in (vite.config test.env) — this branch is
      // the shipped no-override reality.
      vi.stubEnv('VITE_CONNECTOR', '');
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
