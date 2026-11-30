# UI Surface Inventory — Phase 0 (agent A)

Scope: everything a Rust engineer needs to implement the real backend behind the
incoming UI. Two trees were inventoried, read-only:

- **NEW** = `/home/z/my-project/refs/recovery-wizard-ui-new` — "recovery-wizard-ui" v0.3.4 (React 19 + TS + Vite + Tauri 2, clean-room mock-connector UI) that lands in `ui/`.
- **OLD** = `/home/z/my-project/DiskWizard` — the existing repo (older demo UI + mock Rust command shell) that the new UI supersedes.

Citations are `path:line` relative to those two roots (e.g. `NEW/src/connector/contract.ts:42`). No file or type below was invented; anything not confirmed is listed in "Unverified / gaps".

---

## 1. NEW UI inventory (recovery-wizard-ui v0.3.4)

### 1.1 Build / run toolchain

`NEW/package.json` (name `recovery-wizard-ui`, `version 0.3.4`, `private: true`, `type: module`, `packageManager: pnpm@12.15.0`, `engines.node: >=24` — package.json:2-10).

Scripts (package.json:11-30): `dev` (vite), `build` (vite build), `preview`, `typecheck` (`tsc --noEmit`), `lint` (`eslint .`), `format` / `format:check` (prettier), `test` / `test:watch` / `test:coverage` (vitest), `e2e` (`playwright test`), `tauri`, `icons` (`tauri icon src-tauri/app-icon.png`), `arch:lint` (`node scripts/arch-lint.mjs`), `knip`, `jscpd` (`jscpd src --min-tokens 70 …`), `bundle:check`, `visual:compare`.

Exact pinned versions (all exact, no `^`, package.json:31-89):
- Runtime: `react` / `react-dom` **19.3.1**, `react-router` **7.18.4**, `@tanstack/react-query` **5.104.5**, `@tanstack/react-virtual` **3.14.22**, `zustand` **5.0.16**, `i18next` **26.5.6**, `react-i18next` **17.1.4**, `sonner` **2.0.8**, `lucide-react` **1.61.0**, `class-variance-authority` 0.7.1, `clsx` 2.1.1, `tailwind-merge` 3.7.0, 11 × `@radix-ui/react-*` primitives 1.2–2.4, `@tauri-apps/api` **2.12.4**.
- Dev: `vite` **8.3.5** (lockfile NEW/pnpm-lock.yaml:371 `specifier: 8.3.5`), `typescript` **5.9.3**, `vitest` **4.1.12** + `@vitest/coverage-v8` 4.1.12, `@playwright/test` **1.64.1** (lockfile NEW/pnpm-lock.yaml:293-294), `@tauri-apps/cli` **2.12.4**, `eslint` **10.13.0** + `typescript-eslint` 8.72.0 + `eslint-plugin-react-hooks` 7.1.1 + `eslint-plugin-import-x` 4.17.1, `prettier` **3.9.10**, `tailwindcss` **4.3.3** + `@tailwindcss/vite` 4.3.3 + `tw-animate-css` 1.4.0, `knip` **6.42.1**, `jscpd` **5.4.2**, `@ast-grep/cli` **0.51.0**, `oxc-transform-react` **0.155.0**, `babel-plugin-react-compiler` 1.0.0, `@vitejs/plugin-react` 6.1.2, `jsdom` 30.1.3, `@testing-library/react` 16.3.3, `@testing-library/jest-dom` 7.0.1, `esbuild` 0.28.2, `@types/react` 19.3.0.

`NEW/pnpm-workspace.yaml` is **not** a multi-package workspace — it has no `packages:` field; it only holds `allowBuilds` (esbuild, @tauri-apps/cli, @ast-grep/cli, unrs-resolver) and `minimumReleaseAgeExclude: [react-i18next@17.1.4]`. It is a single-package repo using pnpm 10/12 config syntax.

Vite (`NEW/vite.config.ts`): plugins `@vitejs/plugin-react` with `compiler: true` (React Compiler via the oxc Rust port — vite.config.ts:12) + `@tailwindcss/vite`; dev server port **1420** (3000 if `DISABLE_HMR=true`, or `$PORT`), `strictPort: true`, watch ignores `**/src-tauri/**`; alias `@` → `./src`; build target `chrome110`, manual chunks `vendor-i18n` / `vendor-query` / `vendor-react` (vite.config.ts:45-52). Vitest config lives in the same file (vite.config.ts:53-84): jsdom, `setupFiles: ['./tests/setup.ts']`, `include: ['tests/**/*.test.{ts,tsx}']`, coverage thresholds lines/functions/statements **70**, branches **60**.

TypeScript (`NEW/tsconfig.json`): `strict`, `ES2022`, `moduleResolution: bundler`, `verbatimModuleSyntax`, `noUnusedLocals/Parameters`, `isolatedModules`, `jsx: react-jsx`, `paths: {"@/*": ["./src/*"]}`, `include: ["src","tests","e2e","vite.config.ts","playwright.config.ts","scripts"]`, `types: ["vite/client"]`.

Playwright e2e (`NEW/playwright.config.ts`): `testDir: './e2e'`, timeout 120 s, `workers: 1`, `fullyParallel: false`, Desktop Chrome, viewport 1280×832, `baseURL` default `http://localhost:4173`, and a `webServer` that runs `pnpm preview --port 4173 --strictPort` against the built `dist/` (playwright.config.ts:33-40) — i.e. e2e runs in **pure browser mode against the mock connector**, never the Tauri shell.

Lint/knip (`NEW/eslint.config.js`, `NEW/knip.json`): eslint uses `typescript-eslint recommendedTypeChecked` + `react-hooks` + `import-x`; architecture boundaries enforced three ways (see §1.2). knip entry `tests/**/*.test.{ts,tsx}`, project `src/**`, `tests/**`, `e2e/**`, `scripts/**/*.mjs`, all issue classes enabled (knip.json:1-20).

Quality scripts in `NEW/scripts/`: `arch-lint.mjs` (rules A1–A6, see §1.2), `i18n-sweep.mjs` (unused/missing i18n key report), `bundle-check.mjs` (gzip budgets `BUDGET_MAIN_KB` 200 / `BUDGET_TOTAL_KB` 500, enforced in CI), `visual-compare.mjs` (checks e2e PNG dimensions against `docs/visual-spec.md`).

### 1.2 Architecture layers and boundary enforcement

Layering (NEW/README.md:22-46, NEW/docs/CONNECTOR-CONTRACT.md): `components/ui` (primitives) ← `features/*` (screens) ← `queries/*` (React Query + external-store hooks) ← `connector` (mock | tauri). **Only `src/queries/**` and `src/connector/**` may import the connector factory; only `src/connector/**` may contain `invoke(`.** Enforced by:

- eslint `import-x/no-restricted-paths` (NEW/eslint.config.js:65-100): feature folders may not import each other (with two documented exceptions); `components` may not import `features`.
- ast-grep rules run in CI (NEW/rules/no-raw-invoke.yml: raw `invoke($$$)` outside `src/connector/**` is an error; NEW/rules/no-connector-import-outside-queries.yml: `import … from '@/connector'` outside queries/connector is an error; CI invocation at NEW/.github/workflows/ci.yml:40-51).
- `scripts/arch-lint.mjs` rules A1–A6 (NEW/scripts/arch-lint.mjs:5-24): A1 connector import boundary, **A2 no `invoke(` outside `src/connector/**`**, A3 components↛features, A4 app↛features (except shell/router), A5 feature isolation (exceptions: scan-progress→results-explorer, results-explorer→preview), A6 no `any` in connector contract exports.

Type-only imports of `@/connector/contract` are legal everywhere — the contract is the shared vocabulary (arch-lint.mjs:7-10).

### 1.3 Routes / screens / feature modules

Router: React Router v7 `createHashRouter` (hash history — identical in WebView2 and browser; NEW/src/app/router.tsx:15-18). Routes (NEW/src/app/router.tsx:30-42), all under an `ErrorBoundary`-wrapped `WizardShell` (router.tsx:26-29):

