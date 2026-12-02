/**
 * Real IPC adapter — the Rust engine bridge.
 *
 * Every method invokes a typed `#[tauri::command]` in src-tauri (which
 * delegates to the diskwizard-ipc bridge crate); high-frequency streaming
 * (scan + recovery progress) uses Tauri 2 Channels
 * (`tauri::ipc::Channel<T>` — the Tauri-2-correct primitive for progress
 * streaming, not events, not polling). What the engine cannot truthfully do
 * yet surfaces as a typed ConnectorError from the backend — never simulated
 * data on this side.
 */

import { Channel, invoke } from '@tauri-apps/api/core';
import { isTauriRuntime } from '../../lib/runtime';
import type {
  AppInfo,
  ConnectorError,
  ConnectorErrorCode,
  DestinationValidation,
  Device,
  DiskHealth,
  DriverStatus,
  HealthDevice,
  MountPoint,
  NodeDetail,
  PreviewPayload,
  RecoveryConnector,
  RecoveryItem,
  RecoveryJob,
  RecoveryOptions,
  RecoveryProgressEvent,
  RecoveryReport,
  RecoverySelection,
  RepairDryRun,
  RepairUndoEntry,
  ResultsFilter,
  ResultsPage,
  ScanParams,
  ScanProgressEvent,
  ScanState,
  SessionMeta,
  SmartData,
  SortDirection,
  SortField,
  TreePage,
} from '../contract';

const ERROR_CODES: readonly ConnectorErrorCode[] = [
  'engine-io',
  'engine-cancelled',
  'engine-parse',
  'engine-torn-record',
  'engine-device',
  'engine-limit',
  'device-gone',
  'device-permission',
  'scan-not-found',
  'scan-not-paused',
  'scan-not-running',
  'scan-scope-invalid',
  'session-corrupt',
  'session-not-found',
  'destination-overlap',
  'destination-invalid',
  'destination-unwritable',
  'out-of-space',
  'preview-unsupported',
  'preview-too-large',
  'preview-damaged',
  'preview-encrypted',
  'preview-timeout',
  'preview-missing-data',
  'recovery-item-failed',
  'repair-consent-required',
  'repair-failed',
  'health-unavailable',
  'not-implemented',
  'unknown',
];

function connError(
  code: ConnectorErrorCode,
  message: string,
  reasonKey?: string,
): ConnectorError {
  // The contract declares code/reasonKey readonly; Object.assign builds the
  // readonly view in one shot (assignments after construction would not type).
  return Object.assign(new Error(message), {
    code,
    ...(reasonKey !== undefined ? { reasonKey } : {}),
  });
}

/**
 * Structural narrow of the rejected invoke value: Rust's AppError arrives
 * serialized ({kind, code, message, reasonKey?}); anything else is stringified
 * by the caller.
 */
function extractErrorFields(
  e: object & { message: unknown },
): { code?: unknown; message: string; reasonKey?: unknown } {
  return e as { code?: unknown; message: string; reasonKey?: unknown };
}

/** Map the Rust AppError ({kind, code, message}) into a ConnectorError. */
function wrapError(e: unknown): ConnectorError {
  if (
    e !== null &&
    typeof e === 'object' &&
    'message' in e &&
    typeof e.message === 'string'
  ) {
    const raw = extractErrorFields(e);
    const code: ConnectorErrorCode = ERROR_CODES.includes(raw.code as ConnectorErrorCode)
      ? (raw.code as ConnectorErrorCode)
      : 'unknown';
    const reasonKey = typeof raw.reasonKey === 'string' ? raw.reasonKey : undefined;
    return connError(code, raw.message, reasonKey);
  }
  return connError('unknown', typeof e === 'string' ? e : String(e));
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    // Loud, typed failure instead of an undefined-invoke crash: this build
    // is running outside the Tauri shell (browser preview, tests). Never
    // simulate engine data here.
    throw connError(
      'not-implemented',
      'the real engine bridge requires the Tauri runtime — run the desktop shell (VITE_CONNECTOR=tauri)',
    );
  }
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw wrapError(e);
  }
}

/** Wire shape of get_scan_state (target resolved separately). */
interface ScanStateWire {
  readonly scanId: string;
  readonly params: ScanParams;
  readonly targetLabel: string;
  readonly status: ScanState['status'];
  readonly startedAt: string;
  readonly completedAt: string | null;
  readonly progress: ScanProgressEvent;
  readonly failure?: { readonly code: ConnectorErrorCode; readonly reasonKey?: string };
}

