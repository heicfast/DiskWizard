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
  // The explicit 'tauri' pin always wins.
  if (v === 'tauri') return 'tauri';
  // A SHIPPED build talks the real engine unconditionally — a build-time
  // decision, no runtime-marker timing involved (v1.0.0's late marker
  // shipped the simulator's fake data; v1.0.1's exclusion turned the same
  // race into a blank window). The ONE exception is `build:mock`
  // (`vite build --mode mock`): the e2e/dev-preview artifact that deliberately
  // includes the simulator. Vite sets MODE='mock' for that build only —
  // distinguishable from every release build (MODE 'production').
  const isMockBuild =
    (import.meta.env as { readonly MODE?: string }).MODE === 'mock';
  if (import.meta.env.PROD && !isMockBuild) return 'tauri';
  // Inside the desktop shell the REAL engine is unconditional — the
  // runtime marker present means the real bridge can invoke.
  if (isTauriRuntime()) return 'tauri';
  // No shell, not shipped: the explicit simulator opt-in is the only
  // remaining legal backend (tests / dev preview).
  if (v === 'mock') return 'mock';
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