| Route | Module | Purpose |
| --- | --- | --- |
| `/` | `features/device-selection/home-page.tsx` (669 lines) | Landing "choose where to look": device cards (internal/external/SD/lost partition), Recycle Bin / Desktop virtual quick targets, "Select Folder" path-scope picker, resume last session, starts scan directly. |
| `/sd-card` | `features/device-selection/sd-card-page.tsx` | SD/MMC card recovery surface with SDR/SSR/DVR feature cards and "Search for Lost Data" CTA (sd-card-page.tsx:16-27). |
| `/tools`, `/health` | `features/health/health-page.tsx` | SMART disk-health table per physical device (temperature, power-on hours, wear, TRIM, SMART attributes). |
| `/backup` | `features/backup/backup-page.tsx` | "Scan Snapshot" page — saved `.rsf`-style session list, load/resume a session (backup-page.tsx:9-13). |
| `/scan/:deviceId/live` | `features/scan-progress/scan-progress-page.tsx` | Live scan HUD: progress gauge, stage/status line, "Searching: …" ticker, pause/resume/stop-confirm, disconnect prompt. |
| `/results/:scanId` | `features/results-explorer/results-route.tsx` → `results-explorer.tsx` (629 lines) | 3-pane explorer: tree (path/type/raw), virtualized file list (200/page), preview pane; filter bar; selection (ids or filter-all); save session; recover hand-off. Partial-results banner for stopped scans (results-route.tsx:45, 79). |
| `/recover/:scanId` | `features/recovery-queue/recovery-page.tsx` (843 lines) | Destination dialog (mount points, picker, validation incl. hard overlap refusal), recovery options (collision policy etc.), job progress, item list, final report. |
| `/repair` | `features/repair/repair-page.tsx` | Transactional volume repair: dry-run findings, apply with typed `REPAIR` consent, undo log, rollback. |
| `/lost-partition` | `features/lost-partition/lost-partition-page.tsx` | Lost-partition rescue entry: pick disk + candidate partition, deep-search launch. |
| `/settings` | `features/settings-about/settings-page.tsx` (+ `about-dialog.tsx`, `activation-dialog.tsx`) | Theme (light/dark/high-contrast/tide/ember/blossom), locale, density; About (connector/engine/driver facts — all connector-sourced); license activation dialog (visual only — no licensing command in the contract). |
| `*` | `features/results-explorer/page-fallback.tsx` | Empty-state fallback when a results/scan route is hit without a live or loaded session. |

Non-routed modules: `features/preview/preview-pane.tsx` (right-hand pane inside the explorer; renders the 6-kind `PreviewPayload` union), `features/dev-panel/dev-panel.tsx` (DEV-only scenario/seed/language/density controls, mounted only when `import.meta.env.DEV`, dev-panel.tsx:11-13).

Support layers: `src/app/` (`shell.tsx` sidebar+title bar+router outlet, `theme.tsx`, `providers.tsx`, `error-boundary.tsx`), `src/hooks/use-physical-devices.ts` (device picker minus virtual targets), `src/lib/` (`format.ts`, `hex-format.ts`, `logger.ts` — the only sanctioned console surface, `runtime.ts` — `isTauriRuntime()` via `window.__TAURI_INTERNALS__`), `src/components/ui/` (24 primitives incl. `results-tree.tsx`, `virtual-file-list.tsx`, `window-controls.tsx`), `src/theme/adopted/` + `src/styles/` (design tokens), `src/assets/interim/chrome/` (light/dark window-chrome SVGs).

### 1.4 THE CONNECTOR CONTRACT (the IPC surface a Rust backend must implement)

Single source of truth: `NEW/src/connector/contract.ts` (663 lines). Human companion: `NEW/docs/CONNECTOR-CONTRACT.md`. The UI talks **only** to this interface via `src/queries`; "swapping the simulator for a real IPC bridge must require zero changes above this layer" (contract.ts:1-13).

#### 1.4.1 Module shape and mock toggle

The connector is a **swap-in interface object** with nine domain namespaces (`RecoveryConnector`, contract.ts:631-641). The factory `NEW/src/connector/index.ts` decides the backend:

```ts
export type ConnectorMode = 'mock' | 'tauri';

export function connectorMode(): ConnectorMode {
  const v = (import.meta.env as { readonly VITE_CONNECTOR?: unknown }).VITE_CONNECTOR;
  return v === 'tauri' ? 'tauri' : 'mock';
}
```
(NEW/src/connector/index.ts:15-20)

- Toggle mechanism: **build-time env var `VITE_CONNECTOR`**, read via `import.meta.env` and baked by Vite. `mock` is the default; `tauri` selects the real adapter (index.ts:22-31). CI builds set it explicitly (`VITE_CONNECTOR: mock` in NEW/.github/workflows/ui-smoke.yml and release.yml:46-48).
- `VITE_CONNECTOR=tauri` today returns `createTauriConnector()` — a **Proxy stub that throws `not-implemented` on every method** with a pointer to the contract, so a misconfigured build fails loudly (NEW/src/connector/tauri/tauri-connector.ts:13-35; message in NEW/src/connector/tauri/not-implemented.ts:1-9). **This file is where the Rust engineer wires `invoke()`.**
- Mock-only scenario control (`ScenarioControl`): `setScenario / getScenario / setSeed / reset` (contract.ts:643-649), returned by `scenarioControl()` as `null` when the real connector is active; the dev panel hides the controls accordingly (index.ts:41-50, queries/dev.ts:24-32).

#### 1.4.2 The interface, verbatim

The binding type (contract.ts:631-641):

```ts
export interface RecoveryConnector {
  readonly devices: DevicesDomain;
  readonly scan: ScanDomain;
  readonly results: ResultsDomain;
  readonly preview: PreviewDomain;
  readonly sessions: SessionsDomain;
  readonly recovery: RecoveryDomain;
  readonly health: HealthDomain;
  readonly repair: RepairDomain;
  readonly system: SystemDomain;
}
```

Shared primitives and error model (contract.ts:19-80):

```ts
/** ISO-8601 timestamp string. */
export type Iso8601 = string;

export type FileCategoryId =
  'graphics' | 'video' | 'audio' | 'document' | 'email' | 'archive' | 'bookmarks' | 'other';

/** Recovery-condition grades come from the connector; the UI never re-grades. */
export type ConfidenceGrade = 'excellent' | 'good' | 'fair' | 'poor' | 'unknown';

export type DeviceKind = 'internal' | 'usb' | 'sd' | 'optical' | 'virtual';
export type VolumeFs =
  | 'ntfs' | 'fat32' | 'exfat' | 'ext4' | 'btrfs' | 'refs' | 'hfsplus' | 'zfs' | 'raw' | 'unknown';

export type DeviceStatus = 'ok' | 'permission-denied' | 'disconnected' | 'locked';

export interface Capacity {
  readonly totalBytes: number;
  readonly usedBytes: number;
  readonly freeBytes: number;
}

export interface ConnectorError extends Error {
  readonly code: ConnectorErrorCode;
  /** i18n key suffix under `errors.` or `preview.reason.` for preview failures. */
  readonly reasonKey?: string;
  readonly detail?: Record<string, unknown>;
}

export type ConnectorErrorCode =
  | 'device-gone' | 'device-permission' | 'scan-not-found' | 'scan-not-paused'
  | 'scan-not-running' | 'scan-scope-invalid' | 'session-corrupt' | 'session-not-found'
  | 'destination-overlap' | 'destination-invalid' | 'destination-unwritable' | 'out-of-space'
  | 'preview-unsupported' | 'preview-too-large' | 'preview-damaged' | 'preview-encrypted'
  | 'preview-timeout' | 'preview-missing-data' | 'recovery-item-failed'
  | 'repair-consent-required' | 'repair-failed' | 'health-unavailable'
  | 'not-implemented' | 'unknown';
```

Devices (contract.ts:86-137):

```ts
export interface Device {
  readonly id: string;
  readonly kind: DeviceKind;
  /** e.g. "NVMe SSD" or "USB Mass Storage". */
  readonly model: string;
  /** Friendly label, e.g. "Local Disk (C:)". */
  readonly label: string;
  readonly serial: string;
  readonly capacity: Capacity;
  readonly status: DeviceStatus;
  readonly isSourceOfActiveScan?: boolean;
  readonly volumes: Volume[];
  /** Whole-disk entry point exists (deep search on raw device). */
  readonly canScanWholeDisk: boolean;
}

export interface Volume {
  readonly id: string;
  readonly deviceId: string;
  readonly label: string;
  readonly letter: string | null;
  readonly fs: VolumeFs;
  readonly capacity: Capacity;
  readonly status: DeviceStatus;
  /** Candidate lost partition found on this device (deep-search entry point). */
  readonly lostPartition?: LostPartitionHint;
  /** Quick search availability — when false the UI must offer deep only. */
  readonly quickScanAvailable: boolean;
  /** Optional connector-exposed sector size override for advanced settings. */
  readonly sectorSize?: number;
  /** Whether BitLocker encryption is enabled on this volume ('unlocked' | 'locked' | boolean). */
  readonly bitlocker?: boolean | 'unlocked' | 'locked';
}

export interface LostPartitionHint {
  readonly id: string;
  readonly startByte: number;
  readonly sizeBytes: number;
  readonly probableFs: VolumeFs;
  readonly note?: string;
}

export interface DevicesDomain {
  listDevices(): Promise<Device[]>;
  /**
   * Device info for a scan target. `deviceId` may be a device id or a volume
   * id — the connector resolves a volume to its owning device (matching
   * startScan's target semantics).
   */
  getDeviceInfo(deviceId: string): Promise<Device>;
  refreshDevices(): Promise<Device[]>;
}
```

