/**
 * Build-time simulator exclusion (the shipped-product rule: no test doubles
 * in production builds). Release builds (VITE_CONNECTOR unset or 'tauri')
 * alias the real simulator module to THIS stub, so the 1,700-line
 * deterministic simulator never enters the shipped bundle; dev/test builds
 * (vitest serve, `VITE_CONNECTOR=mock` builds) resolve the real module.
 * The stub is loud, never a silent fake: constructing it is an error.
 */
export class MockConnector {
  constructor() {
    throw new Error(
      'the dev simulator is not part of this build (build with VITE_CONNECTOR=mock to include it)',
    );
  }
}
