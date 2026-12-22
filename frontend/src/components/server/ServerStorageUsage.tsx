'use client';

import { useCallback, useEffect, useRef, useState } from 'react';

export interface StorageUsage {
  reserved_bytes: number;
  uploaded_bytes: number;
  pending_bytes: number;
  trashed_bytes: number;
  quota_bytes: number;
  recordings_bytes?:number;
  attachments_bytes?:number;
  other_files_bytes?:number;
}

export type StorageWarningLevel = 'none' | 'warning' | 'critical';

export function formatStorageBytes(bytes: number): string {
  const safe = Number.isFinite(bytes) && bytes > 0 ? bytes : 0;
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  let value = safe;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return index === 0 ? `${Math.round(value)} B` : `${value.toFixed(value >= 100 ? 0 : 1)} ${units[index]}`;
}

export function computeStorageMetrics(usage: StorageUsage): {
  percent: number;
  clampedPercent: number;
  warning: StorageWarningLevel;
} {
  if(usage.quota_bytes===0&&usage.reserved_bytes>0)return {percent:100,clampedPercent:100,warning:'critical'};
  if (!Number.isFinite(usage.quota_bytes) || usage.quota_bytes <= 0) {
    return { percent: 0, clampedPercent: 0, warning: 'none' };
  }
  const reserved = Math.max(0, usage.reserved_bytes);
  const percent = (reserved / usage.quota_bytes) * 100;
  const clampedPercent = Math.min(100, Math.max(0, percent));
  const warning: StorageWarningLevel = percent >= 95 ? 'critical' : percent >= 80 ? 'warning' : 'none';
  return { percent, clampedPercent, warning };
}

export function ServerStorageUsage({
  request,
}: {
  request: <T>(path: string, method?: string, body?: unknown) => Promise<T>;
}) {
  const [usage, setUsage] = useState<StorageUsage | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  const generation=useRef(0);
  const refresh = useCallback(async () => {
    const own=++generation.current;
    setBusy(true);
    setError('');
    try {
      const next = await request<StorageUsage>('api/v1/storage-usage');
      if(own===generation.current)setUsage(next);
    } catch (err) {
      if(own===generation.current)setError(String(err));
    } finally {
      if(own===generation.current)setBusy(false);
    }
  }, [request]);

  useEffect(() => {
    setUsage(null);
    void refresh();
    return ()=>{generation.current++;};
  }, [refresh]);

  const metrics = usage ? computeStorageMetrics(usage) : null;

  return (
    <section className="space-y-3 rounded-xl border border-af-border p-5">
      <div className="flex items-center justify-between gap-3">
        <div>
          <h3 className="font-medium">Account storage</h3>
          <p className="text-xs text-af-text-3">
            Quota reserved by your meetings, group attachments, incomplete uploads, and trashed items.
          </p>
        </div>
        <button
          type="button"
          disabled={busy}
          onClick={() => void refresh()}
          className="rounded border border-af-border px-3 py-1.5 text-sm"
        >
          {busy ? 'Refreshing…' : 'Refresh'}
        </button>
      </div>

      {usage?.quota_bytes===0&&<p role="status" className="text-sm text-af-text-3">New storage reservations are disabled for this account. Existing files are retained.</p>}
      {usage && metrics && (
        <div className="space-y-3">
          <div className="flex items-baseline justify-between gap-2 text-sm">
            <span className="font-medium">
              {formatStorageBytes(usage.reserved_bytes)} / {formatStorageBytes(usage.quota_bytes)} reserved
            </span>
            <span className="text-xs text-af-text-3">{metrics.percent.toFixed(1)}%</span>
          </div>
          <div className="h-2 w-full overflow-hidden rounded-full bg-af-panel-2">
            <div
              className={`h-full transition-all ${
                metrics.warning === 'critical'
                  ? 'bg-red-500'
                  : metrics.warning === 'warning'
                    ? 'bg-amber-500'
                    : 'bg-af-accent'
              }`}
              style={{ width: `${metrics.clampedPercent}%` }}
            />
          </div>
          {metrics.warning !== 'none' && (
            <p role="alert" className="text-xs text-amber-500">
              {metrics.warning === 'critical'
                ? 'Account storage quota is nearly full; new uploads may be rejected.'
                : 'Account storage usage is above 80% of your quota.'}
            </p>
          )}
          {usage.recordings_bytes!==undefined&&<dl className="grid grid-cols-3 gap-3 text-xs">{[['Recordings',usage.recordings_bytes],['Attachments',usage.attachments_bytes],['Other files',usage.other_files_bytes]].map(([label,bytes])=><div key={String(label)} className="rounded-lg border border-af-border p-2.5"><dt className="text-af-text-3">{label}</dt><dd className="mt-1 font-medium">{formatStorageBytes(Number(bytes??0))}</dd></div>)}</dl>}
          <dl className="grid grid-cols-3 gap-3 text-xs">
            <div className="rounded-lg border border-af-border p-2.5">
              <dt className="text-af-text-3">Uploaded</dt>
              <dd className="mt-1 font-medium">{formatStorageBytes(usage.uploaded_bytes)}</dd>
            </div>
            <div className="rounded-lg border border-af-border p-2.5">
              <dt className="text-af-text-3">Pending uploads</dt>
              <dd className="mt-1 font-medium">{formatStorageBytes(usage.pending_bytes)}</dd>
            </div>
            <div className="rounded-lg border border-af-border p-2.5">
              <dt className="text-af-text-3">In trash</dt>
              <dd className="mt-1 font-medium">{formatStorageBytes(usage.trashed_bytes)}</dd>
            </div>
          </dl>
        </div>
      )}

      <p className="text-xs text-af-text-3">
        Trashed meetings and incomplete uploads still count toward your account quota. File categories include reserved uploads. Shared server models and database overhead are outside this account file quota.
      </p>
      {error && <p role="alert" className="text-xs text-red-500">{error}</p>}
    </section>
  );
}