Scan (contract.ts:143-223) — note the single automatic stage chain and the subscription shape:

```ts
export type ScanStatus =
  | 'idle' | 'starting' | 'running' | 'paused' | 'pausing' | 'resuming' | 'stopping'
  | 'completed' | 'cancelled' | 'failed';

export type ScanStage =
  'volume-analysis' | 'quick-index' | 'deep-walk' | 'carve' | 'tree-build' | 'done';

/** Which reference-visible phase a stage belongs to (status-line labels). */
export type ScanPhase = 'quick' | 'advanced' | 'organizing';

export function scanPhaseOf(stage: ScanStage): ScanPhase {
  if (stage === 'quick-index' || stage === 'volume-analysis') return 'quick';
  if (stage === 'deep-walk' || stage === 'carve') return 'advanced';
  return 'organizing';
}

export interface ScanParams {
  readonly targetId: string;
  /** Optional folder restriction ("Specify a location" -> Select Folder).
   * Null/omitted = whole volume. The scan ALWAYS runs quick -> advanced
   * automatically (ADR-008): the reference exposes no mode selection. */
  readonly pathScope?: string | null;
}

export interface ScanProgressEvent {
  readonly scanId: string;
  readonly status: ScanStatus;
  readonly stage: ScanStage;
  /** 0..1 within the current stage. */
  readonly stageProgress: number;
  /** 0..1 weighted across stages; monotonic — never regresses. */
  readonly overallProgress: number;
  readonly bytesScanned: number;
  readonly bytesTotal: number;
  readonly filesFound: number;
  readonly dataFoundBytes: number;
  readonly errors: number;
  readonly badSectorMap: readonly BadSectorRange[];
  readonly etaSeconds: number | null;
  readonly throughputBytesPerSecond: number;
  /** True when results so far are safe to recover while the scan runs. */
  readonly recoverableDuringScan: boolean;
  readonly deviceConnected: boolean;
  /** The item currently being examined — the live "Searching: ..." ticker. */
  readonly currentPath: string | null;
}

export interface BadSectorRange {
  readonly startByte: number;
  readonly sizeBytes: number;
}

export interface ScanState {
  readonly scanId: string;
  readonly params: ScanParams;
  readonly target: Device | Volume;
  readonly status: ScanStatus;
  readonly startedAt: Iso8601;
  readonly completedAt: Iso8601 | null;
  readonly progress: ScanProgressEvent;
  /** Present on failed scans. */
  readonly failure?: { code: ConnectorErrorCode; reasonKey?: string };
}

export interface ScanDomain {
  startScan(params: ScanParams): Promise<{ scanId: string }>;
  pauseScan(scanId: string): Promise<void>;
  resumeScan(scanId: string): Promise<void>;
  cancelScan(scanId: string): Promise<void>;
  getScanState(scanId: string): Promise<ScanState>;
  /** Subscribe to progress events; returns an unsubscribe function. */
  onScanProgress(scanId: string, cb: (event: ScanProgressEvent) => void): () => void;
}
```

Results (contract.ts:229-322) — filters/sort/pagination are pushed server-side:

```ts
export type ResultNodeKind = 'file' | 'directory' | 'group';
export type ResultOrigin = 'existing' | 'deleted' | 'raw' | 'lost-path' | 'unsaved';

export interface ResultNode {
  readonly id: string;
  readonly scanId: string;
  readonly kind: ResultNodeKind;
  readonly name: string;
  readonly path: string | null;
  readonly sizeBytes: number;
  readonly modifiedAt: Iso8601 | null;
  readonly extension: string | null;
  readonly category: FileCategoryId | null;
  readonly confidence: ConfidenceGrade;
  readonly origin: ResultOrigin;
  readonly childCount: number | null;
  readonly thumbnailAvailable: boolean;
  readonly parentId: string | null;
  readonly attributes?: Readonly<Record<string, string>>;
}

export type ResultTreeMode = 'path' | 'type' | 'raw';

export interface TreeNode {
  readonly id: string;
  readonly parentId: string | null;
  readonly label: string;
  readonly icon: 'directory' | 'category' | 'group' | 'device';
  readonly childCount: number;
  readonly fileCount: number;
  readonly sizeBytes: number;
  readonly origin: ResultOrigin;
  readonly special?: 'deleted' | 'lost-path' | 'raw-found' | 'unsaved' | 'existing';
}

export interface TreePage {
  readonly nodes: readonly TreeNode[];
  readonly parentHasMore: boolean;
}

export type SortField = 'name' | 'modified' | 'type' | 'size' | 'confidence';
export type SortDirection = 'asc' | 'desc';

export interface ResultsFilter {
  readonly nodeId: string | null;
  readonly treeMode: ResultTreeMode;
  readonly search: string | null;
  readonly categories: readonly FileCategoryId[] | null;
  readonly dateFrom: Iso8601 | null;
  readonly dateTo: Iso8601 | null;
  readonly sizeMinBytes: number | null;
  readonly sizeMaxBytes: number | null;
  readonly extensions: readonly string[] | null;
  readonly origins: readonly ResultOrigin[] | null;
  /** True = drop zero-byte files ("Hide 0 KB files" toggle). */
  readonly hideEmptyFiles: boolean;
}

export interface ResultsPage {
  readonly nodes: readonly ResultNode[];
  readonly total: number;
  readonly totalBytes: number;
  readonly offset: number;
  readonly pageSize: number;
  /** Wall-time the connector took to resolve this page (perf grid #36). */
  readonly elapsedMs: number;
}

export interface NodeDetail {
  readonly node: ResultNode;
  readonly fullPhysicalPath: string | null;
  readonly createdAt: Iso8601 | null;
  readonly accessedAt: Iso8601 | null;
  readonly confidenceReason: string | null;
  readonly badSectorsOverlap: boolean;
  readonly clusterCount: number | null;
}

export interface ResultsDomain {
  getResultTree(
    scanId: string,
    parentId: string | null,
    mode: ResultTreeMode,
  ): Promise<TreePage>;
  queryResults(
    scanId: string,
    filter: ResultsFilter,
    sort: { field: SortField; direction: SortDirection },
    page: { offset: number; limit: number },
  ): Promise<ResultsPage>;
  getNodeDetail(scanId: string, nodeId: string): Promise<NodeDetail>;
  countResults(scanId: string, filter: ResultsFilter): Promise<number>;
}
```

Preview (contract.ts:328-377) — the connector infers the kind; payloads are bounded:

```ts
export type PreviewPayload =
  | { readonly kind: 'image'; readonly dataUrl: string; readonly width: number; readonly height: number; readonly bounded: boolean; }
  | { readonly kind: 'hex'; readonly bytes: Uint8Array; readonly totalSize: number; readonly baseOffset: number; }
  | { readonly kind: 'text'; readonly text: string; readonly encoding: string; readonly totalSize: number; readonly truncated: boolean; }
  | { readonly kind: 'pdf'; readonly pages: readonly { readonly dataUrl: string; readonly width: number; readonly height: number; }[]; readonly pageCount: number; }
  | { readonly kind: 'av'; readonly metadata: Readonly<Record<string, string>>; readonly thumbnailDataUrl: string | null; readonly durationSeconds: number | null; }
  | { readonly kind: 'office'; readonly metadata: Readonly<Record<string, string>>; readonly extractedText: string | null; readonly truncated: boolean; };

export interface PreviewDomain {
  /** The connector decides the preview kind from its own file knowledge;
   * the UI never classifies extensions (engine knowledge stays behind the
   * connector boundary). */
  requestPreview(scanId: string, nodeId: string): Promise<PreviewPayload>;
  getThumbnail(scanId: string, nodeId: string): Promise<{ dataUrl: string } | null>;
}
```

Sessions (contract.ts:383-398):

```ts
export interface SessionMeta {
  readonly id: string;
  readonly fileName: string;
  readonly savedAt: Iso8601;
  readonly targetLabel: string;
  readonly filesFound: number;
  readonly dataFoundBytes: number;
  readonly completed: boolean;
}

export interface SessionsDomain {
  saveSession(scanId: string, path: string | null): Promise<SessionMeta>;
  listSessions(): Promise<SessionMeta[]>;
  loadSession(path: string): Promise<{ scanId: string }>;
  getSessionMeta(path: string): Promise<SessionMeta>;
}
```

