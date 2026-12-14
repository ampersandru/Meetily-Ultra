"use client";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Switch } from "@/components/ui/switch";
import { FileText } from "lucide-react";
export function DocumentIndexSettings() {
  const [pdfImages,setPdfImages]=useState(false);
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
    void invoke<boolean>("get_pdf_page_image_settings").then(v=>{if(active)setPdfImages(v);}).catch(e=>{if(active)setError(String(e));});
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
      <div className="flex items-start justify-between gap-4">
        <div><label htmlFor="embed-pdf-page-images" className="text-sm font-medium">Embed PDF page images</label>
          <p className="text-xs text-af-text-3">Adds visual matching alongside extracted PDF text.</p>
          <p className="mt-1 text-xs text-af-text-3">Embeds every PDF page as an image. Missing local vision models download automatically; remote servers must support image embeddings. Reindex existing PDFs to apply.</p>
        </div>
        <Switch id="embed-pdf-page-images" aria-label="Embed PDF page images" checked={pdfImages} disabled={busy||!enabled} onCheckedChange={async value=>{
          setBusy(true);setError("");
          try{await invoke("save_pdf_page_image_settings",{enabled:value});setPdfImages(value);}catch(e){setError(String(e));}finally{setBusy(false);}
        }}/>
      </div>
      <p className="text-xs text-af-text-3">
        Legacy DOC/XLS/PPT and unsupported formats are searchable by filename
        only. Scanned PDFs can use page-image matching when enabled. Remote indexing sends extracted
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
