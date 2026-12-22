'use client';
import { useEffect, useState } from 'react';
import { invoke } from '@/lib/desktop-api';
import {isRemoteLibrary} from '@/lib/library-session';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
type Status = {
  running: boolean;
  entries: Array<{ meetingId: string; stage: string; error: string | null }>;
};
export function BatchActionsDialog({
  open,
  onOpenChange,
  meetingIds,
  meetingTitles = {},
}: {
  open: boolean;
  onOpenChange: (value: boolean) => void;
  meetingIds: string[];
  meetingTitles?: Record<string, string>;
}) {
  const [options, setOptions] = useState({
    transcribe: false,
    speakers: false,
    summary: false,
    reindex: false,
    compress: false,
  });
  const [status, setStatus] = useState<Status | null>(null);
  const [starting, setStarting] = useState(false);
  useEffect(() => {
    if (!open) return;
    let active = true;
    const refresh = () =>
      void invoke<Status>('get_meeting_batch_status')
        .then((s) => {
          if (active) setStatus(s);
        })
        .catch(() => {});
    refresh();
    const timer = setInterval(refresh, 1000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [open]);
  const start = async () => {
    setStarting(true);
    try {
      await invoke('start_meeting_batch', { meetingIds, options });
      setStatus(await invoke<Status>('get_meeting_batch_status'));
      toast.success(isRemoteLibrary()?'Batch saved on the server. It continues after closing this client.':'Batch started. Keep Meetily Ultra open while it runs.');
    } catch (error) {
      toast.error(String(error));
    } finally {
      setStarting(false);
    }
  };
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>Batch Actions</DialogTitle>
          <DialogDescription>
            Process {meetingIds.length} selected meetings in order using your
            saved model settings. Existing transcripts and summaries are
            replaced by successful passes.
          </DialogDescription>
        </DialogHeader>
        <div className="space-y-3">
          {(
            [
              ['transcribe', 'Post-call transcribe'],
              ['speakers', isRemoteLibrary()?'Match names using server voice profiles':'Re-identify speakers'],
              ['summary', 'Rerun AI summary + recreate action items'],
              ['reindex', 'Reindex selected meetings'],
              ['compress', 'Compress Audio using saved Opus settings'],
            ] as const
          ).map(([key, label]) => (
            <label key={key} className="flex items-center gap-3 text-sm">
              <input
                type="checkbox"
                checked={options[key]}
                disabled={!!status?.running}
                onChange={(e) =>
                  setOptions({ ...options, [key]: e.target.checked })
                }
              />
              {label}
            </label>
          ))}
        </div>
        <p className="text-xs text-af-text-3">
          Runs transcription, speakers, summary, search indexing, then audio compression. Edited or completed action
          items are kept. Closing this dialog does not stop the batch.
        </p>
        {status && status.entries.length > 0 && (
          <div
            role="status"
            className="max-h-48 space-y-2 overflow-auto text-xs"
          >
            {status.entries.map((row) => (
              <p key={`${row.meetingId}:${row.stage}`}>
                <span className="font-medium">{meetingTitles[row.meetingId] || 'Meeting'}</span>:{' '}
                {row.stage}
                {row.error ? ` — ${row.error}` : ''}
              </p>
            ))}
          </div>
        )}
        <DialogFooter>
          <Button variant="secondary" onClick={() => onOpenChange(false)}>
            Close
          </Button>
          <Button
            onClick={() => void start()}
            disabled={
              starting ||
              !!status?.running ||
              !Object.values(options).some(Boolean)
            }
          >
            {status?.running ? 'Batch running…' : 'Run batch'}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
