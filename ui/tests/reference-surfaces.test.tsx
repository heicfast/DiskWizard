import { describe, expect, it, afterEach } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { ThemeProvider } from '@/app/theme';
import { TooltipProvider } from '@/components/ui/tooltip';
import { WizardShell } from '@/app/shell';
import { SdCardPage } from '@/features/device-selection/sd-card-page';
import { HealthPage } from '@/features/health/health-page';
import { BackupPage } from '@/features/backup/backup-page';
import { RepairPage } from '@/features/repair/repair-page';
import { LostPartitionPage } from '@/features/lost-partition/lost-partition-page';
import { ActivationDialog } from '@/features/settings-about/activation-dialog';
import '@/i18n';

function wrap(ui: React.ReactElement, initialPath = '/'): ReturnType<typeof render> {
  const qc = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: Infinity } },
  });
  return render(
    <ThemeProvider>
      <QueryClientProvider client={qc}>
        <TooltipProvider>
          <MemoryRouter initialEntries={[initialPath]}>{ui}</MemoryRouter>
        </TooltipProvider>
      </QueryClientProvider>
    </ThemeProvider>,
  );
}

afterEach(() => {
  cleanup();
});

describe('reference UI surfaces and sidebar', () => {
  it('renders the 3-section sidebar and header without any simulator badge', () => {
    wrap(<WizardShell />);
    expect(screen.getByText('DiskWizard')).toBeVisible();
    expect(screen.queryByText(/built-in simulator/i)).toBeNull();
    expect(screen.getByText('Hardware Disk')).toBeVisible();
    expect(screen.getByText('SD Card')).toBeVisible();
    expect(screen.getByText('Disk Health')).toBeVisible();
    expect(screen.getByText('File Repair')).toBeVisible();
    expect(screen.getByText('Lost Partition Rescue')).toBeVisible();
    expect(screen.getByText('Scan Snapshot')).toBeVisible();
  });

  it('does not render any robot/AI mascot icon in the title bar', () => {
    wrap(<WizardShell />);
    expect(screen.queryByRole('button', { name: /recovery assistant/i })).toBeNull();
  });

  it('renders the Activate dialog with Paste bubble, Activate CTA, and Buy a License Now button', async () => {
    wrap(<ActivationDialog open onOpenChange={() => undefined} />);
    expect(await screen.findByRole('dialog', { name: /activate diskwizard/i })).toBeVisible();
    expect(screen.getByText('Paste')).toBeVisible();
    expect(screen.getByRole('button', { name: /^activate$/i })).toBeVisible();
    expect(screen.getByRole('button', { name: /buy a license now/i })).toBeVisible();
  });

  it('renders the SD Card page with SD/MMC/MS PRO row, SDR/SSR/DVR columns, and Search for Lost Data CTA', () => {
    wrap(<SdCardPage />, '/sd-card');
    expect(
      screen.getByRole('heading', {
        name: /connect your memory card to recover lost photos & videos/i,
      }),
    ).toBeVisible();
    expect(screen.getByText('SD/MMC/MS PRO')).toBeVisible();
    expect(screen.getByText('Fix SD card access')).toBeVisible();
    expect(screen.getByText('Photos that open')).toBeVisible();
    expect(screen.getByText('Video that play')).toBeVisible();
    expect(screen.getByRole('button', { name: /show all external devices/i })).toBeVisible();
    expect(screen.getByRole('button', { name: /search for lost data/i })).toBeVisible();
  });

  it('renders the real-data Disk Health page (unified SMART surface)', async () => {
    wrap(<HealthPage />, '/health');
    expect(await screen.findByRole('heading', { name: /disk health/i })).toBeVisible();
    // The disk list renders every device with its truthful status badge
    // (mock connector: WMI-sourced synthetic data, clearly labeled).
    expect(
      await screen.findAllByText(/healthy|warning|critical|unknown/i),
    ).not.toHaveLength(0);
    // Data-source labeling is part of the surface (provenance rule).
    expect(
      await screen.findAllByText(/data source|combined sources/i),
    ).not.toHaveLength(0);
  });

  it('renders File Repair truthfully: real path input, empty queue, no canned samples', () => {
    wrap(<RepairPage />, '/repair');
    expect(
      screen.getByRole('heading', {
        name: /repair corrupted videos, photos and documents/i,
      }),
    ).toBeVisible();
    expect(
      screen.getByText(/type or drop a file path to queue it for repair/i),
    ).toBeVisible();
    // T13: the queue is EMPTY until the user types a real path — the canned
    // 'WinMemoryCleaner' samples are gone, and 'Add Files' is disabled
    // without a path (nothing is faked into the queue).
    const input = screen.getByRole('textbox', { name: /D:\\path\\to\\file.ext/i });
    expect(input).toBeVisible();
    expect(
      screen.getByRole('button', { name: /add files/i }),
    ).toBeDisabled();
  });

  it('renders Lost Partition Rescue: CTA starts the REAL scan (no fake completed step)', async () => {
    wrap(<LostPartitionPage />, '/lost-partition');
    expect(
      await screen.findByRole('heading', { name: /lost partition rescue/i }),
    ).toBeVisible();
    expect(
      screen.getByText(/choose a disk to start searching for lost partition\(s\)/i),
    ).toBeVisible();
    // T13: the CTA triggers the real engine scan — the 'Smart Partition
    // Scan Completed' table is only reachable after a REAL completed scan
    // (navigated to the live scan route), never a local step flip. The
    // mock connector's scan will error (no dev-sd device) or start; either
    // way, the completed heading must NOT appear from the click alone.
    fireEvent.click(screen.getByRole('button', { name: /search for lost partition/i }));
    expect(
      screen.queryByRole('heading', { name: /smart partition scan completed/i }),
    ).not.toBeInTheDocument();
  });

  it('renders Scan Snapshot page', () => {
    wrap(<BackupPage />, '/backup');
    expect(screen.getByRole('heading', { name: /scan snapshot/i })).toBeVisible();
    expect(screen.getByText('Saved Recovery Checkpoints')).toBeVisible();
  });
});
