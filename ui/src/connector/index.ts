/**
 * Connector factory — the ONLY place that decides which backend the UI talks to.
 *
 * Real first, and in SHIPPED builds real unconditionally:
 *   - Production build (import.meta.env.PROD) → the real engine bridge, no
 *     exceptions. The decision must not depend on WHEN (or whether) the
 *     webview's `__TAURI_INTERNALS__` becomes visible: v1.0.0 consulted the
 *     runtime marker at module-evaluation time, and on machines where the
 *     webview's init script had not run yet the app silently fell into the
 *     dev simulator (fake disks, fake scan, fake results). v1.0.1 excluded
 *     the simulator from the bundle, so the same late marker became a stub
 *     throw — a blank window. A shipped build can no longer reach either
 *     state: the mode is fixed at build time, and if the runtime marker is
 *     somehow missing the typed errors from the real bridge surface instead
 *     of simulated data.
 *   - Dev inside the Tauri shell → real adapter.
 *   - Dev in a plain browser with NO opt-in → the module HARD-THROWS
 *     (v1.1.0 hardening): no silent simulator fallback exists anywhere.
 *     The simulator is reachable only by the explicit build-time opt-in.
 *   - VITE_CONNECTOR=mock → simulator even in a build that includes it
 *     (`build:mock`, the e2e preview build). The release build never sets it.
 *
 * Components and views import from src/queries — never from here directly
 * (enforced by eslint boundaries + scripts/arch-lint.mjs).
 */
import type { MockScenarioId, RecoveryConnector, ScenarioControl } from './contract';
import { MockConnector } from './mock/mock-connector';
import { createTauriConnector } from './tauri/tauri-connector';
import { isTauriRuntime } from '../lib/runtime';

export type ConnectorMode = 'mock' | 'tauri';

export function connectorMode(): ConnectorMode {
  const v = (import.meta.env as { readonly VITE_CONNECTOR?: unknown }).VITE_CONNECTOR;
  // Explicit opt-in only (dev preview / the e2e mock build). A shipped build
  // never sets it; the release env pins nothing.
  if (v === 'mock') return 'mock';
  if (v === 'tauri') return 'tauri';
  // A shipped build talks the real engine, unconditionally — no runtime
  // detection here (the marker's timing is not a contract: v1.0.0's late
  // marker shipped the simulator; v1.0.1's exclusion made it a blank
  // window). If the shell is somehow absent, the real bridge's typed
  // errors surface — never simulated data.
  if (import.meta.env.PROD) return 'tauri';
  // Dev inside the shell: the real adapter.
  if (isTauriRuntime()) return 'tauri';
  // Dev in a plain browser with NO opt-in: the honest hard stop (v1.1.0) —
  // a silent simulator here is the "fake disks / fake scan" failure mode.
  throw new Error(
    'DiskWizard requires the desktop shell: no real engine is available in a plain browser ' +
      '(VITE_CONNECTOR=mock is a build-time opt-in for tests/dev preview only).',
  );
}

/**
 * Build the backend pair once: the connector the UI talks to, plus the
 * concrete simulator instance when the backend IS the simulator (the dev
 * panel's scenario controls need it; the real connector returns null).
 */
function createBackend(): { connector: RecoveryConnector; mock: MockConnector | null } {
  if (connectorMode() === 'tauri') return { connector: createTauriConnector(), mock: null };
  const mock = new MockConnector();
  return { connector: mock, mock };
}

const backend = createBackend();

export const connector: RecoveryConnector = backend.connector;

/**
 * Dev-panel hook: scenario control when the backend is the simulator.
 * Returns null on the real connector (the panel hides these controls).
 */
export function scenarioControl(): ScenarioControl | null {
  const mock = backend.mock;
  if (!mock) return null;
  return {
    setScenario: (scenario: MockScenarioId) => mock.setScenario(scenario),
    getScenario: () => mock.getScenario(),
    setSeed: (seed: number) => mock.setSeed(seed),
    reset: () => mock.reset(),
  };
}
