import { describe, expect, test } from 'bun:test';
import { computeStorageMetrics, formatStorageBytes } from '../src/components/server/ServerStorageUsage';

describe('ServerStorageUsage formatters', () => {
  test('formats byte sizes across binary units and guards invalid values', () => {
    expect(formatStorageBytes(0)).toBe('0 B');
    expect(formatStorageBytes(-10)).toBe('0 B');
    expect(formatStorageBytes(512)).toBe('512 B');
    expect(formatStorageBytes(1024)).toBe('1.0 KiB');
    expect(formatStorageBytes(1536 * 1024)).toBe('1.5 MiB');
    expect(formatStorageBytes(50 * 1024 * 1024 * 1024)).toBe('50.0 GiB');
  });

  test('computes quota percentages and warning thresholds', () => {
    const quota = 50 * 1024 * 1024 * 1024;
    expect(
      computeStorageMetrics({
        reserved_bytes: 0,
        uploaded_bytes: 0,
        pending_bytes: 0,
        trashed_bytes: 0,
        quota_bytes: quota,
      }),
    ).toEqual({ percent: 0, clampedPercent: 0, warning: 'none' });

    const warn = computeStorageMetrics({
      reserved_bytes: Math.round(quota * 0.85),
      uploaded_bytes: Math.round(quota * 0.85),
      pending_bytes: 0,
      trashed_bytes: 0,
      quota_bytes: quota,
    });
    expect(warn.warning).toBe('warning');
    expect(Math.round(warn.percent)).toBe(85);

    const critical = computeStorageMetrics({
      reserved_bytes: Math.round(quota * 0.98),
      uploaded_bytes: Math.round(quota * 0.9),
      pending_bytes: Math.round(quota * 0.08),
      trashed_bytes: 0,
      quota_bytes: quota,
    });
    expect(critical.warning).toBe('critical');
    expect(critical.clampedPercent).toBeLessThanOrEqual(100);
  });
});

test('lowering quota to zero keeps existing reserved data visible as over quota',()=>{expect(computeStorageMetrics({reserved_bytes:32,uploaded_bytes:0,pending_bytes:32,trashed_bytes:0,quota_bytes:0}).warning).toBe('critical');});