Recovery (contract.ts:404-489) — selection can be an explicit node list or "everything matching a filter" (Recover All):

```ts
export type CollisionPolicy = 'rename' | 'overwrite' | 'skip';

export interface RecoveryOptions {
  readonly collision: CollisionPolicy;
  readonly rebuildFolders: boolean;
  readonly keepEmptyFolders: boolean;
  readonly fileRepair: boolean;
  readonly verifyOnWrite: boolean;
}

export interface RecoveryJob {
  readonly jobId: string;
  readonly scanId: string;
  readonly nodeIds: readonly string[];
  readonly destination: string;
  readonly options: RecoveryOptions;
  readonly status: RecoveryJobStatus;
}

export type RecoveryJobStatus =
  'validating' | 'running' | 'completed' | 'completed-partial' | 'cancelled' | 'failed';

export interface RecoveryItem {
  readonly nodeId: string;
  readonly name: string;
  readonly sizeBytes: number;
  readonly state: 'pending' | 'running' | 'done' | 'failed' | 'skipped' | 'verifying';
  readonly error?: { code: ConnectorErrorCode; reasonKey?: string };
  readonly savedAs?: string;
}

export interface RecoveryProgressEvent {
  readonly jobId: string;
  readonly status: RecoveryJobStatus;
  readonly overallProgress: number;
  readonly currentFile: string | null;
  readonly currentFileProgress: number;
  readonly completedCount: number;
  readonly failedCount: number;
  readonly skippedCount: number;
  readonly totalCount: number;
  readonly throughputBytesPerSecond: number;
  readonly verifying: boolean;
  readonly etaSeconds: number | null;
}

export interface RecoveryReport {
  readonly jobId: string;
  readonly status: RecoveryJobStatus;
  readonly startedAt: Iso8601;
  readonly finishedAt: Iso8601 | null;
  readonly succeeded: readonly RecoveryItem[];
  readonly failed: readonly RecoveryItem[];
  readonly skipped: readonly RecoveryItem[];
  readonly totalBytesWritten: number;
  readonly verified: boolean;
  /** Exact number of items the job processed (succeeded+failed+skipped),
   *  independent of the bounded per-item lists. */
  readonly processedTotal: number;
  /** True when the item lists were capped (recover-all at scale); counts
   *  remain exact — only the per-item arrays are bounded. */
  readonly truncatedItemLists: boolean;
}

/** What to recover: an explicit node list, or everything matching a filter
 *  (the reference's Recover All — the export loop iterates the whole set). */
export type RecoverySelection =
  | { readonly kind: 'nodes'; readonly nodeIds: readonly string[] }
  | { readonly kind: 'all'; readonly filter: ResultsFilter };

export interface RecoveryDomain {
  startRecovery(
    scanId: string,
    selection: RecoverySelection,
    destination: string,
    options: RecoveryOptions,
  ): Promise<{ jobId: string }>;
  cancelRecovery(jobId: string): Promise<void>;
  getRecoveryState(jobId: string): Promise<RecoveryJob>;
  getRecoveryItems(
    jobId: string,
    page: { offset: number; limit: number },
  ): Promise<readonly RecoveryItem[]>;
  onRecoveryProgress(jobId: string, cb: (event: RecoveryProgressEvent) => void): () => void;
  getRecoveryReport(jobId: string): Promise<RecoveryReport>;
}
```

Health (contract.ts:495-522):

```ts
export type HealthStatus = 'good' | 'caution' | 'bad';

export interface SmartAttribute {
  readonly id: number;
  readonly name: string;
  readonly current: number | null;
  readonly worst: number | null;
  readonly threshold: number | null;
  readonly raw: number;
  readonly status: 'ok' | 'failing' | 'unknown';
}

export interface DiskHealth {
  readonly deviceId: string;
  readonly status: HealthStatus;
  readonly temperatureC: number | null;
  readonly powerOnHours: number | null;
  readonly diskClass: 'ssd' | 'hdd' | 'unknown';
  readonly wearPercent: number | null;
  readonly trimEnabled: boolean | null;
  readonly reallocatedSectors: number | null;
  readonly pendingSectors: number | null;
  readonly attributes: readonly SmartAttribute[];
}

export interface HealthDomain {
  getHealth(deviceId: string): Promise<DiskHealth>;
}
```

Repair (contract.ts:528-567) — transactional, undoable, consent-gated:

```ts
export type RepairFindingKind =
  | 'boot-sector-mismatch' | 'backup-dbr-stale' | 'fat-table-damaged' | 'mft-record-error'
  | 'sectors-per-cluster-corrupt' | 'checksum-mismatch';

export interface RepairFinding {
  readonly id: string;
  readonly kind: RepairFindingKind;
  readonly where: string;
  readonly descriptionKey: string;
  readonly fixable: boolean;
  readonly severity: 'info' | 'warning' | 'critical';
}

export interface RepairDryRun {
  readonly deviceId: string;
  readonly findings: readonly RepairFinding[];
  readonly canApply: boolean;
}

export interface RepairUndoEntry {
  readonly index: number;
  readonly action: string;
  readonly where: string;
  readonly at: Iso8601;
  readonly snapshotBytes: number;
}

export interface RepairDomain {
  dryRunRepair(deviceId: string): Promise<RepairDryRun>;
  applyRepair(deviceId: string, options: { consentToken: string }): Promise<{ applied: number }>;
  getUndoLog(deviceId: string): Promise<readonly RepairUndoEntry[]>;
  undoRepairs(deviceId: string): Promise<{ rolledBack: number }>;
}
```

System (contract.ts:573-625):

```ts
export interface DriverStatus {
  readonly installed: boolean;
  readonly version: string | null;
  readonly running: boolean;
  readonly note?: string;
}

export interface AppInfo {
  readonly name: string;
  readonly version: string;
  readonly connectorMode: 'mock' | 'tauri';
  readonly engineVersion: string | null;
  readonly platform: string;
}

export interface MountPoint {
  readonly id: string;
  readonly label: string;
  readonly path: string;
  readonly freeBytes: number;
  readonly totalBytes: number;
}

export interface DestinationValidation {
  readonly allowed: boolean;
  readonly reason?: 'overlap' | 'unwritable' | 'invalid' | 'out-of-space';
  readonly reasonKey?: string;
  readonly freeBytes: number | null;
  readonly neededBytes: number | null;
}

export interface SystemDomain {
  getDriverStatus(): Promise<DriverStatus>;
  getAppInfo(): Promise<AppInfo>;
  validateDestination(
    path: string,
    sourceDeviceId: string,
    neededBytes: number,
  ): Promise<DestinationValidation>;
  /**
   * Native folder picker; mock returns from a canned set in dev/browser mode.
   * The optional hint roots the dialog at a volume (scan-scope picking on the
   * scanned device) or asks it to avoid a device (destination picking must
   * not suggest the recovery source); the connector still owns validation of
   * the result.
   */
  pickDirectory(hint?: {
    readonly volumeId?: string | null;
    readonly excludeDeviceId?: string | null;
  }): Promise<string | null>;
  listMountPoints(): Promise<readonly MountPoint[]>;
  openPath(path: string): Promise<void>;
}
```

Mock scenario ids (also part of the contract file, contract.ts:651-662): `standard`, `large-ntfs`, `sd-card`, `btrfs-disk`, `lost-partition`, `permission-denied`, `disconnect-mid-scan`, `bad-sectors`, `failing-disk`, `out-of-space`, `corrupt-session`.

Complete operation count: **35 methods** — devices 3 (`listDevices`, `getDeviceInfo`, `refreshDevices`), scan 6 (`startScan`, `pauseScan`, `resumeScan`, `cancelScan`, `getScanState`, `onScanProgress`), results 4 (`getResultTree`, `queryResults`, `getNodeDetail`, `countResults`), preview 2 (`requestPreview`, `getThumbnail`), sessions 4 (`saveSession`, `listSessions`, `loadSession`, `getSessionMeta`), recovery 6 (`startRecovery`, `cancelRecovery`, `getRecoveryState`, `getRecoveryItems`, `onRecoveryProgress`, `getRecoveryReport`), health 1 (`getHealth`), repair 4 (`dryRunRepair`, `applyRepair`, `getUndoLog`, `undoRepairs`), system 6 (`getDriverStatus`, `getAppInfo`, `validateDestination`, `pickDirectory`, `listMountPoints`, `openPath`) — plus mock-only `ScenarioControl` (4 methods).

