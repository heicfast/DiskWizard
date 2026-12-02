/**
 * Connector factory — the ONLY place that decides which backend the UI talks to.
 *
 * Real engine, or nothing — and in SHIPPED builds the real engine at
 * BUILD time:
 *   - Inside the Tauri shell the real Rust engine is UNCONDITIONAL (the
 *     v1.1.0 rule: no override can swap a simulator into the shell).
 *   - A production build (import.meta.env.PROD) selects the real bridge
 *     unconditionally TOO — the shipped decision never depends on WHEN (or
 *     whether) the webview's `__TAURI_INTERNALS__` marker becomes visible.
 *     v1.0.0 consulted that marker at module-evaluation time; on machines
 *     where the webview's init script had not run yet the app silently fell
 *     into the dev simulator (fake disks, fake scan, fake results). v1.0.1
 *     excluded the simulator from the bundle, so the same late marker hit a
 *     throwing stub — a blank window. v1.1.0 replaced the fallback with a
 *     module-load throw, but the late-marker case STILL crashed the module
 *     graph (a blank window, just louder). The build-time rule ends the
 *     class: outside the shell the bridge's typed not-implemented errors
 *     surface in the UI — visible, honest, never simulated.
 *   - The deterministic simulator is reachable ONLY by explicit build-time
 *     opt-in (VITE_CONNECTOR=mock — `build:mock` / vitest / the e2e
 *     preview), never by omission, never silently.
 *   - Dev in a plain browser without an opt-in → the labeled simulator
 *     (dev preview's own backend; the dev panel labels it as SIMULATOR).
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
  // Inside the Tauri shell the real engine is UNCONDITIONAL — no override
  // can swap a simulator in (v1.1.0 rule, kept).
  if (isTauriRuntime()) return 'tauri';
  // Explicit build-time opt-in only (build:mock / vitest / the e2e preview
  // build — all browser contexts, never the shell, never a shipped default).
  if (v === 'mock') return 'mock';
  if (v === 'tauri') return 'tauri';
  // A shipped build talks the real engine, unconditionally. NOT a throw:
  // v1.1.0 hard-stopped here, which reintroduced the v1.0.1 failure mode —
  // when the webview's marker arrives late, a module-load throw is exactly
  // the blank window users reported. With this branch the shipped mode is
  // fixed at BUILD time; if the runtime is somehow missing, the bridge's
  // typed not-implemented errors surface in the UI instead (visible error
  // card — verified by the shell-boot gate in both directions).
  if (import.meta.env.PROD) return 'tauri';
  // Dev in a plain browser: the labeled simulator (the dev panel marks it).
  return 'mock';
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
