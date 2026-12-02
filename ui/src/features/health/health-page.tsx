import * as React from 'react';
import { useNavigate } from 'react-router';
import { useTranslation } from 'react-i18next';
import {
  ActivityIcon,
  CheckIcon,
  CircleAlertIcon,
  CircleSlashIcon,
  CpuIcon,
  HardDriveIcon,
  HeartPulseIcon,
  RefreshCcwIcon,
  ShieldCheckIcon,
  ThermometerIcon,
  TimerIcon,
  ZapIcon,
} from 'lucide-react';
import { useHealthDevices, useInvalidateHealth } from '@/queries/health';
import { useStartScan } from '@/queries/scan';
import { formatDriveGb, formatInteger } from '@/lib/format';
import { cn } from '@/lib/utils';
import { Drive3dIcon } from '@/components/ui/brand-icons';
import { EmptyState } from '@/components/ui/empty-state';
import { Skeleton } from '@/components/ui/skeleton';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { toast } from 'sonner';
import type {
  HealthDevice,
  SmartAtaAttribute,
  SmartHealthStatus,
  SmartSourceKind,
} from '@/connector/contract';

/**
 * Disk Health surface — REAL SMART data (worklog/SMART-PLAN.md §5.1).
 * Every value comes from the unified SmartData model via IPC; nulls
 * render as "—"; unsupported transports show their truthful reason;
 * each section labels its data source. The old simulated gauge (a
 * computed max(88, 100−wear) "health score") is gone by design.
 */