#### 1.4.3 Streaming / progress / subscribe API shape

Both event surfaces are **callback + unsubscribe-function** subscriptions (NOT observables, NOT Tauri events):

```ts
onScanProgress(scanId: string, cb: (event: ScanProgressEvent) => void): () => void;      // contract.ts:222
onRecoveryProgress(jobId: string, cb: (event: RecoveryProgressEvent) => void): () => void; // contract.ts:487
```

Consumption pattern (NEW/src/queries/scan.ts:21-83 and NEW/src/queries/recovery.ts:19-59): one external store per id; the callback sets a snapshot, drives React Query invalidations on status change (and on 10%-progress buckets for scan tree/results/count — scan.ts:36-55), and `useSyncExternalStore` re-renders. The store is primed by a one-shot `getScanState` fetch (scan.ts:59-67) and the subscription is torn down when the last listener unsubscribes (scan.ts:70-79). As a fallback, `useScanState` also polls `getScanState` at **500 ms** while status is `running`/`starting` (scan.ts:104-107).

The real bridge is expected to back these subscriptions with Tauri `emit`/`listen` ("Map engine progress callbacks to the two event subscriptions (Tauri emit/listen)", NEW/docs/CONNECTOR-CONTRACT.md:94-96). The mock implements them as 150 ms polling intervals over in-memory state (mock-connector.ts:453-460, 1052-1062).

#### 1.4.4 Contract semantics the backend must honor (from docs/CONNECTOR-CONTRACT.md)

- UI renders/requests; connector provides and grades — confidence, health status, error reasons, and destination validation are backend decisions (docs/CONNECTOR-CONTRACT.md:8-12).
- Errors carry machine codes + i18n `reasonKey`; the UI never string-matches message text (contract.ts:49-54).
- `overallProgress` is weighted-monotonic and must never regress; `stageProgress` may reset between stages; live counters must reach 100% of the volume/scope total at completion (docs/CONNECTOR-CONTRACT.md:40-45; enforced in the mock at mock-connector.ts:523-547).
- Scan stages: quick-index pass is skipped when `quickScanAvailable: false` — the active-stage weights renormalize (mock-connector.ts:363-366, 523-530).
- `ScanParams.pathScope`: volume-root-relative (or absolute with drive-letter prefix, which the connector strips — node-space.ts:97-110); unresolvable folder = hard `scan-scope-invalid` error (mock-connector.ts:368-381).
- Path-mode tree partitions files into three disjoint top-level branches: `root` (existing + normal deleted with intact paths), `lost-paths` (`origin === 'lost-path'`), `raw-all` (`origin === 'raw'`, `path: null`) (node-space.ts:296-300; docs/CONNECTOR-CONTRACT.md:79-83).
- Zero-byte files are always graded `confidence: 'poor'` (node-space.ts:255-258, 277-279).
- Destination overlap refusal is hard: the UI cannot proceed when `allowed === false` with reason `overlap` (docs/CONNECTOR-CONTRACT.md:68-70; mock at mock-connector.ts:1489-1504).
- `.rsf`-style sessions: save serializes found-file tree + metadata; load returns a resumable `scanId`; corrupt session must fail with `session-corrupt`, never a partial load (docs/CONNECTOR-CONTRACT.md:75-78).
- Repair is transactional: every `applyRepair` undoable; `consentToken` must be the user's typed `REPAIR` acknowledgment (mock-connector.ts:1401-1411).

### 1.5 Mock backend shape (what fabricates the data today)

`NEW/src/connector/mock/` — four files, ~3,100 lines:

- **`mock-connector.ts`** (1,602 lines) — `class MockConnector implements` the nine domains as `readonly` field objects. Key fabrication:
  - Deterministic **mulberry32 PRNG** (`rng.ts:3-12`), fixed seed 42 per scenario, overridable via dev panel (`setSeed`, mock-connector.ts:251-254).
  - Fake latencies on every command via `latency(meanMs, jitterMs)` — e.g. `listDevices` 180±60 ms, `refreshDevices` 700±200 ms, `startScan` 420±120 ms, resume after pause < 600 ms, cancel ≤ 300 ms (mock-connector.ts:329-347, 416-445, 1599-1602; timing asserted in tests/connector-mock.test.ts:201).
  - Scan simulation: `setInterval` tick (55–130 ms), stage chain `volume-analysis → quick-index → deep-walk → carve → tree-build → done` with weights 0.04/0.14/0.42/0.24/0.16 (mock-connector.ts:135-149); test mode speeds ticks up via `import.meta.env.MODE === 'test'` (mock-connector.ts:494-495).
  - Error injections: `permission-denied` marks `C:` volume and refuses `startScan` with `device-permission` (mock-connector.ts:283-287, 356-358); `disconnect-mid-scan` pauses the scan one-shot at overall > 0.38 and sets `deviceConnected: false` until resume (mock-connector.ts:499-510, 425-435); `bad-sectors` fabricates 14 ranges (mock-connector.ts:469-479) + accumulating read errors + forces `quickScanAvailable: false`; `out-of-space` fails `validateDestination` when needed > free (mock-connector.ts:1517-1525); `corrupt-session` fails `loadSession` for `auto_` files with `session-corrupt` (mock-connector.ts:914-923); preview failures: `.crypt` → `preview-encrypted`, every 97th image node → `preview-damaged` (mock-connector.ts:720-724).
  - Preview payloads are synthetic: SVG data-URL "images" and PDF pages generated from the node name + seeded RNG (mock-connector.ts:829-884), hex = seeded random bytes capped at 64 KiB (mock-connector.ts:728-735), text = seeded word lists (737-764), office = canned sentences (791-812). Preview-kind dispatch mirrors the engine's previewer routing (`previewKindOf`, mock-connector.ts:117-128).
  - Recovery job simulation: 120 ms tick, scale-aware batch (a recover-all completes in bounded wall time; mock-connector.ts:980-985), deterministic per-item outcome rolls — ~4% fail, skip on collision policy `skip`, rename suffix ` (1)` on `rename` (mock-connector.ts:1182-1201); recover-all lazily materializes matching node ids in ~2048-item windows (mock-connector.ts:1092-1115); report per-item lists capped at **500** with exact `processedTotal` and `truncatedItemLists` (mock-connector.ts:1064-1082).
  - Completed scans auto-save a session named `auto_<volumeId>_<iso>.rsf` (mock-connector.ts:570-583).
  - `openPath` **honestly throws `not-implemented`** in mock mode — the OS opener is a real-adapter capability (mock-connector.ts:1569-1580).
- **`node-space.ts`** (945 lines) — the procedural result index (ADR-004): a materialized directory skeleton (hundreds–thousands of `DirectoryRecord`s) + typed-array columns for files (`fDir/fCat/fSize/fDay/fConf/fOrigin/fExt`, node-space.ts:128-134). 1.2 M files take ~10–40 ms to filter (node-space.ts:4-12). Origin mix: raw starts at index 86% of files; the rest weighted 62% existing / 26% deleted / 12% lost-path (node-space.ts:222, 264-276); ~1% zero-byte stubs (node-space.ts:258). Aggregate generated size is scaled to `capacity.totalBytes × 0.985` so found data approaches but never exceeds the volume (mock-connector.ts:293-299, node-space.ts:282-293). Provides `resolveScope` (BFS dir mask from a user path, node-space.ts:425-455), `suggestedScopePath` (node-space.ts:458-473), `queryNodes` (streaming filter for recover-all, node-space.ts:637-655), `searchingPathAt` (deterministic "Searching: …" ticker, node-space.ts:657-668), `pathTreeChildren` / `typeTree` / `rawTree` (the three tree modes), `stats`.
- **`fixtures.ts`** (568 lines) — device fixtures per scenario (fixtures.ts:382-385): standard = 149.45 GB NTFS system volume + 150 GB NTFS data disk (BitLocker `locked`) + 60 GB exFAT USB; `large-ntfs` = 2 TB NTFS, 1.2 M files / 5,400 dirs; `sd-card` = 64 GB exFAT, 24k photos; `btrfs-disk` = 4 TB Btrfs, 480k files; `lost-partition` = 1 TB disk with a `LostPartitionHint` at 660 GB/330 GB (fixtures.ts:443-475). **Every scenario additionally appends two virtual location fixtures — Recycle Bin and Desktop** (fixtures.ts:329-380) that appear as `kind: 'virtual'` devices. Also exports `CATEGORY_BY_EXT` (extension→category map), weighted `EXT_WEIGHTS`, `NAME_STEMS`, `DIR_NAMES` pools used by the generator.
- **`rng.ts`** (27 lines) — `mulberry32`, `randInt`, `pick`, `randBell` (Gaussian-ish).

