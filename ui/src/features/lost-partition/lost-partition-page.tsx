import * as React from 'react';
import { useNavigate } from 'react-router';
import { useTranslation } from 'react-i18next';
import { HardDriveIcon, InfoIcon, RefreshCcwIcon, UsbIcon } from 'lucide-react';
import { useDevices, useRefreshDevices } from '@/queries/devices';
import { useStartScan } from '@/queries/scan';
import { formatBytes } from '@/lib/format';
import { cn } from '@/lib/utils';
import { EmptyState } from '@/components/ui/empty-state';
import { Skeleton } from '@/components/ui/skeleton';
import { toast } from 'sonner';

/**
 * Lost Partition page — REAL surface: the disk list is the engine's actual
 * enumeration, each card's segments are the volumes the partition walk
 * really found on that disk, and the CTA starts a real whole-disk scan of
 * the selected device (navigating to the live scan page). The former
 * "Smart Partition Scan Completed" step (canned RESCUE_DISK_SPECS, invented
 * partition tables, a fabricated found-partitions table) is REMOVED —
 * never a faked surface. Deep scan (finding volumes whose partition
 * entries are gone) is a precisely-scoped deferral (docs/ROADMAP.md) and
 * the page says so where the old fake results were.
 */
export function LostPartitionPage(): React.JSX.Element {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const devicesQuery = useDevices();
  const refresh = useRefreshDevices();
  const startScan = useStartScan();

  const [selectedId, setSelectedId] = React.useState<string | null>(null);
  const [showInfoTip, setShowInfoTip] = React.useState(true);

  const disks = (devicesQuery.data ?? []).filter(
    (d) => d.kind !== 'virtual' && d.canScanWholeDisk,
  );
  const selected = disks.find((d) => d.id === selectedId) ?? disks[0] ?? null;

  // Real scan of the whole selected disk — no fabricated fallback ids: if
  // the device is not enumerated the scan is not started, the error shows.
  const beginDataRecovery = (targetDiskId: string): void => {
    startScan.mutate(
      { targetId: targetDiskId },
      {
        onSuccess: ({ scanId }) => {
          void navigate(`/scan/${targetDiskId}/live?scanId=${scanId}`);
        },
        onError: (err) => {
          const reasonKey = (err as { reasonKey?: string }).reasonKey;
          if (reasonKey) toast.error(t(reasonKey));
          else toast.error(err instanceof Error ? err.message : String(err));
        },
      },
    );
  };

  return (
    <div className="flex h-full min-h-0 flex-col overflow-y-auto px-8 py-6">
      {/* Header */}
      <div>
        <div className="flex items-center justify-between gap-4">
          <h1 className="text-[20px] font-bold tracking-tight text-[#1E293B] dark:text-foreground">
            {t('lostPartition.title')}
          </h1>
          <button
            type="button"
            onClick={() => void refresh.mutate()}
            aria-label={t('home.refreshDevices')}
            title={t('home.refreshDevices')}
            className="inline-flex size-8 items-center justify-center rounded-[6px] bg-[#DCE7F9] text-[#1E293B] transition-colors hover:bg-[#C8DAF5] dark:bg-surface-elevated dark:text-foreground"
          >
            <RefreshCcwIcon className="size-4" aria-hidden />
          </button>
        </div>
        <p className="mt-1 text-[13px] text-[#64748B] dark:text-foreground-secondary">
          {t('lostPartition.subtitle')}
        </p>
      </div>

      {showInfoTip ? (
        <div className="mt-4 flex items-start gap-2.5 rounded-[8px] border border-[#BFD7FF] bg-[#F0F6FF] px-4 py-3 dark:border-primary/30 dark:bg-surface-tint">
          <InfoIcon
            className="mt-0.5 size-4 shrink-0 text-[#1677FF] dark:text-primary"
            aria-hidden
          />
          <p className="min-w-0 flex-1 text-[12.5px] leading-relaxed text-[#475569] dark:text-foreground-secondary">
            {t('lostPartition.realScanNote')}
          </p>
          <button
            type="button"
            onClick={() => setShowInfoTip(false)}
            aria-label={t('common.dismiss')}
            className="shrink-0 text-[#64748B] hover:text-[#1E293B] dark:text-foreground-secondary"
          >
            <span aria-hidden>×</span>
          </button>
        </div>
      ) : null}

      {/* Real disk cards: engine enumeration + the volumes the partition
          walk actually found on each disk */}
      <div
        role="radiogroup"
        aria-label={t('lostPartition.diskList')}
        className="mt-5 space-y-3.5"
      >
        {devicesQuery.isLoading ? (
          <div className="space-y-3">
            <Skeleton className="h-20" />
            <Skeleton className="h-20" />
          </div>
        ) : disks.length === 0 ? (
          <EmptyState
            icon={HardDriveIcon}
            title={t('home.emptyTitle')}
            description={t('home.emptyBody')}
            actionLabel={t('home.refreshDevices')}
            onAction={() => void refresh.mutate()}
          />
        ) : (
          disks.map((d) => {
            const isSelected = selected?.id === d.id;
            return (
              <div
                key={d.id}
                role="radio"
                aria-checked={isSelected}
                tabIndex={0}
                onClick={() => setSelectedId(d.id)}
                onDoubleClick={() => beginDataRecovery(d.id)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelectedId(d.id);
                  }
                }}
                className={cn(
                  'cursor-pointer rounded-[10px] border-2 px-4 py-3 transition-all outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  isSelected
                    ? 'border-[#1677FF] bg-[#E8F1FF] dark:border-primary dark:bg-surface-selected'
                    : 'border-transparent bg-[#F4F7FC] hover:border-[#BFDBFE] hover:bg-[#EDF4FF] dark:bg-surface-elevated dark:hover:border-primary/50',
                )}
              >
                <div className="mb-2 flex items-center justify-between gap-2">
                  <span className="truncate text-[12.5px] font-medium text-[#475569] dark:text-foreground-secondary">
                    {d.label} — {d.model} · {formatBytes(d.capacity.totalBytes, i18n.language)}
                  </span>
                  {d.kind === 'usb' ? (
                    <UsbIcon
                      className="size-4 text-[#1677FF] dark:text-primary"
                      strokeWidth={1.75}
                      aria-hidden
                    />
                  ) : (
                    <HardDriveIcon
                      className="size-4 text-[#64748B] dark:text-foreground-secondary"
                      strokeWidth={1.75}
                      aria-hidden
                    />
                  )}
                </div>

                {d.volumes.length > 0 ? (
                  <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
                    {d.volumes.map((v) => (
                      <div
                        key={v.id}
                        className="rounded-[6px] border border-[#E2ECF9] bg-white px-3 py-2.5 dark:border-border dark:bg-surface"
                      >
                        <div className="flex items-center gap-1.5 text-[12.5px] font-bold text-[#1E293B] dark:text-foreground">
                          <span className="truncate">{v.label}</span>
                        </div>
                        <div className="mt-0.5 text-[11.5px] text-[#64748B] tabular dark:text-foreground-secondary">
                          {formatBytes(v.capacity.totalBytes, i18n.language)}
                          {v.fs !== 'unknown' ? ` · ${v.fs.toUpperCase()}` : ''}
                        </div>
                      </div>
                    ))}
                  </div>
                ) : (
                  <p className="text-[12.5px] text-[#64748B] dark:text-foreground-secondary">
                    {t('lostPartition.noVolumesDetected')}
                  </p>
                )}
              </div>
            );
          })
        )}
      </div>

      {/* Footer: real whole-disk scan CTA */}
      <div className="mt-5 flex flex-wrap items-center justify-between gap-4 pt-2">
        <div className="text-[13px] text-[#64748B] dark:text-foreground-secondary">
          <span>{t('lostPartition.needRecoverFiles')}</span>
          <button
            type="button"
            onClick={() => void navigate('/')}
            className="font-medium text-[#1677FF] underline decoration-[#1677FF]/60 underline-offset-2 hover:text-[#0958D9] dark:text-primary"
          >
            {t('lostPartition.goToHardwareDisk')}
          </button>
        </div>

        <button
          type="button"
          disabled={!selected || startScan.isPending}
          onClick={() => selected && beginDataRecovery(selected.id)}
          className="inline-flex h-10 min-w-[204px] items-center justify-center rounded-[8px] bg-[#1677FF] px-6 text-[13.5px] font-semibold text-white shadow-xs transition-all hover:bg-[#0958D9] active:scale-[var(--press-scale)] focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 dark:bg-primary dark:text-primary-foreground dark:hover:bg-primary-hover"
        >
          {startScan.isPending ? t('scan.starting') : t('lostPartition.searchForLostPartition')}
        </button>
      </div>
    </div>
  );
}
