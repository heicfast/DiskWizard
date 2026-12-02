// The test backend is the simulator BY EXPLICIT OPT-IN (matches the
// production rule: no silent simulator fallback). Set BEFORE any module
// imports so `import.meta.env.VITE_CONNECTOR` bakes it in; the connector
// tests that pin the OTHER semantics clear/override it per-test via
// vi.stubEnv + vi.resetModules.
process.env.VITE_CONNECTOR ??= 'mock';


import '@testing-library/jest-dom/vitest';
import { cleanup } from '@testing-library/react';
import { afterEach, beforeAll, vi } from 'vitest';
import '@/i18n';

beforeAll(() => {
  // jsdom lacks matchMedia; the theme provider needs it.
  Object.defineProperty(window, 'matchMedia', {
    writable: true,
    value: (query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      addListener: vi.fn(),
      removeListener: vi.fn(),
      dispatchEvent: vi.fn(),
    }),
  });
  // performance.now exists in jsdom; keep a deterministic-enough clock for the
  // mock connector (timers are real but short).
});

afterEach(() => {
  cleanup();
});
