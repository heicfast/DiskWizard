/**
 * Connector factory — the ONLY place that decides which backend the UI talks to.
 *
 * Real first: inside the Tauri shell the UI ALWAYS talks the real Rust engine
 * (Tauri runtime ⇒ real adapter, unconditionally). Outside the shell, the real
 * adapter would throw on the first invoke, so the deterministic SIMULATOR is
 * used for browser dev/preview and unit tests — an explicitly labeled
 * simulator, never a silent default that fakes the engine.
 *
 * VITE_CONNECTOR=mock forces the simulator even inside the shell (dev-only
 * escape hatch; the release build never sets it).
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
  // Outside the Tauri shell the real adapter cannot invoke — the simulator
  // is the only runnable backend there (dev preview + tests).
  if (!isTauriRuntime()) return 'mock';
  // Inside the shell: real engine, unless the dev-only mock override is set.
  const v = (import.meta.env as { readonly VITE_CONNECTOR?: unknown }).VITE_CONNECTOR;
  return v === 'mock' ? 'mock' : 'tauri';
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
