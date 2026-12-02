/**
 * Connector factory — the ONLY place that decides which backend the UI talks to.
 *
 * Real engine, or nothing: inside the Tauri shell the UI ALWAYS talks the real
 * Rust engine. Outside the shell there is NO silent fallback — the real adapter
 * cannot invoke there, and faking an engine with simulated disks/scans/results
 * is exactly what a production product must never do. The deterministic
 * simulator is reachable ONLY by explicit build-time opt-in
 * (VITE_CONNECTOR=mock — `build:mock` / vitest / Playwright builds), never by
 * omission, never at runtime in a shipped build.
 *
 * Components and views import from src/queries — never from here directly
 * (enforced by eslint boundaries + scripts/arch-lint.mjs).
 */

import type { MockScenarioId, RecoveryConnector, ScenarioControl } from './contract';
import { MockConnector } from './mock/mock-connector';
import { createTauriConnector } from './tauri/tauri-connector';
import { isTauriRuntime } from '../lib/runtime';

export type ConnectorMode = 'mock' | 'tauri';

/** True only when the build EXPLICITLY opted into the simulator. */
function simulatorOptedIn(): boolean {
  const v = (import.meta.env as { readonly VITE_CONNECTOR?: unknown }).VITE_CONNECTOR;
  return v === 'mock';
}

export function connectorMode(): ConnectorMode {
  if (isTauriRuntime()) return 'tauri';
  if (simulatorOptedIn()) return 'mock';
  // No shell and no explicit opt-in: the honest hard stop. Returning a
  // simulator here is the "fake disks / fake scan" failure mode — it
  // must never happen silently.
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