export function HealthPage(): React.JSX.Element {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const startScan = useStartScan();
  const invalidateHealth = useInvalidateHealth();
  const { data, isLoading, isError, error, refetch } = useHealthDevices();

  const [deviceId, setDeviceId] = React.useState<string | null>(null);
  const list: readonly HealthDevice[] = data ?? [];
  const selected: HealthDevice | null =
    list.find((d) => d.device.id === deviceId) ?? list[0] ?? null;

  const handleScanSelectedDrive = (): void => {
    if (!selected) return;
    startScan.mutate(
      { targetId: selected.device.id },
      {
        onSuccess: ({ scanId }) => {
          void navigate(`/scan/${selected.device.id}/live?scanId=${scanId}`);
        },
        onError: (err) => {
          toast.error(err instanceof Error ? err.message : t('errors.unknown'));
        },
      },
    );
  };

  if (isLoading) {
    return (
      <div className="h-full overflow-y-auto px-8 py-6">
        <div className="mx-auto w-full max-w-5xl space-y-5">
          <Skeleton className="h-8 w-56" />
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
            <Skeleton className="h-24 rounded-[10px]" />
            <Skeleton className="h-24 rounded-[10px]" />
            <Skeleton className="h-24 rounded-[10px]" />
          </div>
          <Skeleton className="h-44 rounded-[12px]" />
          <Skeleton className="h-64 rounded-[12px]" />
        </div>
      </div>
    );
  }

  if (isError) {
    return (
      <div className="h-full overflow-y-auto p-8">
        <EmptyState
          icon={HeartPulseIcon}
          title={t('health.notAvailable')}
          description={error instanceof Error ? error.message : undefined}
          actionLabel={t('common.retry')}
          onAction={() => void refetch()}
        />
      </div>
    );
  }

  if (list.length === 0) {
    return (
      <div className="h-full overflow-y-auto p-8">
        <EmptyState
          icon={HardDriveIcon}
          title={t('home.emptyTitle')}
          description={t('home.emptyBody')}
          actionLabel={t('home.refreshDevices')}
          onAction={() => void refetch()}
        />
      </div>
    );
  }

  return (
    <div className="h-full overflow-y-auto px-8 py-6">
      <div className="mx-auto w-full max-w-5xl space-y-6 pb-6">
        {/* Header + refresh */}
        <div className="flex items-center justify-between gap-4">
          <div>
            <h1 className="text-[20px] font-bold tracking-tight text-[#1E293B] dark:text-foreground">
              {t('health.title')}
            </h1>
            <p className="mt-1 text-[13px] text-[#64748B] dark:text-foreground-secondary">
              {t('health.pickDisk')}
            </p>
          </div>
          <button
            type="button"
            onClick={invalidateHealth}
            aria-label={t('home.refreshDevices')}
            title={t('home.refreshDevices')}
            className="flex size-8 shrink-0 items-center justify-center rounded-full border border-[#E2E8F0] bg-white text-[#475569] shadow-2xs transition-all hover:border-[#93C5FD] hover:bg-[#EBF2FF] hover:text-[#1677FF] active:scale-[var(--press-scale)] focus-visible:ring-2 focus-visible:ring-ring dark:border-border dark:bg-surface dark:text-foreground-secondary dark:hover:border-primary dark:hover:bg-surface-hover dark:hover:text-primary"
          >
            <RefreshCcwIcon className="size-4" aria-hidden />
          </button>
        </div>

        {/* Physical disk selector cards — every disk, none omitted */}
        <div
          className="grid grid-cols-1 gap-3.5 sm:grid-cols-2 lg:grid-cols-3"
          role="radiogroup"
          aria-label={t('health.pickDisk')}
        >
          {list.map((d) => {
            const isSelected = selected?.device.id === d.device.id;
            const isSys = d.device.volumes.some((v) => v.letter === 'C');
            const bitlockerState = d.device.volumes.find((v) => v.bitlocker)?.bitlocker;
            const freeBytes = Math.max(
              0,
              d.device.capacity.totalBytes - d.device.capacity.usedBytes,
            );
            const usedRatio =
              d.device.capacity.totalBytes > 0
                ? Math.min(
                    100,
                    Math.max(
                      2,
                      Math.round(
                        (d.device.capacity.usedBytes / d.device.capacity.totalBytes) * 100,
                      ),
                    ),
                  )
                : 0;
            const compactLabel = d.device.label.replace(/\s+\(([A-Z]:)\)/, '($1)');

            return (
              <button
                key={d.device.id}
                type="button"
                role="radio"
                aria-checked={isSelected}
                onClick={() => setDeviceId(d.device.id)}
                className={cn(
                  'group relative flex items-center gap-3.5 rounded-[10px] border px-4 py-3.5 text-left transition-all duration-150 outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  isSelected
                    ? 'border-[#1677FF] bg-[#F4F8FF] ring-1 ring-[#1677FF] dark:border-primary dark:bg-primary-muted/40 dark:ring-primary'
                    : 'border-transparent bg-[#F8FAFD] hover:border-[#93C5FD] hover:bg-[#EEF4FF] dark:border-border dark:bg-surface dark:hover:border-border-strong dark:hover:bg-surface-hover',
                )}
              >
                {isSelected ? (
                  <span
                    className="absolute -right-2 -top-2 z-10 flex size-5 items-center justify-center rounded-full bg-[#1677FF] text-white shadow-xs ring-2 ring-white dark:bg-primary-fill dark:text-primary-foreground dark:ring-background"
                    aria-hidden
                  >
                    <CheckIcon className="size-3 stroke-[3]" />
                  </span>
                ) : null}

                <Drive3dIcon isSystemDrive={isSys} bitlocker={bitlockerState} />

                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="truncate text-[13.5px] font-semibold text-[#1E293B] dark:text-foreground">
                      {compactLabel}
                    </span>
                    <StatusBadge status={d.smart.healthStatus ?? 'unknown'} />
                  </div>
                  <div className="truncate text-[11.5px] text-[#64748B] dark:text-foreground-secondary">
                    {d.device.model}
                  </div>
                  <div
                    className="mt-2 h-[5px] w-full overflow-hidden rounded-full bg-[#DCE6F5] dark:bg-surface-tint"
                    aria-hidden
                  >
                    <div
                      className="h-full rounded-full bg-[#1677FF] transition-all dark:bg-primary-fill"
                      style={{ width: `${usedRatio}%` }}
                    />
                  </div>
                  <div className="mt-1 text-[11px] text-[#64748B] tabular dark:text-foreground-secondary">
                    {formatDriveGb(freeBytes)}/{formatDriveGb(d.device.capacity.totalBytes)}
                  </div>
                </div>
              </button>
            );
          })}
        </div>

        {selected ? (
          <HealthDetail
            hd={selected}
            onScan={handleScanSelectedDrive}
            scanPending={startScan.isPending}
          />
        ) : null}
      </div>
    </div>
  );
}

