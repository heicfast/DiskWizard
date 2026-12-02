import { useInfiniteQuery, useQuery } from '@tanstack/react-query';
import { connector } from '@/connector';
import type {
  RecoverySelection,
  ResultNode,
  ResultTreeMode,
  ResultsFilter,
  SortDirection,
  SortField,
} from '@/connector/contract';
import { queryKeys } from './client';

export const RESULTS_PAGE_SIZE = 200;

export function filterKeyOf(filter: ResultsFilter): string {
  return JSON.stringify(filter);
}

export function sortKeyOf(sort: { field: SortField; direction: SortDirection }): string {
  return `${sort.field}:${sort.direction}`;
}

export function useResultTree(
  scanId: string | null,
  parentId: string | null,
  mode: ResultTreeMode,
) {
  return useQuery({
    queryKey: queryKeys.tree(scanId ?? 'none', parentId, mode),
    queryFn: () => connector.results.getResultTree(scanId!, parentId, mode),
    enabled: scanId !== null,
    staleTime: 10_000,
  });
}

export function useResultsPages(
  scanId: string | null,
  filter: ResultsFilter,
  sort: { field: SortField; direction: SortDirection },
) {
  const fk = filterKeyOf(filter);
  const sk = sortKeyOf(sort);
  return useInfiniteQuery({
    queryKey: queryKeys.results(scanId ?? 'none', fk, sk),
    queryFn: ({ pageParam }) =>
      connector.results.queryResults(scanId!, filter, sort, {
        offset: pageParam,
        limit: RESULTS_PAGE_SIZE,
      }),
    initialPageParam: 0,
    getNextPageParam: (lastPage) => {
      const next = lastPage.offset + lastPage.pageSize;
      return next < lastPage.total ? next : undefined;
    },
    enabled: scanId !== null,
  });
}

/** Filtered-total count — select-all semantics + recover-all sizing. */
export function useCountResults(scanId: string | null, filter: ResultsFilter, enabled = true) {
  const fk = filterKeyOf(filter);
  return useQuery({
    queryKey: queryKeys.count(scanId ?? 'none', fk),
    queryFn: () => connector.results.countResults(scanId!, filter),
    enabled: scanId !== null && enabled,
    staleTime: 5_000,
  });
}

/** Engine-computed selection statistics: exact count + byte total (the
 *  neededBytes / selected-bytes source — never a client estimate). */
export function useResultsStats(scanId: string | null, selection: RecoverySelection | null) {
  const key = selection ? `${selection.kind}:${JSON.stringify(selection)}` : 'none';
  return useQuery({
    queryKey: ['scan', scanId ?? 'none', 'stats', key] as const,
    queryFn: () => connector.results.getResultsStats(scanId!, selection!),
    enabled: scanId !== null && selection !== null,
    staleTime: 5_000,
  });
}

export function useNodeDetail(scanId: string | null, nodeId: string | null) {
  return useQuery({
    queryKey: queryKeys.nodeDetail(scanId ?? 'none', nodeId ?? 'none'),
    queryFn: () => connector.results.getNodeDetail(scanId!, nodeId!),
    enabled: scanId !== null && nodeId !== null,
  });
}

export function useThumbnail(scanId: string | null, nodeId: string | null, enabled: boolean) {
  return useQuery({
    queryKey: queryKeys.thumbnail(scanId ?? 'none', nodeId ?? 'none'),
    queryFn: () => connector.preview.getThumbnail(scanId!, nodeId!),
    enabled: scanId !== null && nodeId !== null && enabled,
    staleTime: Infinity,
  });
}

/**
 * Smart-select resolution over the FULL filtered set (engine-sorted by
 * confidence, capped): pages through queryResults until the set is covered
 * or the cap is hit. Lived in the results explorer before — moved here so
 * only the query layer talks to the connector (arch rule A1).
 */
export async function fetchSmartSelectPage(
  scanId: string,
  filter: ResultsFilter,
  offset: number,
): Promise<{ nodes: readonly ResultNode[]; total: number }> {
  const page = await connector.results.queryResults(
    scanId,
    filter,
    { field: 'confidence', direction: 'desc' },
    { offset, limit: 200 },
  );
  return { nodes: page.nodes, total: page.total };
}

/**
 * Engine-side smart select (smart_selection): the best file per name over
 * the full filtered set. Query-layer wrapper so pages never import the
 * connector directly (arch rule A1).
 */
export function smartSelection(
  scanId: string,
  filter: ResultsFilter,
): Promise<readonly string[]> {
  return connector.results.smartSelection(scanId, filter);
}
