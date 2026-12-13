"use client";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Switch } from "@/components/ui/switch";
import { FileText } from "lucide-react";
export function DocumentIndexSettings() {
  const [enabled, setEnabled] = useState(false),
    [busy, setBusy] = useState(false),
    [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    void invoke<boolean>("get_document_index_settings")
      .then((v) => {
        if (active) setEnabled(v);
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, []);
  return (
    <section className="space-y-3 rounded-2xl border border-af-border bg-af-panel p-5">
      <div className="flex items-center justify-between gap-4">
        <h3 className="flex items-center gap-2 font-medium">
          <FileText size={17} />
          Document Indexing
        </h3>
        <Switch
          aria-label="Index document attachments"
          checked={enabled}
          disabled={busy}
          onCheckedChange={async (value) => {
            setBusy(true);
            setError("");
            try {
              await invoke("save_document_index_settings", { enabled: value });
              setEnabled(value);
            } catch (e) {
              setError(String(e));
            } finally {
              setBusy(false);
            }
          }}
        />
      </div>
      <p className="text-xs text-af-text-3">
        Index PDF pages, DOCX text, PPTX slides, XLSX worksheets and text
        attachments in meetings and groups. Parsers are included; missing local
        embedding models download automatically when enabled. New attachments
        index automatically. Images and videos use the Image and Video Indexing
        options above.
      </p>
      <p className="text-xs text-af-text-3">
        Legacy DOC/XLS/PPT and unsupported formats are searchable by filename
        only. Scanned PDFs need searchable text. Remote indexing sends extracted
        content to your configured embedding server.
      </p>
      {busy && (
        <p role="status" className="text-xs">
          Preparing document indexing…
        </p>
      )}
      {error && (
        <p role="alert" className="text-xs text-red-600">
          {error}
        </p>
      )}
    </section>
  );
}
