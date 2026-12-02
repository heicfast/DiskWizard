import { useQuery, useQueryClient } from '@tanstack/react-query';
import { connector } from '@/connector';
import { queryKeys } from './client';
import type { HealthDevice, SmartData } from '@/connector/contract';

export function useHealth(deviceId: string | null) {
  return useQuery({
    queryKey: queryKeys.health(deviceId ?? 'none'),
    queryFn: () => connector.health.getHealth(deviceId!),
    enabled: deviceId !== null,
    staleTime: 60_000,
    retry: false,
  });
}

/**
 * The unified SMART surface: every physical disk with its current
 * SmartData (fields may be null). One round trip powers the disk list
 * AND the detail view — the Disk Health page's single source of truth.
 */
export function useHealthDevices() {
  return useQuery({
    queryKey: ['health-devices'],
    queryFn: async (): Promise<readonly HealthDevice[]> =>
      connector.health.listHealthDevices(),
    // 60s matches the legacy health staleTime — a sane on-demand
    // cadence (the reference product's health surface is refresh-button
    // driven; SMART counters move on the scale of hours). Documented in
    // worklog/SMART-PLAN.md §5.
    staleTime: 60_000,
    retry: false,
  });
}

/** Per-device refresh invalidation for the refresh button. */
export function useInvalidateHealth() {
  const qc = useQueryClient();
  return () => {
    void qc.invalidateQueries({ queryKey: ['health-devices'] });
    void qc.invalidateQueries({ queryKey: ['health'] });
  };
}

export type { HealthDevice, SmartData };