/** Hex payloads arrive as JSON number arrays; the contract wants Uint8Array. */
type PreviewWire =
  | {
      readonly kind: 'hex';
      readonly bytes: readonly number[];
      readonly totalSize: number;
      readonly baseOffset: number;
    }
  | {
      readonly kind: 'text';
      readonly text: string;
      readonly encoding: string;
      readonly totalSize: number;
      readonly truncated: boolean;
    };

const DEFAULT_RECOVERY_OPTIONS: RecoveryOptions = {
  collision: 'rename',
  rebuildFolders: true,
  keepEmptyFolders: false,
  fileRepair: false,
  verifyOnWrite: true,
};

export function createTauriConnector(): RecoveryConnector {
  const deviceCache = new Map<string, Device>();
  const recoveryOptions = new Map<string, RecoveryOptions>();

  async function deviceFor(id: string): Promise<Device> {
    const cached = deviceCache.get(id);
    if (cached) return cached;
    const device = await call<Device>('get_device_info', { deviceId: id });
    deviceCache.set(device.id, device);
    return device;
  }

  function cacheDevices(devices: readonly Device[]): readonly Device[] {
    for (const d of devices) {
      deviceCache.set(d.id, d);
      for (const v of d.volumes) deviceCache.set(v.id, d);
    }
    return devices;
  }

  return {
    devices: {
      listDevices: async () => [...(await call<readonly Device[]>('list_devices'))],
      getDeviceInfo: async (deviceId) => deviceFor(deviceId),
      refreshDevices: async () => [
        ...cacheDevices(await call<readonly Device[]>('refresh_devices')),
      ],
    },
    scan: {
      startScan: async (params) => {
        const r = await call<{ readonly scanId: string }>('start_scan', { params });
        return { scanId: r.scanId };
      },
      pauseScan: (scanId) => call<void>('pause_scan', { scanId }),
      resumeScan: (scanId) => call<void>('resume_scan', { scanId }),
      cancelScan: (scanId) => call<void>('cancel_scan', { scanId }),
      getScanState: async (scanId): Promise<ScanState> => {
        const raw = await call<ScanStateWire>('get_scan_state', { scanId });
        const target = await deviceFor(raw.params.targetId);
        return {
          scanId: raw.scanId,
          params: raw.params,
          target,
          status: raw.status,
          startedAt: raw.startedAt,
          completedAt: raw.completedAt,
          progress: raw.progress,
          failure: raw.failure,
        };
      },
      onScanProgress: (scanId, cb) => {
        const channel = new Channel<ScanProgressEvent>();
        channel.onmessage = cb;
        void invoke('subscribe_scan_progress', { scanId, channel }).catch(() => undefined);
        return () => {
          void invoke('unsubscribe_scan_progress', { scanId }).catch(() => undefined);
        };
      },
    },
    results: {
      getResultTree: (scanId, parentId, mode) =>
        call<TreePage>('get_result_tree', { scanId, parentId, mode }),
      queryResults: (
        scanId,
        filter: ResultsFilter,
        sort: { field: SortField; direction: SortDirection },
        page: { offset: number; limit: number },
      ) => call<ResultsPage>('query_results', { scanId, filter, sort, page }),
      getNodeDetail: (scanId, nodeId) =>
        call<NodeDetail>('get_node_detail', { scanId, nodeId }),
      countResults: (scanId, filter) => call<number>('count_results', { scanId, filter }),
      smartSelection: async (scanId, filter): Promise<readonly string[]> => [
        ...(await call<readonly string[]>('smart_selection', { scanId, filter })),
      ],
    },
    preview: {
      requestPreview: async (scanId, nodeId): Promise<PreviewPayload> => {
        const p = await call<PreviewWire>('request_preview', { scanId, nodeId });
        if (p.kind === 'hex') {
          return {
            kind: 'hex',
            bytes: new Uint8Array(p.bytes),
            totalSize: p.totalSize,
            baseOffset: p.baseOffset,
          };
        }
        return {
          kind: 'text',
          text: p.text,
          encoding: p.encoding,
          totalSize: p.totalSize,
          truncated: p.truncated,
        };
      },
      getThumbnail: () => Promise.resolve(null),
    },
    sessions: {
      saveSession: (scanId, path) => call<SessionMeta>('save_session', { scanId, path }),
      listSessions: async () => [...(await call<readonly SessionMeta[]>('list_sessions'))],
      loadSession: async (path) => {
        const r = await call<{ readonly scanId: string }>('load_session', { path });
        return { scanId: r.scanId };
      },
      getSessionMeta: (path) => call<SessionMeta>('get_session_meta', { path }),
    },
    recovery: {
      startRecovery: async (
        scanId: string,
        selection: RecoverySelection,
        destination: string,
        options: RecoveryOptions,
      ) => {
        const r = await call<{ readonly jobId: string }>('start_recovery', {
          scanId,
          selection,
          destination,
          options,
        });
        recoveryOptions.set(r.jobId, options);
        return { jobId: r.jobId };
      },
      cancelRecovery: (jobId) => call<void>('cancel_recovery', { jobId }),
      getRecoveryState: async (jobId): Promise<RecoveryJob> => {
        const info = await call<{
          readonly jobId: string;
          readonly scanId: string;
          readonly nodeIds: readonly string[];
          readonly destination: string;
          readonly options: RecoveryOptions;
          readonly status: RecoveryJob['status'];
        }>('get_recovery_state', { jobId });
        return {
          jobId: info.jobId,
          scanId: info.scanId,
          nodeIds: [...info.nodeIds],
          destination: info.destination,
          // The job's REAL resolved options (T12: from the engine, not a
          // client-side registry substitute).
          options: {
            collision: info.options.collision ?? DEFAULT_RECOVERY_OPTIONS.collision,
            rebuildFolders: info.options.rebuildFolders ?? DEFAULT_RECOVERY_OPTIONS.rebuildFolders,
            keepEmptyFolders: info.options.keepEmptyFolders ?? DEFAULT_RECOVERY_OPTIONS.keepEmptyFolders,
            fileRepair: info.options.fileRepair ?? DEFAULT_RECOVERY_OPTIONS.fileRepair,
            verifyOnWrite: info.options.verifyOnWrite ?? DEFAULT_RECOVERY_OPTIONS.verifyOnWrite,
          },
          status: info.status,
        };
      },
      getRecoveryItems: async (jobId, page) => [
        ...(await call<readonly RecoveryItem[]>('get_recovery_items', {
          jobId,
          offset: page.offset,
          limit: page.limit,
        })),
      ],
      onRecoveryProgress: (jobId, cb) => {
        const channel = new Channel<RecoveryProgressEvent>();
        channel.onmessage = cb;
        void invoke('subscribe_recovery_progress', { jobId, channel }).catch(() => undefined);
        // Real unsubscribe: drop the job's sinks server-side so a closed
        // results page stops receiving broadcasts (the old no-op return
        // leaked every subscriber for the job's lifetime).
        return () => {
          void invoke('unsubscribe_recovery_progress', { jobId }).catch(() => undefined);
        };
      },
      getRecoveryReport: (jobId) => call<RecoveryReport>('get_recovery_report', { jobId }),
    },
    health: {
      getHealth: (deviceId) => call<DiskHealth>('get_health', { deviceId }),
      listHealthDevices: async () => [
        ...(await call<readonly HealthDevice[]>('list_health_devices')),
      ],
      getSmartData: (deviceId) => call<SmartData>('get_smart_data', { deviceId }),
    },
    repair: {
      dryRunRepair: (deviceId) => call<RepairDryRun>('dry_run_repair', { deviceId }),
      applyRepair: async (deviceId, options) => {
        const r = await call<{ readonly applied: number }>('apply_repair', {
          deviceId,
          options,
        });
        return { applied: r.applied };
      },
      getUndoLog: async (deviceId) => [
        ...(await call<readonly RepairUndoEntry[]>('get_undo_log', { deviceId })),
      ],
      undoRepairs: async (deviceId) => {
        const r = await call<{ readonly rolledBack: number }>('undo_repairs', { deviceId });
        return { rolledBack: r.rolledBack };
      },
    },
    system: {
      getDriverStatus: () => call<DriverStatus>('get_driver_status'),
      getAppInfo: () => call<AppInfo>('get_app_info'),
      validateDestination: (path, sourceDeviceId, neededBytes) =>
        call<DestinationValidation>('validate_destination', {
          path,
          sourceDeviceId,
          neededBytes,
        }),
      pickDirectory: async () => call<string | null>('pick_directory'),
      listMountPoints: async () => [
        ...(await call<readonly MountPoint[]>('list_mount_points')),
      ],
      listVolumeDirectories: async (targetId: string, parentRel: string): Promise<string[]> => [
        ...(await call<readonly string[]>('list_volume_directories', {
          targetId,
          parentRel,
        })),
      ],
      openPath: (path) => call<void>('open_path', { path }),
    },
  };
}
