"use client";
import { AttachmentPreview } from "./AttachmentPreview";
import {librarySession} from "@/lib/library-session";
import {serverApi} from "@/lib/server-api";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke, convertFileSrc } from "@/lib/desktop-api";
import { useSearchParams } from "next/navigation";
import Link from "next/link";
import {
  Paperclip,
  Upload,
  RefreshCw,
  Trash2,
  ExternalLink,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
export type Attachment = {
  id: string;
  meetingId: string | null;
  groupId: string | null;
  filename: string;
  kind: string;
  sizeBytes: number;
  aiEnabled: boolean;
  status: string;
  error?: string | null;
  indexedAt?: number;
  meetingTitle?: string | null;
};
type Chunk = {
  id: string;
  location: string;
  text: string;
  time: number | null;
  preview: boolean;
  filename_only?: boolean;
};
type Details = { attachment: Attachment; path: string; chunks: Chunk[]; incompleteCoverage?:boolean; embeddedPassages?:number; totalPassages?:number };
export function AttachmentsPanel({
  meetingId,
  groupId,
}: {
  meetingId?: string;
  groupId?: string;
}) {
  const scope = useMemo(
    () => ({
      meetingId: meetingId ?? null,
      groupIds: groupId ? [groupId] : null,
      includeUngrouped: false,
      selectedOnly: false,
    }),
    [meetingId, groupId],
  );
  const [deleteIds,setDeleteIds]=useState<string[]|null>(null);
  const [items, setItems] = useState<Attachment[]>([]),
    [selected, setSelected] = useState<Set<string>>(new Set()),
    [busy, setBusy] = useState(false),
    [details, setDetails] = useState<Details | null>(null),
    [error, setError] = useState("");
  const fileInput = useRef<HTMLInputElement>(null);
  const active = useRef(true);
  const version = useRef(0);
  const video = useRef<HTMLVideoElement>(null);
  const params = useSearchParams();
  const load = useCallback(async () => {
    try {
      const rows = await invoke<Attachment[]>("list_attachments", { scope });
      if (!active.current) return;
      setItems(rows);
      setSelected(
        (old) =>
          new Set(
            rows
              .filter((a) =>
                groupId ? a.aiEnabled : old.has(a.id),
              )
              .map((a) => a.id),
          ),
      );
    } catch (e) {
      if (active.current) setError(String(e));
    }
  }, [scope, groupId]);
  useEffect(() => {
    active.current = true;
    setDeleteIds(null);
    void load();
    const refresh=()=>void load();
    window.addEventListener("ultra-attachments-changed",refresh);
    const timer = setInterval(() => void load(), 2000);
    return () => {
      active.current = false;
      version.current++;
      clearInterval(timer);
      window.removeEventListener("ultra-attachments-changed",refresh);
    };
  }, [load]);
  const view = useCallback(async (id: string) => {
    const request = ++version.current;
    try {
      const d = await invoke<Details>("get_attachment_details", { id });
      if (active.current && request === version.current) setDetails(d);
    } catch (e) {
      if (active.current) setError(String(e));
    }
  }, []);
  // Refresh only metadata when a job changes; polling must not redownload the file.
  const detailId=details?.attachment.id;
  const detailReceipt=JSON.stringify(items.find(a=>a.id===detailId)??null);
  useEffect(()=>{
    if(!detailId)return;
    let current=true;
    void invoke<Details>('get_attachment_details',{id:detailId,indexOnly:true}).then(next=>{
      if(current)setDetails(old=>old?.attachment.id===detailId?{...next,path:old.path}:old);
    }).catch(e=>{if(current)setError(String(e));});
    return()=>{current=false;};
  },[detailId,detailReceipt]);
  const target = params.get("attachment"),
    chunkId = params.get("chunk");
  useEffect(() => {
    if (target && items.some((a) => a.id === target)) void view(target);
  }, [target, view, items.map((a) => a.id).join(",")]);
  useEffect(() => {
    if (!chunkId || !details) return;
    const frame = requestAnimationFrame(() =>
      document
        .getElementById(`attachment-chunk-${chunkId}`)
        ?.scrollIntoView({ block: "nearest" }),
    );
    return () => cancelAnimationFrame(frame);
  }, [details, chunkId]);
  const choose = async (ids: string[], included: boolean) => {
    setSelected((old) => {
      const next = new Set(old);
      for (const id of ids) {
        if (included) next.add(id);
        else next.delete(id);
      }
      return next;
    });
    if (groupId) {
      try {
        await invoke("set_attachment_selection", { groupId, ids, included });
      } catch (e) {
        setError(String(e));
        void load();
      }
    }
  };
  const action = async (kind: "index" | "delete",confirmedIds?:string[]) => {
    const ids=confirmedIds??[...selected];
    if(!ids.length)return;
    if(kind==="delete"&&!confirmedIds){setDeleteIds(ids);return;}
    setBusy(true);
    try {
      await invoke("attachment_batch", { ids, action: kind });
      if (kind === "delete") setDetails(null);
      await load();
      if (kind === "index")
        toast.success("Selected attachments queued for indexing");
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <section className="min-w-0 space-y-3 p-4 text-sm">
      <ConfirmDialog open={deleteIds!==null} onOpenChange={open=>{if(!open)setDeleteIds(null);}} variant="danger" title={`Delete ${deleteIds?.length??0} attachments?`} description="This permanently removes the selected attachments, their saved files and indexed content. This cannot be undone." confirmLabel="Delete attachments" onConfirm={()=>action("delete",deleteIds??[])}/>

      <input ref={fileInput} type="file" multiple className="hidden" aria-label="Upload server attachments" onChange={event=>{const files=Array.from(event.target.files??[]);const session=librarySession();if(!session)return;setBusy(true);void (async()=>{try{for(const file of files)await serverApi.attach(session,meetingId?'meetings':'groups',(meetingId??groupId)!,file,()=>{});await load();}catch(e){setError(String(e));}finally{setBusy(false);event.target.value='';}})();}}/>
      <header className="flex flex-wrap items-center gap-2">
        <h2 className="mr-auto flex items-center gap-2 font-medium">
          <Paperclip size={16} />
          Attachments
        </h2>
        <Button
          size="sm"
          disabled={busy}
          onClick={async () => {
            if(librarySession()){fileInput.current?.click();return;}
            setBusy(true);
            try {
              await invoke("add_attachments", {
                meetingId: meetingId ?? null,
                groupId: groupId ?? null,
              });
              await load();
            } catch (e) {
              setError(String(e));
            } finally {
              setBusy(false);
            }
          }}
        >
          <Upload size={14} />
          Add files
        </Button>
      </header>
      {groupId && (
        <p className="text-xs text-af-text-3">
          Selected attachments are included in group AI answers. Includes files
          attached to this group's meetings.
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2 text-xs">
        <label className="flex items-center gap-1">
          <input
            type="checkbox"
            aria-label="Select all attachments"
            checked={items.length > 0 && selected.size === items.length}
            onChange={(e) =>
              void choose(
                items.map((a) => a.id),
                e.target.checked,
              )
            }
          />
          All ({selected.size}/{items.length})
        </label>
        <Button
          size="sm"
          variant="secondary"
          disabled={
            busy ||
            !selected.size ||
            items
              .filter((a) => selected.has(a.id))
              .every((a) => ["queued", "running", "indexing", "cancel_requested"].includes(a.status))
          }
          onClick={() => void action("index")}
        >
          <RefreshCw size={14} />
          Index
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={busy || !selected.size}
          onClick={() => void action("delete")}
        >
          <Trash2 size={14} />
          Delete
        </Button>
      </div>
      {error && (
        <p role="alert" className="break-words text-xs text-red-600">
          {error}
        </p>
      )}
      {!items.length && (
        <p className="text-af-text-3">
          Add documents, images or videos to this{" "}
          {groupId ? "group" : "meeting"}.
        </p>
      )}
      <ul className="max-h-80 space-y-2 overflow-auto">
        {items.map((a) => (
          <li
            key={a.id}
            className="flex min-w-0 items-start gap-2 rounded border border-af-border p-2"
          >
            <input
              type="checkbox"
              aria-label={`Select ${a.filename}`}
              checked={selected.has(a.id)}
              onChange={(e) => void choose([a.id], e.target.checked)}
            />
            <div className="min-w-0 flex-1">
              <button
                className="block w-full truncate text-left text-af-accent"
                title={a.filename}
                onClick={() => void view(a.id)}
              >
                {a.filename}
              </button>
              <span className="text-xs text-af-text-3">
                {a.kind} · {(a.sizeBytes / 1048576).toFixed(1)} MB · {a.status}
              </span>
              {a.error && (
                <p role={a.status==="indexed"?"status":undefined} className={`break-words text-xs ${a.status==="indexed"?"text-amber-600":"text-red-600"}`}>{a.status==="indexed"?`Indexed with warning: ${a.error}`:a.error}</p>
              )}
              {groupId && a.meetingId && (
                <Link
                  className="block truncate text-xs underline"
                  href={`/meeting-details?id=${encodeURIComponent(a.meetingId)}&section=attachments&attachment=${a.id}`}
                >
                  {a.meetingTitle || "Open meeting"}
                </Link>
              )}
            </div>
          </li>
        ))}
      </ul>
      {details && (
        <div className="min-w-0 space-y-2 rounded border border-af-border p-3">
          <div className="flex items-center gap-2">
            <strong className="min-w-0 flex-1 break-words">
              {details.attachment.filename}
            </strong>
            <button
              aria-label="Close attachment preview"
              onClick={() => setDetails(null)}
            >
              ×
            </button>
          </div>
          <Button
            variant="secondary"
            size="sm"
            onClick={() =>
              void invoke("open_attachment", {
                id: details.attachment.id,
              }).catch((e) => setError(String(e)))
            }
          >
            <ExternalLink size={14} />
            Open file
          </Button>
          {details.attachment.kind === "image" && (
            <img
              alt={details.attachment.filename}
              src={convertFileSrc(details.path)}
              className="max-h-80 w-full object-contain"
            />
          )}
          {details.attachment.kind === "video" && (
            <video
              key={details.path}
              ref={video}
              src={convertFileSrc(details.path)}
              controls
              className="max-h-80 w-full"
              onLoadedMetadata={() => {
                const time = details.chunks.find((c) => c.id === chunkId)?.time;
                if (time != null && video.current)
                  video.current.currentTime = time;
              }}
            />
          )}
          {details.chunks.some(c=>c.filename_only)&&<p role="status" className="text-xs text-amber-600">Only the filename is indexed. Document content is unavailable for semantic search; check the extraction message below and reindex after enabling the required converter.</p>}
          {details.incompleteCoverage&&<p role="status" className="text-xs text-amber-600">Semantic coverage: {details.embeddedPassages} of {details.totalPassages} passages. Keyword search includes extracted text; semantic results cover only these embedded passages.</p>}
          {!details.chunks.length && (
            <p className="text-xs text-af-text-3">
              {["queued","running","indexing"].includes(items.find(a=>a.id===details.attachment.id)?.status??'')
                ? 'Indexing is in progress. Results appear after the server saves them.'
                : items.find(a=>a.id===details.attachment.id)?.status==='visual reindex needed'
                  ? 'No visual vectors are saved. Update the server and reindex this picture/video; an OCR-only completion is not visual indexing.'
                  : details.attachment.status==='indexed'||details.attachment.status==='no searchable content'
                    ? 'Processing completed without searchable content. Reindex after checking the source settings and provider.'
                    : 'Not indexed yet. Select the attachment and choose Index.'}
            </p>
          )}
          <div className="max-h-96 space-y-3 overflow-auto">
            {details.chunks.map((c) => (
              <article
                key={c.id}
                id={`attachment-chunk-${c.id}`}
                className={`rounded border p-2 ${c.id === chunkId ? "border-af-accent" : "border-af-border"}`}
              >
                <button
                  disabled={c.time == null}
                  className="text-xs font-medium text-af-accent"
                  onClick={() => {
                    if (c.time != null && video.current) {
                      video.current.currentTime = c.time;
                      void video.current.play();
                    }
                  }}
                >
                  {c.location}
                </button>
                {c.preview && <AttachmentPreview chunkId={c.id} />}
                <p className="whitespace-pre-wrap break-words text-xs">
                  {c.text}
                </p>
              </article>
            ))}
          </div>
        </div>
      )}
    </section>
  );
}
