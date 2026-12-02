import { afterEach, describe, expect, it, vi } from 'vitest';

/**
 * T9 regression: the backend-selection semantics in src/connector/index.ts.
 *
 * Real-first wiring: inside the Tauri shell the UI must ALWAYS talk the real
 * Rust engine — the simulator is only a browser/test backend, or an explicit
 * dev-only override (VITE_CONNECTOR=mock). Before this change the default was
 * the simulator everywhere unless VITE_CONNECTOR=tauri was set at build time —
 * the shipped dev/preview builds faked the engine silently.
 *
 * v1.1.0 hardening: a browser runtime with NO explicit opt-in now THROWS
 * (no silent simulator fallback anywhere); the simulator requires the
 * build-time opt-in (VITE_CONNECTOR=mock) — exactly the production rule.
 */

type WindowWithInternals = { __TAURI_INTERNALS__?: unknown };

async function importMode(): Promise<() => string> {
  vi.resetModules();
  const mod = await import('@/connector');
  return mod.connectorMode;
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
});