/** Real status badge — no fabricated percentage gauge. */
function StatusBadge({ status }: { status: SmartHealthStatus }): React.JSX.Element {
  const { t } = useTranslation();
  const label =
    status === 'healthy'
      ? t('health.statusHealthy')
      : status === 'warning'
        ? t('health.statusWarning')
        : status === 'critical'
          ? t('health.statusCritical')
          : t('health.statusUnknown');
  return (
    <span
      className={cn(
        'ml-auto inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-semibold',
        status === 'healthy'
          ? 'bg-[#DCFCE7] text-[#15803D] dark:bg-success/20 dark:text-success'
          : status === 'warning'
            ? 'bg-[#FEF3C7] text-[#B45309] dark:bg-warning/20 dark:text-warning'
            : status === 'critical'
              ? 'bg-[#FEE2E2] text-[#B91C1C] dark:bg-danger/20 dark:text-danger'
              : 'bg-[#F1F5F9] text-[#64748B] dark:bg-surface-tint dark:text-foreground-secondary',
      )}
    >
      {status === 'critical' ? (
        <CircleAlertIcon className="size-3" aria-hidden />
      ) : status === 'unknown' ? (
        <CircleSlashIcon className="size-3" aria-hidden />
      ) : (
        <ShieldCheckIcon className="size-3" aria-hidden />
      )}
      {label}
    </span>
  );
}

/** Provider label for the provenance chips. */
function sourceLabel(src: SmartSourceKind | undefined, t: (k: string) => string): string {
  switch (src) {
    case 'ioctlNvme':
      return t('health.sourceNvme');
    case 'ioctlAta':
      return t('health.sourceAta');
    case 'wmi':
      return t('health.sourceWmi');
    default:
      return t('health.sourceComposite');
  }
}

/** A small "value + source chip" tile; nulls render "—". */
function MetricTile({
  label,
  value,
  unit,
  icon,
  source,
  t,
}: {
  label: string;
  value: string | null;
  unit?: string;
  icon: React.ReactNode;
  source?: SmartSourceKind;
  t: (k: string) => string;
}): React.JSX.Element {
  return (
    <div className="flex flex-col justify-between rounded-[12px] border border-[#E2ECF9] bg-[#F8FAFD] p-4 dark:border-border dark:bg-surface">
      <div className="flex items-center justify-between gap-2">
        <span className="truncate text-[12px] font-medium text-[#64748B] dark:text-foreground-secondary">
          {label}
        </span>
        <span className="flex size-7 shrink-0 items-center justify-center rounded-[7px] bg-[#EBF2FF] text-[#1677FF] dark:bg-surface-tint dark:text-primary">
          {icon}
        </span>
      </div>
      <div className="mt-2">
        <div className="text-[20px] font-bold text-[#1E293B] tabular dark:text-foreground">
          {value ? `${value}${unit ? ` ${unit}` : ''}` : '—'}
        </div>
        {source ? (
          <div className="mt-1.5 truncate text-[11px] text-[#94A3B8] dark:text-foreground-secondary">
            {t('health.provenanceOf')}: {sourceLabel(source, t)}
          </div>
        ) : null}
      </div>
    </div>
  );
}

