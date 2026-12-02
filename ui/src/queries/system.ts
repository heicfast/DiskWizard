import { useMutation, useQuery } from '@tanstack/react-query';
import { connector } from '@/connector';
import { queryKeys } from './client';

export function useAppInfo() {
  return useQuery({
    queryKey: queryKeys.appInfo,
    queryFn: () => connector.system.getAppInfo(),
    staleTime: Infinity,
  });
}

export function useDriverStatus() {
  return useQuery({
    queryKey: queryKeys.driverStatus,
    queryFn: () => connector.system.getDriverStatus(),
    staleTime: Infinity,
  });
}

export function useMountPoints() {
  return useQuery({
    queryKey: queryKeys.mounts,
    queryFn: () => connector.system.listMountPoints(),
    staleTime: 30_000,
  });
}

/** `sourceDeviceId` is the scan TARGET (device or volume id) — the
 *  connector resolves volumes to their owning device for the overlap
 *  refusal (same-volume writes are a hard block, architecture/04 §7.3). */
export function useValidateDestination(sourceDeviceId: string | null) {
  return useMutation({
    mutationFn: (input: { path: string; neededBytes: number }) =>
      connector.system.validateDestination(input.path, sourceDeviceId ?? '', input.neededBytes),
  });
}

export function usePickDirectory() {
  return useMutation({
    mutationFn: (hint?: { volumeId?: string | null; excludeDeviceId?: string | null }) =>
      connector.system.pickDirectory(hint),
  });
}

/**
 * Real directory listing for the folder picker: children of the volume root
 * (or a subpath) read from the engine's MFT directory tree. Imperative on
 * purpose — the picker loads per-interaction, not as cached query state.
 * (Moved out of home-page: only the query layer imports the connector.)
 */
export function fetchVolumeDirectories(
  volumeId: string,
  parentRel: string,
): Promise<readonly string[]> {
  return connector.system.listVolumeDirectories(volumeId, parentRel);
}
