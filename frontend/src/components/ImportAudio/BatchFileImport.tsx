"use client";
import {isRemoteLibrary} from "@/lib/library-session";
import { useEffect, useState } from "react";
import { invoke } from "@/lib/desktop-api";
import { toast } from "sonner";
import { readImportPreferences, saveImportPreferences, processingDefaults } from "@/lib/import-preferences";
import { Button } from "@/components/ui/button";
export function BatchFileImport({
  options,
  onQueued,
  preselectedPaths = [],
  disabled = false,
  children,
}: {
  options: Record<string, unknown>;
  onQueued: () => void;
  preselectedPaths?: string[];
  disabled?: boolean;
  children?: React.ReactNode;
}) {
  const [saved] = useState(() => readImportPreferences("file", processingDefaults));
  const [files, setFiles] = useState<string[]>([]),
    [busy, setBusy] = useState(false),
    [summary, setSummary] = useState(saved.summary),
    [reindex, setReindex] = useState(saved.reindex),
    [fileDate, setFileDate] = useState(saved.useFileDate),
    [indexVideoFrames,setIndexVideoFrames] = useState(saved.indexVideoFrames);
  useEffect(() => saveImportPreferences("file", {summary,reindex,indexVideoFrames,useFileDate:fileDate}), [summary,reindex,indexVideoFrames,fileDate]);
  const add = (paths: string[]) =>
    setFiles((old) => {
      const next = [...new Set([...old, ...paths])];
      if (next.length > 500) {
        toast.error("Choose at most 500 files per submission");
        return old;
      }
      return next;
    });
  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    try {
      await fn();
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    let active = true;
    if (preselectedPaths.length)
      void invoke<string[]>("expand_import_paths", { paths: preselectedPaths })
        .then((paths) => {
          if (active) add(paths);
        })
        .catch((e) => toast.error(String(e)));
    return () => {
      active = false;
    };
  }, [preselectedPaths]);
  return (
    <section className="min-w-0 max-w-full space-y-3 rounded-lg border border-af-border p-3">
      <strong className="text-sm">Import files</strong>
      <p className="text-xs text-af-text-3">
        Keep adding files or folders, then press Import. Folders include nested
        audio/video files. An active queue accepts additional files.
      </p>
      <div className="flex flex-wrap gap-2">
        <Button
          size="sm"
          variant="secondary"
          disabled={busy}
          onClick={() =>
            void run(async () =>
              add(await invoke<string[]>("select_import_files")),
            )
          }
        >
          Select files
        </Button>
        <Button
          size="sm"
          variant="secondary"
          disabled={busy}
          onClick={() =>
            void run(async () =>
              add(await invoke<string[]>("select_import_folder")),
            )
          }
        >
          Select folders
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={busy || !files.length}
          onClick={() => setFiles([])}
        >
          Clear selection
        </Button>
      </div>
      {children}
      <div className="space-y-2 text-xs">
        <label className="block">
          <input
            type="checkbox"
            checked={summary}
            onChange={(e) => setSummary(e.target.checked)}
          />{" "}
          Generate AI summary, title and action items
        </label>
        <label className="block">
          <input
            type="checkbox"
            checked={reindex}
            onChange={(e) => setReindex(e.target.checked)}
          />{" "}
          Index after transcription / summary
        </label>
        <label className="block">
          <input
            type="checkbox"
            checked={fileDate}
            onChange={(e) => setFileDate(e.target.checked)}
          />{" "}
          Use file creation date as meeting date (modified date if unavailable)
        </label>
        {isRemoteLibrary()?<p>Video frames follow your server Indexing settings.</p>:<label className="block"><input type="checkbox" checked={indexVideoFrames} onChange={e=>setIndexVideoFrames(e.target.checked)}/> Index video frames for videos (enable in Indexing settings first)</label>}
      </div>
      {files.length > 0 && (
        <details open>
          <summary className="text-xs">Selected files ({files.length})</summary>
          <ul className="max-h-32 min-w-0 max-w-full overflow-y-auto overflow-x-hidden text-xs">
            {files.map((p) => (
              <li key={p} className="flex min-w-0 max-w-full gap-2">
                <span className="min-w-0 flex-1 truncate" title={p}>
                  {p.split(/[\\/]/).pop()}
                </span>
                <button
                  aria-label={`Remove ${p}`}
                  onClick={() => setFiles((old) => old.filter((x) => x !== p))}
                >
                  ×
                </button>
              </li>
            ))}
          </ul>
        </details>
      )}
      <Button
        size="sm"
        disabled={disabled || busy || !files.length}
        onClick={() =>
          void run(async () => {
            await invoke("start_import_queue", {
              paths: files,
              options: { ...options, summary, reindex, indexVideoFrames:isRemoteLibrary()?false:indexVideoFrames, useFileDate: fileDate },
              retry: false,
            });
            toast.success(`${files.length} files submitted`);
            setFiles([]);
            onQueued();
          })
        }
      >
        Import {files.length || ""} files
      </Button>
    </section>
  );
}
