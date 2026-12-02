import { afterEach, describe, expect, it, vi } from 'vitest';

/**
 * T9 regression: the backend-selection semantics in src/connector/index.ts.
 *
 * Real-first wiring: inside the Tauri shell the UI must ALWAYS talk the real
 * Rust engine — the simulator is only a browser/test backend, or an explicit
 * dev-only override (VITE_CONNECTOR=mock). Before this change the default was
 * the simulator everywhere unless VITE_CONNECTOR=tauri was set at build time —
 * the shipped dev/preview builds faked the engine silently.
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
});
