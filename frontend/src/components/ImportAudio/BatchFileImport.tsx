"use client";
import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
export function BatchFileImport({
  options,
  onQueued,
}: {
  options: Record<string, unknown>;
  onQueued: () => void;
}) {
  const [files, setFiles] = useState<string[]>([]),
    [busy, setBusy] = useState(false);
  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    try {
      await action();
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="space-y-2 rounded-lg border border-af-border p-3">
      <strong className="text-sm">Batch file import</strong>
      <p className="text-xs text-af-text-3">
        Uses the model, language, and speaker options below. Files run one at a
        time; keep the app open. Interrupted imports can be reviewed and
        retried.
      </p>
      <div className="flex flex-wrap gap-2">
        <Button
          size="sm"
          variant="secondary"
          disabled={busy}
          onClick={() =>
            void run(async () => {
              const paths = await invoke<string[]>("select_import_files");
              if (paths.length > 100)
                throw new Error("Choose at most 100 files");
              setFiles(paths);
            })
          }
        >
          Select multiple files
        </Button>
        <Button
          size="sm"
          disabled={busy || !files.length}
          onClick={() =>
            void run(async () => {
              await invoke("start_import_queue", {
                paths: files,
                options,
                retry: false,
              });
              toast.success(`${files.length} files queued`);
              onQueued();
            })
          }
        >
          Queue {files.length || ""} files
        </Button>
      </div>
      {files.length > 0 && (
        <details>
          <summary className="text-xs">Selected files ({files.length})</summary>
          <ul className="max-h-32 overflow-auto text-xs">
            {files.map((p) => (
              <li key={p} className="break-all">
                {p}
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}