function HealthDetail({
  hd,
  onScan,
  scanPending,
}: {
  hd: HealthDevice;
  onScan: () => void;
  scanPending: boolean;
}): React.JSX.Element {
  const { t, i18n } = useTranslation();
  const s = hd.smart;
  const status = s.healthStatus ?? 'unknown';

  // The truthful unsupported state — the disk appears, its reason shows.
  if (s.unsupportedReason) {
    return (
      <div className="rounded-[12px] border border-[#E8EEF7] bg-white p-5 dark:border-border dark:bg-surface">
        <EmptyState
          icon={CircleSlashIcon}
          title={t('health.unsupportedTitle')}
          description={`${t('health.unsupportedBody')} ${s.unsupportedReason}`}
        />
        <div className="mt-3 flex items-center justify-between border-t border-[#E2ECF9] pt-3.5 dark:border-border">
          <span className="text-[12px] text-[#64748B] dark:text-foreground-secondary">
            {hd.device.label}
          </span>
          <button
            type="button"
            onClick={onScan}
            disabled={scanPending}
            className="inline-flex h-8 items-center justify-center rounded-[6px] bg-[#1677FF] px-3.5 text-[12px] font-semibold text-white shadow-2xs transition-all hover:bg-[#0958D9] active:scale-[var(--press-scale)] focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 dark:bg-primary-fill dark:text-primary-foreground dark:hover:bg-primary-fill-hover"
          >
            {t('home.scanAction')}
          </button>
        </div>
      </div>
    );
  }

  const fmtInt = (n: number | null): string | null =>
    n === null ? null : formatInteger(n, i18n.language);
  const attrCount = s.ataAttributes?.length ?? 0;

  return (
    <>
      {/* Telemetry tiles — real values, per-tile provenance, nulls as "—" */}
      <div className="grid grid-cols-2 gap-3.5 lg:grid-cols-4">
        <MetricTile
          label={t('health.temperature')}
          value={fmtInt(s.temperatureC)}
          unit="°C"
          icon={<ThermometerIcon className="size-4" aria-hidden />}
          source={s.provenance['temperatureC']}
          t={t}
        />
        <MetricTile
          label={t('health.powerOnHours')}
          value={fmtInt(s.powerOnHours)}
          unit="h"
          icon={<TimerIcon className="size-4" aria-hidden />}
          source={s.provenance['powerOnHours']}
          t={t}
        />
        <MetricTile
          label={t('health.wear')}
          value={fmtInt(s.wearPercent)}
          unit="%"
          icon={<ZapIcon className="size-4" aria-hidden />}
          source={s.provenance['wearPercent']}
          t={t}
        />
        <MetricTile
          label={t('health.spare')}
          value={fmtInt(s.availableSparePercent)}
          unit="%"
          icon={<ActivityIcon className="size-4" aria-hidden />}
          source={s.provenance['availableSparePercent']}
          t={t}
        />
        <MetricTile
          label={t('health.powerCycles')}
          value={fmtInt(s.powerCycles)}
          icon={<RefreshCcwIcon className="size-4" aria-hidden />}
          source={s.provenance['powerCycles']}
          t={t}
        />
        <MetricTile
          label={t('health.mediaErrors')}
          value={fmtInt(s.mediaErrors)}
          icon={<CircleAlertIcon className="size-4" aria-hidden />}
          source={s.provenance['mediaErrors']}
          t={t}
        />
        <MetricTile
          label={t('health.unsafeShutdowns')}
          value={fmtInt(s.unsafeShutdowns)}
          icon={<CircleSlashIcon className="size-4" aria-hidden />}
          source={s.provenance['unsafeShutdowns']}
          t={t}
        />
        <MetricTile
          label={t('health.dataUnits')}
          value={
            s.dataUnitsRead != null || s.dataUnitsWritten != null
              ? `${formatInteger(Math.round((s.dataUnitsRead ?? 0) * 0.512), i18n.language)} / ${formatInteger(Math.round((s.dataUnitsWritten ?? 0) * 0.512), i18n.language)} GB`
              : null
          }
          icon={<HardDriveIcon className="size-4" aria-hidden />}
          source={s.provenance['dataUnitsRead']}
          t={t}
        />
      </div>

      {/* Header card: identity + status + summary source + scan action */}
      <div
        className={cn(
          'rounded-[12px] border p-5 shadow-[0_2px_12px_rgba(22,119,255,0.04)]',
          status === 'healthy'
            ? 'border-[#DCE8FF] bg-gradient-to-br from-[#F4F8FF] via-white to-[#EEF5FF] dark:border-border dark:from-surface-elevated dark:via-surface dark:to-surface-tint'
            : status === 'warning'
              ? 'border-warning/40 bg-warning-muted/60'
              : status === 'critical'
                ? 'border-danger/40 bg-danger-muted/60'
                : 'border-border bg-surface',
        )}
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <StatusBadge status={status} />
              {s.busType ? (
                <span className="rounded-full bg-[#EBF2FF] px-2.5 py-0.5 text-[11px] font-semibold uppercase text-[#1677FF] dark:bg-surface-tint dark:text-primary">
                  {t('health.busType')}: {s.busType}
                </span>
              ) : null}
              <span className="rounded-full bg-[#F1F5F9] px-2.5 py-0.5 text-[11px] font-medium text-[#64748B] dark:bg-surface-tint dark:text-foreground-secondary">
                {t('health.sourceLabel')}: {sourceLabel(s.source, t)}
              </span>
            </div>
            <div className="mt-1.5 truncate text-[15px] font-bold text-[#1E293B] dark:text-foreground">
              {s.model ?? hd.device.model}
            </div>
            <div className="mt-0.5 font-mono text-[11.5px] text-[#64748B] dark:text-foreground-secondary">
              SN: {s.serial ?? (hd.device.serial || '—')}
              {s.firmware ? ` · FW: ${s.firmware}` : ''}
            </div>
          </div>
          <button
            type="button"
            onClick={onScan}
            disabled={scanPending}
            className="inline-flex h-8 shrink-0 items-center justify-center rounded-[6px] bg-[#1677FF] px-3.5 text-[12px] font-semibold text-white shadow-2xs transition-all hover:bg-[#0958D9] active:scale-[var(--press-scale)] focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 dark:bg-primary-fill dark:text-primary-foreground dark:hover:bg-primary-fill-hover"
          >
            {t('home.scanAction')}
          </button>
        </div>
        {status === 'warning' || status === 'critical' ? (
          <p
            className={cn(
              'mt-3 text-[12px] leading-relaxed',
              status === 'critical'
                ? 'text-[#B91C1C] dark:text-danger'
                : 'text-[#B45309] dark:text-warning',
            )}
          >
            {t('health.cautionNote')}
          </p>
        ) : null}
      </div>

      {/* NVMe health log section (real log fields) */}
      {s.nvmeHealthLog ? (
        <div className="overflow-hidden rounded-[12px] border border-[#E2ECF9] bg-white dark:border-border dark:bg-surface">
          <div className="flex items-center justify-between border-b border-[#E8EEF7] bg-[#F8FAFD] px-5 py-3.5 dark:border-border dark:bg-surface-elevated">
            <div className="flex items-center gap-2.5">
              <CpuIcon className="size-4 text-[#1677FF] dark:text-primary" aria-hidden />
              <h2 className="text-[14px] font-bold text-[#1E293B] dark:text-foreground">
                {t('health.nvmeLog')}
              </h2>
            </div>
            <span className="rounded-full bg-[#EBF2FF] px-2.5 py-0.5 text-[11px] font-semibold text-[#1677FF] dark:bg-surface-tint dark:text-primary">
              {sourceLabel('ioctlNvme', t)}
            </span>
          </div>
          <div className="grid grid-cols-2 gap-x-6 gap-y-2 px-5 py-4 text-[12.5px] sm:grid-cols-3">
            <NvmeRow
              label={t('health.nvmePercentageUsed')}
              value={`${s.nvmeHealthLog.percentageUsed}%`}
            />
            <NvmeRow
              label={t('health.spare')}
              value={`${s.nvmeHealthLog.availableSparePercent}% / ${s.nvmeHealthLog.availableSpareThresholdPercent}%`}
            />
            <NvmeRow
              label={t('health.nvmeCriticalWarning')}
              value={`0x${s.nvmeHealthLog.criticalWarning.toString(16).padStart(2, '0')}`}
            />
            <NvmeRow
              label={t('health.mediaErrors')}
              value={fmtInt(s.nvmeHealthLog.mediaErrors) ?? '—'}
            />
            <NvmeRow
              label={t('health.unsafeShutdowns')}
              value={fmtInt(s.nvmeHealthLog.unsafeShutdowns) ?? '—'}
            />
            <NvmeRow
              label={t('health.errorLogEntries')}
              value={fmtInt(s.nvmeHealthLog.errorInfoLogEntryCount) ?? '—'}
            />
          </div>
          {s.nvmeHealthLog.temperatureSensorsKelvin.some((k) => k != null) ? (
            <div className="flex flex-wrap gap-2 border-t border-[#E8EEF7] px-5 py-3 dark:border-border">
              <span className="text-[11.5px] font-medium text-[#64748B] dark:text-foreground-secondary">
                {t('health.nvmeSensors')}:
              </span>
              {s.nvmeHealthLog.temperatureSensorsKelvin.map((k, i) =>
                k != null ? (
                  <span
                    key={i}
                    className="rounded-full bg-[#F1F5F9] px-2 py-0.5 font-mono text-[11px] text-[#334155] tabular dark:bg-surface-tint dark:text-foreground"
                  >
                    S{i + 1}: {formatInteger(k - 273, i18n.language)} °C
                  </span>
                ) : null,
              )}
            </div>
          ) : null}
        </div>
      ) : null}

      {/* ATA attribute table (verbatim raw values) */}
      {s.ataAttributes && s.ataAttributes.length > 0 ? (
        <div className="overflow-hidden rounded-[12px] border border-[#E2ECF9] bg-white shadow-[0_2px_12px_rgba(22,119,255,0.04)] dark:border-border dark:bg-surface">
          <div className="flex items-center justify-between border-b border-[#E8EEF7] bg-[#F8FAFD] px-5 py-3.5 dark:border-border dark:bg-surface-elevated">
            <div className="flex items-center gap-2.5">
              <HeartPulseIcon className="size-4 text-[#1677FF] dark:text-primary" aria-hidden />
              <h2 className="text-[14px] font-bold text-[#1E293B] dark:text-foreground">
                {t('health.smartTable')}
              </h2>
            </div>
            <div className="flex items-center gap-2">
              <span className="rounded-full bg-[#EBF2FF] px-2.5 py-0.5 text-[11px] font-semibold text-[#1677FF] dark:bg-surface-tint dark:text-primary">
                {sourceLabel('ioctlAta', t)}
              </span>
              <span className="rounded-full bg-[#F1F5F9] px-2.5 py-0.5 text-[11px] font-semibold text-[#64748B] tabular dark:bg-surface-tint dark:text-foreground-secondary">
                {attrCount}
              </span>
            </div>
          </div>
          <Table>
            <TableHeader>
              <TableRow className="border-b border-[#E8EEF7] bg-[#FBFDFF] dark:border-border dark:bg-surface">
                <TableHead className="w-16 pl-5 text-[11.5px] font-semibold text-[#64748B] dark:text-foreground-secondary">
                  {t('health.smartCol.id')}
                </TableHead>
                <TableHead className="text-[11.5px] font-semibold text-[#64748B] dark:text-foreground-secondary">
                  {t('health.smartCol.attribute')}
                </TableHead>
                <TableHead className="w-24 text-right text-[11.5px] font-semibold text-[#64748B] dark:text-foreground-secondary">
                  {t('health.smartCol.current')}
                </TableHead>
                <TableHead className="w-24 text-right text-[11.5px] font-semibold text-[#64748B] dark:text-foreground-secondary">
                  {t('health.smartCol.worst')}
                </TableHead>
                <TableHead className="w-24 text-right text-[11.5px] font-semibold text-[#64748B] dark:text-foreground-secondary">
                  {t('health.smartCol.threshold')}
                </TableHead>
                <TableHead className="w-28 text-right text-[11.5px] font-semibold text-[#64748B] dark:text-foreground-secondary">
                  {t('health.smartCol.raw')}
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {s.ataAttributes.map((a: SmartAtaAttribute) => (
                <TableRow
                  key={a.id}
                  className="border-b border-[#F1F5F9] transition-colors hover:bg-[#F4F8FF] dark:border-border dark:hover:bg-surface-hover"
                >
                  <TableCell className="pl-5 font-mono text-[12px] text-[#64748B] tabular dark:text-foreground-secondary">
                    {String(a.id).padStart(2, '0')}
                  </TableCell>
                  <TableCell className="text-[12.5px] font-medium text-[#1E293B] dark:text-foreground">
                    {a.name ?? `Attribute ${String(a.id).padStart(2, '0')}`}
                  </TableCell>
                  <TableCell className="text-right text-[12.5px] text-[#334155] tabular dark:text-foreground">
                    {a.current ?? '—'}
                  </TableCell>
                  <TableCell className="text-right text-[12.5px] text-[#334155] tabular dark:text-foreground">
                    {a.worst ?? '—'}
                  </TableCell>
                  <TableCell className="text-right text-[12.5px] text-[#64748B] tabular dark:text-foreground-secondary">
                    {a.threshold ?? '—'}
                  </TableCell>
                  <TableCell className="text-right font-mono text-[12px] text-[#334155] tabular dark:text-foreground">
                    {formatInteger(a.raw, i18n.language)}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : null}

      {/* WMI reliability counters section */}
      {s.wmiCounters ? (
        <div className="overflow-hidden rounded-[12px] border border-[#E2ECF9] bg-white dark:border-border dark:bg-surface">
          <div className="flex items-center justify-between border-b border-[#E8EEF7] bg-[#F8FAFD] px-5 py-3.5 dark:border-border dark:bg-surface-elevated">
            <div className="flex items-center gap-2.5">
              <ActivityIcon className="size-4 text-[#1677FF] dark:text-primary" aria-hidden />
              <h2 className="text-[14px] font-bold text-[#1E293B] dark:text-foreground">
                {t('health.wmiCounters')}
              </h2>
            </div>
            <span className="rounded-full bg-[#EBF2FF] px-2.5 py-0.5 text-[11px] font-semibold text-[#1677FF] dark:bg-surface-tint dark:text-primary">
              {sourceLabel('wmi', t)}
            </span>
          </div>
          <div className="grid grid-cols-2 gap-x-6 gap-y-2 px-5 py-4 text-[12.5px] sm:grid-cols-3">
            <NvmeRow
              label={`${t('health.temperature')} max`}
              value={
                s.wmiCounters.temperatureMaxC != null
                  ? `${formatInteger(s.wmiCounters.temperatureMaxC, i18n.language)} °C`
                  : '—'
              }
            />
            <NvmeRow
              label={t('health.readErrors')}
              value={fmtInt(s.wmiCounters.readErrorsUncorrected) ?? '—'}
            />
            <NvmeRow
              label={t('health.writeErrors')}
              value={fmtInt(s.wmiCounters.writeErrorsUncorrected) ?? '—'}
            />
            {s.wmiCounters.manufactureDate ? (
              <NvmeRow label="Manufacture" value={s.wmiCounters.manufactureDate} />
            ) : null}
          </div>
        </div>
      ) : null}
    </>
  );
}

function NvmeRow({ label, value }: { label: string; value: string }): React.JSX.Element {
  return (
    <div className="flex items-baseline justify-between gap-3 border-b border-[#F1F5F9] pb-1.5 dark:border-border">
      <span className="truncate text-[11.5px] text-[#64748B] dark:text-foreground-secondary">
        {label}
      </span>
      <span className="font-mono text-[12.5px] font-medium text-[#1E293B] tabular dark:text-foreground">
        {value}
      </span>
    </div>
  );
}
