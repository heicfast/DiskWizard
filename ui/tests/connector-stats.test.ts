import { describe, expect, it } from 'vitest';
import { MockConnector } from '@/connector/mock/mock-connector';
import type { ResultsFilter, RecoverySelection } from '@/connector/contract';

const BASE_FILTER: ResultsFilter = {
  nodeId: null,
  treeMode: 'path',
  search: null,
  categories: null,
  dateFrom: null,
  dateTo: null,
  sizeMinBytes: null,
  sizeMaxBytes: null,
  extensions: null,
  origins: null,
  hideEmptyFiles: false,
};

async function scanStandard(): Promise<{ c: MockConnector; scanId: string }> {
  const c = new MockConnector();
  const target = (await c.devices.listDevices())[0]?.volumes[0]?.id ?? '';
  const { scanId } = await c.scan.startScan({ targetId: target });
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('scan did not finish')), 120_000);
    const stop = c.scan.onScanProgress(scanId, (e) => {
      if (e.status === 'completed' || e.status === 'failed' || e.status === 'cancelled') {
        clearTimeout(timer);
        stop();
        resolve();
      }
    });
  });
  return { c, scanId };
}

describe('getResultsStats (the engine-selection-stats surface)', () => {
  it('nodes mode: exact count + bytes for the listed ids (files only)', async () => {
    const { c, scanId } = await scanStandard();
    const page = await c.results.queryResults(
      scanId,
      BASE_FILTER,
      { field: 'name', direction: 'asc' },
      { offset: 0, limit: 50 },
    );
    const files = page.nodes.filter((n) => n.kind === 'file');
    expect(files.length).toBeGreaterThan(4);
    const ids = files.map((n) => n.id);
    const stats = await c.results.getResultsStats(scanId, { kind: 'nodes', nodeIds: ids });
    expect(stats.count).toBe(ids.length);
    expect(stats.totalBytes).toBe(files.reduce((acc, n) => acc + n.sizeBytes, 0));
  }, 120_000);

  it('all mode: matches the full filtered set (files only), not a page slice', async () => {
    const { c, scanId } = await scanStandard();
    // One big page = the whole simulated result set (in-memory simulator).
    const page = await c.results.queryResults(
      scanId,
      BASE_FILTER,
      { field: 'name', direction: 'asc' },
      { offset: 0, limit: 500_000 },
    );
    const files = page.nodes.filter((n) => n.kind === 'file');
    expect(files.length).toBeGreaterThan(1000);
    const stats = await c.results.getResultsStats(scanId, { kind: 'all', filter: BASE_FILTER });
    expect(stats.count).toBe(files.length);
    expect(stats.totalBytes).toBe(files.reduce((acc, n) => acc + n.sizeBytes, 0));
  }, 120_000);

  it('all mode honors excludeIds (the all+exclusions semantics the engine now shares)', async () => {
    const { c, scanId } = await scanStandard();
    const page = await c.results.queryResults(
      scanId,
      BASE_FILTER,
      { field: 'name', direction: 'asc' },
      { offset: 0, limit: 500_000 },
    );
    const files = page.nodes.filter((n) => n.kind === 'file');
    const excluded = files.slice(0, 2).map((n) => n.id);
    const stats = await c.results.getResultsStats(scanId, {
      kind: 'all',
      filter: BASE_FILTER,
      excludeIds: excluded,
    });
    expect(stats.count).toBe(files.length - 2);
    expect(stats.totalBytes).toBe(files.slice(2).reduce((acc, n) => acc + n.sizeBytes, 0));
  }, 120_000);

  it('selection payload serializes excludeIds on the wire (the Rust serde rename)', () => {
    const sel: RecoverySelection = { kind: 'all', filter: BASE_FILTER, excludeIds: ['mft-42'] };
    const wire = JSON.parse(JSON.stringify(sel)) as Record<string, unknown>;
    expect(Array.isArray(wire.excludeIds)).toBe(true);
    expect(wire.excludeIds).toEqual(['mft-42']);
  });
});