### 1.6 workers/

One web worker: `NEW/src/workers/hex.worker.ts` — formats bounded hex-preview byte slices into offset/hex/ascii rows off the main thread (hex.worker.ts:1-26), sharing the row formatter with `src/lib/hex-format.ts`. Client `hex-worker-client.ts` spins the module worker with a transferable buffer copy and falls back to the inline formatter when `Worker` is unavailable (jsdom tests) (hex-worker-client.ts:1-31). It simulates nothing else; all data comes through the connector's bounded `hex` preview payload.

### 1.7 i18n

Two locales: `en` and `zh-CN` (`SUPPORTED_LOCALES`, NEW/src/i18n/index.ts:5), detected from `localStorage['rw.ui.locale']` then `navigator.language`, fallback `en` (index.ts:9-21). **406 leaf keys** in `src/i18n/en.ts` (verified by parsing the file; the commit message's "406 keys" matches) across 24 top-level namespaces: app, about, activation, menu, categories, common, chrome, nav, sidebar, home, sdCard, tools, backup, lostPartition, scan, results, preview, recovery, health, repair, settings, errors, a11y, devPanel. Governance: `scripts/i18n-sweep.mjs` + `tests/i18n-sweep.test.ts` enforce **0 unused and 0 missing keys**; `tests/i18n-parity.test.ts` enforces en↔zh-CN parity.

### 1.8 Existing `invoke()` / `@tauri-apps/api` usage (exact call sites)

**There is no `invoke()` call anywhere in NEW/src, e2e, or tests** (grep across all three trees returns nothing; the rule `rules/no-raw-invoke.yml` exists precisely to keep it that way). The only `@tauri-apps/api` usage is window chrome:

- `NEW/src/components/ui/window-controls.tsx:2` — `import { getCurrentWindow } from '@tauri-apps/api/window'`; used at line 125 (`const win = getCurrentWindow()`), 159 (`minimize()`), 164 (`toggleMaximize()`), 169 (`close()`).
- `NEW/src/app/shell.tsx:4` — same import; used at line 124 (double-click title bar → `toggleMaximize()`).
- `NEW/tests/window-controls.test.tsx:26` — `vi.mock('@tauri-apps/api/window', …)`.

Runtime shell detection without the API: `window.__TAURI_INTERNALS__ in window` (`isTauriRuntime()`, NEW/src/lib/runtime.ts:18-20) gates window controls to the desktop shell.

### 1.9 NEW UI's own src-tauri (dev shell)

A deliberately thin Tauri 2 shell (NEW/src-tauri/src/lib.rs:1-9: "No UI feature logic belongs here"):

- Crate `recovery-wizard-ui` 0.3.4, deps `tauri` 2, `tauri-plugin-dialog` 2, `tauri-plugin-opener` 2, `serde` (Cargo.toml:1-20). Release profile `opt-level = "s"`, lto, panic=abort, strip.
- **Three commands only** (lib.rs:19-23): `reveal_in_explorer(path)` — Windows `explorer` / `/select,` spawn, errors on non-Windows (system.rs:11-32); `path_exists(path) -> bool` (system.rs:37-38); `app_environment() -> AppEnvironment {os, arch, family, webview_version}` (system.rs:42-52). These mirror the System domain and are the "reveal/path helpers [that] already exist" referenced by the swap-in instructions (docs/CONNECTOR-CONTRACT.md:91-93).
- `tauri.conf.json`: productName "Recovery Wizard", identifier `com.heicfast.recoverywizard`, window 1240×840 (min 800×600), frameless (`decorations: false`), maximized, NSIS bundle targets, webview downloadBootstrapper.
- `capabilities/default.json`: minimal permissions — core:default, dialog:default, opener:default, and five window perms (minimize / toggle-maximize / is-maximized / close / start-dragging).

### 1.10 e2e and test inventory

- `NEW/e2e/smoke.spec.ts` — golden path: home → select device → scan starts directly → progress formats → completion modal → results grid → filter → preview → select → recover → report, with console-error collection (smoke.spec.ts:1-60). `NEW/e2e/responsive.spec.ts` — layout invariants at 800×600 / 1024×768 / 1920×1080, no horizontal overflow, sidebar collapse widths 52px/208px (responsive.spec.ts:26-40).
- `NEW/tests/` — 22 test files (setup.ts + 21 specs): connector contract (`connector-mock.test.ts`, `node-space.test.ts`), stores (`stores.test.ts`, `ui-store.test.ts`, `scan-session-store.test.ts`), components (`components.test.tsx`, `press-states.test.tsx`, `reference-surfaces.test.tsx`, `route-fade.test.tsx`, `sidebar.test.tsx`, `toaster.test.tsx`, `dialog-choreography.test.tsx`, `confidence-pill.test.tsx`, `home-states.test.tsx`, `window-controls.test.tsx`), governance (`i18n-sweep.test.ts`, `i18n-sweep-extraction.test.ts`, `i18n-parity.test.ts`, `theme-snapshot.test.ts`, `theme-persist.test.ts`), lib (`format.test.ts`, `logger.test.ts`), plus `fixtures/adopted-tokens.snapshot.json`. README claims 145 unit tests across 22 files and 12 e2e tests (NEW/README.md:31-38).
- CI (`NEW/.github/workflows/`): `ci.yml` (windows-latest, branches **v3**; pnpm 12.15.0 + Node 24; typecheck → lint → format:check → arch-lint → ast-grep rules → knip → jscpd → vitest coverage → build → bundle:check (200/500 KB gzip) → cargo check + clippy → dist artifact), `release.yml` (tag-gated; verifies tag == tauri.conf version; `pnpm tauri build --ci --bundles nsis` with `VITE_CONNECTOR: mock`; unsigned NSIS + sha256 + GitHub Release), `ui-smoke.yml` (build with `VITE_CONNECTOR=mock`, playwright chromium, `pnpm e2e`, screenshot artifacts), `visual-compare.yml` (workflow_dispatch with threshold input; `pnpm visual:compare` against docs/visual-spec.md).

### 1.11 Loading / empty / error / partial / cancellation expectations

State machinery lives in React Query options + the two external stores, not in a bespoke machine:

- **Loading**: skeleton components (`Skeleton`) while queries pend; scan state additionally poll-primed (scan.ts:104-107).
- **Empty**: `EmptyState` component used across home/results/health/repair; results route without a session shows the fallback page (page-fallback.tsx:10-22).
- **Error**: `ErrorBoundary` wraps the whole shell (router.tsx:26-29); connector errors surface as localized toasts via `ConnectorError.code` + `reasonKey` (e.g. home-page, recovery-page onError handlers); preview and health queries set `retry: false` because their failures are terminal diagnostics (queries/preview.ts:12-19, queries/health.ts:8-14); mutation retries 0, query retry 1 with staleTime 5 s (queries/client.ts:4-12).
- **Partial / live**: while a scan runs, `getResultTree`/`queryResults`/`countResults` return a `visibleFraction`-scaled subset (mock-connector.ts:481-485, 635-671); the UI renders these live and re-fetches on 10%-progress buckets (scan.ts:50-55); `recoverableDuringScan` gates "recover now" affordances; a **stopped/cancelled scan is honestly marked partial** — `const partial = state.data.status === 'cancelled'` drives a "results may be incomplete" banner offering a rescan (results-route.tsx:45, banner text at :79; rationale at :17-19).
- **Cancellation**: scan stop goes through a stop-confirm dialog; `cancelScan` marks the session stopped via `useScanSessionStore.markScanStopped` (scan.ts:150-161); recovery cancel invalidates job + report queries (recovery.ts:106-113); job statuses include `cancelled` and `completed-partial`.
- **Disconnect**: when `deviceConnected === false`, the scan page shows a reconnect prompt; resume after reconnect works (mock models it one-shot, mock-connector.ts:425-435).
- **Selection model**: explicit ids or filter-all with per-row exclusions (selection-store.ts:19-32), used to build `RecoverySelection`.

---

## 2. EXISTING root UI inventory (OLD = DiskWizard repo)

### 2.1 The single IPC seam and browser mock core

`OLD/src/lib/ipc.ts` is the seam (comment: "DiskGenie's single-IPC-seam pattern"): `isTauri()` checks `__TAURI_INTERNALS__`/`__TAURI__` (ipc.ts:17), `setMockBackend(handler)` installs a mock command function (ipc.ts:26), `invoke(cmd, args)` routes to the mock when installed and otherwise `@tauri-apps/api/core` `tauriInvoke` — and **every invoke error flows through a license-gate interceptor** (`interceptLicenseGate`, ipc.ts:30-45) that parses `ACTIVATION_REQUIRED` / `LICENSE_STALE` markers to open the activation flow. `listen(event, handler)` routes to a local mock event bus or Tauri events (ipc.ts:49-61); `emitMockEvent` is mock-internal (ipc.ts:66).

**OLD mock toggle differs fundamentally from NEW**: runtime, DEV-gated — `installMock()` (commands.ts:616) is installed in `boot()` only when `!isTauri() && import.meta.env.DEV` (OLD/src/main.tsx:20-23; DEV-gate comment at mock/commands.ts:7; AGENTS.md non-negotiable "No mock in release", audited by CI grep of `dist/`). NEW is a build-time Vite env var with no runtime switch.

`OLD/src/mock/commands.ts` (636 lines) implements the entire command surface with `COMMANDS: Record<string, handler>` (dispatch + `UNKNOWN_COMMAND.` error) plus:
- A **license posture machine** (unlicensed/trial with a **2 GB cumulative recovery quota**, `TRIAL_QUOTA = 2 * GB` at commands.ts:78; pro/lifetime), hard-gating `recover_files` with `ACTIVATION_REQUIRED.` markers (commands.ts:487-509), degraded posture with `LICENSE_STALE.`, test keys `BADKEY`/`EXPRED`/`DVCMIS` (activate_license at commands.ts:557), `license_sim_set` for CI (commands.ts:587), and a `license-changed` event.
- Two-phase scan simulation with events `scan-progress` (+ `scan-quick-complete`, `scan-recon-batch` consumed at OLD/src/state/scan.ts:126-150) and `recovery-progress` (consumed at OLD/src/state/recovery.ts:159); SD-card RAW devices start in an `sdr` "SD Card Rescue" pre-phase (commands.ts:368).
- BitLocker unlock validation (password ≥ 4 chars, or 48-digit recovery key, commands.ts:327-338) with typed errors `BITLOCKER_VOLUME_NOT_LOCKED.` / `BITLOCKER_UNLOCK_FAILED.`.
- `window.__dwMock` test hooks: `devices()`, `setLicense()`, `reset()`, `state()` (commands.ts:624-636); `simulate_admin_decline` emits `admin-restart-failed` for UAC-decline UX (commands.ts:597-601).
- Mock data: `src/mock/inventory.ts` (DEVICES, QUICK_LOCATIONS, LAST_SESSION, `healthFor`), `src/mock/filetree.ts` (ROOTS, MEDIA_ROOTS, RECON_FILES, `childrenOf`, `typeBranches`, SEARCH_PATHS), `src/mock/rng.ts`.

### 2.2 The Rust command shell (OLD/src-tauri/src/commands/*.rs) — every command

31 commands registered in `OLD/src-tauri/src/lib.rs:25-64`. All bodies are `// SIMULATED — core TODO:` except where noted. Wire shapes are serde_json `Value`s matching the browser mock:

| Command | File:line (fn start) | Mocked return / notes |
| --- | --- | --- |
| `get_app_version` | app.rs:13 | `env!("CARGO_PKG_VERSION")` — real. |
| `get_dev_hooks` | app.rs:20 | Real: reads env `DISKWIZARD_TOUR/LICENSE_SIM/SCAN/WINDOW` for the CI screenshot harness. |
| `check_updates` | app.rs:30 | SIMULATED `UpdateCheck { current, latest, up_to_date: true }`. |
| `is_elevated` | app.rs:45 | Real seam → `platform::win::is_elevated()` — but the body is a compile-time stub returning `true` on Windows (platform/win/mod.rs:9-21); the real `CheckTokenMembership` check is a core TODO. |
| `restart_as_admin` | app.rs:53 | SIMULATED — core TODO: `ShellExecuteW "runas"`. UAC/requireAdministrator manifest posture. |
| `unlock_bitlocker` | devices.rs:18 | SIMULATED `{"unlocked": true}` — core TODO: FVE pipe + XTS-AES stream. |
| `enumerate_devices` | devices.rs:9 | SIMULATED `[]` — core TODO: mountmgr + WMI + partition-table analysis. |
| `get_disk_health(disk_id)` | devices.rs:26 | SIMULATED `Value::Null`. |
| `get_health_reports` | devices.rs:34 | SIMULATED `[]`. |
| `start_scan(device_id)` | scan.rs:11 | SIMULATED `{"scanId": "scan-{device_id}"}`. |
| `pause_scan` / `resume_scan` / `stop_scan` | scan.rs:17 / 22 / 27 | SIMULATED `{"ok": true}` (no scanId arg). |
| `get_scan_progress` | scan.rs:32 | SIMULATED `Value::Null`. |
| `get_tree_roots` | results.rs:7 | SIMULATED `[]`. |
| `get_tree_reveal` | results.rs:13 | SIMULATED `{"roots": [], "nodes": []}`. |
| `list_children(parent_id?)` | results.rs:18 | SIMULATED `[]`. |
| `list_type_files(category)` | results.rs:25 | SIMULATED `[]`. |
| `get_node(node_id)` | results.rs:32 | Always errors `NODE_NOT_FOUND. {node_id}`. |
| `preview_file(file_id)` | results.rs:37 | SIMULATED `{"previewable": false, "placeholder": "generic"}`. |
| `recover_files(file_ids, destination)` | recovery.rs:6 | SIMULATED `{"jobId": "job-0", filesTotal, destPath}` — core TODO: export loop, destination validation, license ladder. |
| `cancel_recovery` | recovery.rs:15 | SIMULATED `{"ok": true}`. |
| `select_folder` | recovery.rs:20 | SIMULATED `"D:\\Recovered Files"`. |
| `list_destinations` | recovery.rs:26 | SIMULATED `[]`. |
| `list_scan_sessions` | recovery.rs:31 | SIMULATED `[]` — core TODO: `.rsf` session index. |
| `import_scan_session(session_id)` | recovery.rs:37 | SIMULATED `{"imported": true, sessionId}`. |
| `license_state` | license.rs:13 | SIMULATED posture JSON `{posture, tier, simulated, trialRecoveredBytes}`. |
| `activate_license(key)` | license.rs:19 | Always errors `ACTIVATION_FAILED. License code not found…`. |
| `validate_license` / `deactivate_license` | license.rs:26 / 31 | SIMULATED unlicensed posture. |
| `license_sim_set(posture)` | license.rs:39 | Real feature-gated: only with cargo feature `ci-license-sim` (never in release builds — hard `LICENSE_SIM_REFUSED.` otherwise). |

Crate: `diskwizard` 0.1.0, deps tauri 2 (+`protocol-asset`), tauri-plugin-dialog, serde, serde_json, thiserror, parking_lot; feature `ci-license-sim` (OLD/src-tauri/Cargo.toml:1-37). `tauri.conf.json`: identifier `app.diskwizard`, frameless 1440×860 window (min 1100×680) hidden-until-sized, strict CSP + asset protocol scope `**`, NSIS bundle (perMachine) — a more production-hardened config than NEW's.

### 2.3 What is REAL / worth salvaging from OLD

- **Licensing architecture** (OLD/docs/LICENSING-ARCHITECTURE.md): trial table (free: Disk Health always; preview cap 100 MB / 15 s video; recover 2 GB cumulative), `DW-XXXXX-…` key format (22-char Crockford base32 normalization in `src/lib/licenseKey.ts`), typed server error codes, gate markers. NEW has **no licensing connector surface at all** — only a visual activation dialog (features/settings-about/activation-dialog.tsx) — so this is a genuine contract gap (see §4).
- **UAC / elevation posture**: `requireAdministrator`-style manifest intent, `is_elevated` seam + `restart_as_admin` stub (app.rs:40-56), MSIX `allowElevation` capability, and the `admin-restart-failed` decline path. NEW's contract has no elevation concept.
- **BitLocker unlock flow**: UI dialog (OLD/src/home/BitlockerDialog.tsx:37 invokes `unlock_bitlocker` with password / 48-digit key; unlock-then-scan hand-off) and the mock's validation rules. NEW's contract carries `Volume.bitlocker: 'unlocked' | 'locked' | boolean` (contract.ts:116-117) but **no unlock operation** — the flow needs a contract extension.
- **MSIX packaging pipeline**: `OLD/packaging/msix/AppxManifest.xml` (runFullTrust + allowElevation + internetClient; templated `__IDENTITY_NAME__/__PUBLISHER__/__VERSION__`), `scripts/msix-stage.mjs`, and the `msix-build.yml` workflow (tauri build --no-bundle → stage → MakeAppx → hash → artifact). NEW only ships NSIS.
- **CI assets unique to OLD**: mock-exclusion audit (grep `src/mock` in dist), version-sync script (`scripts/check-version-sync.mjs`), `cargo fmt --check` + `cargo test` job (NEW CI runs only `cargo check`/`clippy`), and the tour/screenshot harness (`scripts/tour-capture.mjs`, `ui-screenshots.yml`, `?tour=1` markers, `__dwMock` hooks).
- **Old UI conventions** in AGENTS.md worth carrying into the merged repo: theme-token-only colors, single-icon-source rule, worklog append protocol.

### 2.4 Old-root files that get superseded (delete) vs salvaged

Delete when the new UI lands in `ui/` (everything the old demo UI owns): `OLD/src/` entire tree (mock core, state stores, components, views, styles, theme, domain.ts), `OLD/index.html`, `OLD/vite.config.ts`, `OLD/vitest.config.ts`, `OLD/tsconfig.json`, `OLD/tsconfig.node.json`, `OLD/package.json`, `OLD/package-lock.json`, `OLD/public/` (favicons — check whether the new brand keeps them). Salvage into the merged repo before deleting: licensing model + licenseKey normalization, BitLocker dialog flow knowledge, UAC posture, MSIX pipeline, tour-harness concept (NEW has its own e2e screenshots instead).

---

## 3. Merge map (old root path → new location)

Target layout per the Phase-0 brief: **root UI deleted; new UI at `ui/`; new real `src-tauri` at root implementing the connector contract.**

| Old root path | Disposition | New location / owner |
| --- | --- | --- |
| `src/` (old demo UI, mock, state) | DELETE (salvage items in §2.3/§2.4 first) | replaced by `ui/src/**` (NEW's app/, components/, connector/, features/, hooks/, i18n/, queries/, stores/, lib/, styles/, theme/, workers/, assets/, main.tsx) |
| `src/lib/ipc.ts` | DELETE | superseded by `ui/src/connector/index.ts` (+ future `ui/src/connector/tauri/tauri-connector.ts`) |
| `src-tauri/` | **TRANSFORM in place at root** | root `src-tauri/` becomes the real backend implementing `RecoveryConnector` behind thin `#[tauri::command]`s; absorb NEW's shell commands (`reveal_in_explorer`, `path_exists`, `app_environment`, NEW/src-tauri/src/commands/system.rs) and its dialog/opener plugins; keep OLD's hardened `tauri.conf.json` (CSP, asset protocol, window sizing) as the base and merge NEW's NSIS settings |
| NEW's own `src-tauri/` | MOVE to `ui/src-tauri/` (thin dev shell) **or fold into root** | collision with root `src-tauri` — decide one home; if kept at `ui/src-tauri`, its `tauri.conf.json` `frontendDist: "../dist"` and `beforeDevCommand` still resolve correctly relative to `ui/` |
| `index.html`, `vite.config.ts`, `tsconfig.json`, `vitest.config.ts`, `tsconfig.node.json`, `package.json`, `package-lock.json`, `public/` | DELETE at root | new equivalents live at `ui/` (NEW's vite.config embeds the vitest config; no separate vitest.config; pnpm replaces npm) |
| `.github/workflows/ci.yml` | **COLLISION — merge** | NEW ci.yml (v3 branch, pnpm, typecheck/lint/format/arch-lint/ast-grep/knip/jscpd/coverage/build/bundle-check + cargo check/clippy) + OLD extras (cargo fmt --check, cargo test, mock-exclusion audit, version sync). Workflow must cd into `ui/` for JS jobs and run cargo at root once `src-tauri` moves out of `ui/` |
| `.github/workflows/msix-build.yml`, `ui-screenshots.yml` | KEEP (old-only) | update paths (`ui/src/**`, root `src-tauri/**`); decide whether `ui-screenshots.yml` survives alongside NEW's `ui-smoke.yml` + `visual-compare.yml` |
| NEW `.github/workflows/{release,ui-smoke,visual-compare}.yml` | ADD | path-adjust for the `ui/` layout |
| `README.md` | **COLLISION — rewrite** | merged README (product = DiskWizard; the connector-contract README content belongs in `ui/README.md` or docs) |
| `.gitignore` | **COLLISION — merge** | union: OLD adds `ci-artifacts/`, `release/`, `.env*`; NEW adds `playwright-report/`, `test-results/`, `.vite/`, `.aistudio/`, `bun.lock`, `src-tauri/target/` (already covered by `target/`) |
| `docs/` | MERGE | OLD keeps `LICENSING-ARCHITECTURE.md`; NEW's 14 docs + adr/ land under `ui/docs/` (or merge into root docs with the ADRs) |
| `scripts/` | **COLLISION — merge, disjoint filenames** | OLD: check-version-sync, msix-stage, tour-capture, with_dev.sh; NEW: arch-lint, bundle-check, i18n-sweep(.d.mts), visual-compare. No filename overlaps — keep both sets (NEW's under `ui/scripts/`) |
| `worklog.md` + `worklog/` | **COLLISION — keep both, append** | both trees have a worklog.md and worklog/ dir; the merge appends (AGENTS.md worklog protocol: never rewrite) |
| `AGENTS.md`, `LICENSE`, `roadmap.md` | KEEP at root (old-only) | AGENTS.md needs rewriting for the new layering (connector boundary rules supersede the old ipc/mock rules; old "3-step contract" and theme rules partially still apply) |
| `packaging/msix/` | KEEP at root | unchanged |
| NEW-only files: `e2e/`, `tests/`, `rules/`, `knip.json`, `eslint.config.js`, `playwright.config.ts`, `pnpm-workspace.yaml`, `pnpm-lock.yaml`, `sgconfig.yml`, `.prettierrc`, `.prettierignore`, `.gitattributes` | ADD under `ui/` | keep together with the UI so all JS tooling is scoped to `ui/` |

Top collision risks: (1) both repos have `src-tauri/` with different crate names (`diskwizard` vs `recovery-wizard-ui`) and different `tauri.conf.json` identifiers (`app.diskwizard` vs `com.heicfast.recoverywizard`); (2) both have `.github/workflows/ci.yml` on different default branches (`main` vs `v3`); (3) npm+Node 20 vs pnpm 12+Node 24 toolchains cannot coexist at one root — the lockfile and CI must switch wholesale; (4) `README.md`, `.gitignore`, `docs/`, `scripts/`, `worklog.md` all exist in both trees.

---

## 4. Unverified / gaps

- **Licensing has no connector surface in NEW.** `ActivationDialog` exists (ui feature) but `RecoveryConnector` has no license commands; OLD's posture machine (2 GB trial, gates, key format) has no defined home in the new contract. Either the contract grows a `licensing` domain or activation stays visual-only. Not decided anywhere in NEW's docs.
- **BitLocker unlock operation missing from the contract.** `Volume.bitlocker` state exists (contract.ts:116-117) but there is no `unlockBitLocker` command; OLD's flow (password / 48-digit key) has no NEW-side equivalent. The NEW UI has no unlock dialog (no grep hits for "bitlocker" in NEW/src beyond the type).
- **NEW's i18n zh-CN parity and the "406 keys" commit message**: 406 was verified by parsing `en.ts` (leaf count); zh-CN leaf count was not separately verified (only that both have the same 24 top-level namespaces). `tests/i18n-parity.test.ts` presumably enforces it, but I did not run the tests.
- **`pnpm-lock.yaml` full dependency tree** was only spot-checked (vite, playwright, react versions confirmed); transitive versions were not exhaustively inventoried.
- **NEW worklog.md (55 KB) and docs/ (IMPLEMENTATION-STATUS, AUDIT-REPORT, etc.) were not read in full** — only CONNECTOR-CONTRACT.md and file listings; there may be additional contract decisions recorded there (e.g. session file format details, `.rsf` serialization spec) that the Rust engineer should read during implementation.
- **Whether NEW's e2e "12 tests" count matches the current spec files** was taken from README.md:37, not counted from the specs.
- **Session persistence format**: the contract says `.rsf`-style save/load with `session-corrupt` semantics, but no byte-level format is specified anywhere I read; NEW's mock keeps sessions in memory only (mock-connector.ts:226-227) — the real file format is undecided/unverified.
- **`getDriverStatus` semantics** (what "driver" means for the real engine — a kernel driver? a service?) is only mocked (`mock-1.0.0`, installed/running true); NEW's About dialog renders it but no doc defines the real backing.
- **Exact merge target for NEW's `src-tauri`** (root vs `ui/src-tauri`) is a decision, not a documented fact; both options work with path adjustments, per §3.
