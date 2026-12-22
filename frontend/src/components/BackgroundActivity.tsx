"use client";
import {formatMB,activityPriority,showsProgress} from "@/lib/activity-presentation";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { listen } from "@/lib/desktop-events";
import { invoke } from "@/lib/desktop-api";
import {
  librarySession,
  isRemoteLibrary,
  LIBRARY_CHANGED,
} from "@/lib/library-session";
import { connectionScope, isNative, serverApi } from "@/lib/server-api";
import { toast } from "sonner";
import { announceChange } from "@/lib/workspace-api";
import { Pause, Play, X } from "lucide-react";
type Job = {
  id: string;
  label: string;
  stage: string;
  status: string;
  meetingId?: string;
  progress?: number | null;
  canPause?: boolean;
  canCancel?: boolean;
};
type FileEntry = {
  id: number;
  title: string;
  status: string;
  meetingId: string | null;
  error: string | null;
};
type Batch = {
  entries: { meetingId: string; stage: string; error: string | null }[];
  running: boolean;
};
const active = (j: Job) =>
  ["running", "queued", "paused", "pause_requested", "cancelling"].includes(
    j.status,
  );
const scope = () => {
  const session = librarySession();
  return session ? connectionScope(session) : "local";
};
const status = (value: string) =>
  (
    ({
      completed: "done",
      interrupted: "failed",
      cancelled: "canceled",
    }) as Record<string, string>
  )[value] ?? value;
// Activity IDs are native owner IDs, prefixed only while viewing a server library.
// Merge queue metadata into those IDs rather than displaying three copies of work.
export function mergeActivity(
  activity: Job[],
  files: FileEntry[],
  batch: Batch | null,
  remote: boolean,
  detail: string,
): Job[] {
  const rows = new Map(activity.map((j) => [j.id, { ...j }]));
  for (const file of files) {
    const id = `${remote ? "local:" : ""}import:${file.id}`;
    const previous = rows.get(id);
    rows.set(id, {
      ...previous,
      id,
      label: `Import: ${file.title}`,
      status: status(file.status),
      stage:
        file.error ??
        (file.status === "running" && detail
          ? detail
          : (previous?.stage ?? file.status)),
      progress: previous?.progress,
      canPause: true,
      canCancel: true,
    });
  }
  for (const entry of batch?.entries ?? []) {
    const current = [...rows.values()].find(
      (j) =>
        (j.meetingId === entry.meetingId ||
          j.id === `batch:${entry.meetingId}`) &&
        active(j),
    );
    if (current) continue;
    const terminal = ["completed", "failed", "interrupted"].includes(
      entry.stage,
    );
    if (
      terminal &&
      [...rows.values()].some(
        (j) =>
          j.meetingId === entry.meetingId ||
          j.id === `batch:${entry.meetingId}`,
      )
    )
      continue;
    const id = `batch:${entry.meetingId}`;
    rows.set(id, {
      id,
      label: "Meeting batch",
      meetingId: entry.meetingId,
      status: terminal
        ? status(entry.stage)
        : entry.stage === "queued"
          ? "queued"
          : "running",
      stage: entry.error ?? entry.stage,
      canPause: false,
      canCancel: false,
    });
  }
  return [...rows.values()];
}
export function BackgroundActivity() {
  const [jobs, setJobs] = useState<Job[]>([]),
    [files, setFiles] = useState<FileEntry[]>([]),
    [batch, setBatch] = useState<Batch | null>(null);
  const [view, setView] = useState<"compact" | "expanded" | "closed">(
    "closed",
  );
  const [detail, setDetail] = useState("");
  const busy = useRef(false);
  const mounted = useRef(true);
  const lastFiles = useRef("");
  const lastMigration=useRef("");
  async function poll() {
    if (busy.current) return;
    busy.current = true;
    const owner = scope();
    try {
      const results = await Promise.allSettled([
        invoke<Job[]>("get_background_activity"),
        isNative()
          ? invoke<FileEntry[]>("get_import_queue")
          : Promise.resolve([]),
        invoke<Batch>("get_meeting_batch_status"),
        isNative()?invoke<any>('get_meetily_migration'):Promise.resolve(null),
        isNative()?invoke<any[]>('get_audio_compression_jobs'):Promise.resolve([]),
        librarySession()?serverApi.request<any[]>(librarySession()!,'api/v1/audio-compression/jobs'):Promise.resolve([]),
      ]);
      if (!mounted.current || owner !== scope()) return;
      const [activity, imports, plan, migration, localCompression, serverCompression] = results;
      const base=activity.status==='fulfilled'&&Array.isArray(activity.value)?activity.value:[];
      const extras:Job[]=[];
      if(migration.status==='fulfilled')for(const e of migration.value?.entries??[])extras.push({id:`migration:${e.id}`,label:`Migration: ${e.title}`,meetingId:e.local_id,status:['working','verified'].includes(e.state)?'running':e.state==='done'||e.state==='skipped'?'completed':e.state==='awaiting_conflict'?'paused':e.state,stage:e.error??(e.state==='awaiting_conflict'?'Waiting for merge/skip in General → Meeting Migration':e.state),canPause:false,canCancel:false});
      for(const [kind,result]of [['local',localCompression],['server',serverCompression]] as const)if(result.status==='fulfilled'&&Array.isArray(result.value))for(const j of result.value)extras.push({id:`${kind}:compression:${j.id}`,label:`${kind==='server'?'Server':'This device'} Opus: ${j.title}`,status:j.state==='done'?'completed':j.state,stage:j.error??(j.bytes_saved||j.bytesSaved?`${formatMB(j.bytes_saved??j.bytesSaved)} saved`:j.state),canPause:false,canCancel:false});
      setJobs([...base,...extras]);
      if(migration.status==='fulfilled'){const rows=migration.value?.entries??[];const key=JSON.stringify(rows.map((e:any)=>[e.id,e.state]));if(key!==lastMigration.current&&rows.some((e:any)=>e.state==='done')){announceChange('meetings');announceChange('people');announceChange('groups');}lastMigration.current=key;}
      if (imports.status === "fulfilled") {
        const files = Array.isArray(imports.value) ? imports.value : [];
        setFiles(files);
        const key = JSON.stringify(files.map((f) => [f.id, f.status]));
        if (
          key !== lastFiles.current &&
          files.some((f) => f.status === "completed")
        )
          announceChange("meetings");
        lastFiles.current = key;
      }
      if (plan.status === "fulfilled")
        setBatch(plan.value?.entries ? plan.value : null);
    } finally {
      busy.current = false;
    }
  }
  useEffect(() => {
    mounted.current = true;
    const off: Array<() => void> = [];
    let alive = true;
    for (const [name, handler] of [
      ["queue-import-progress", (e: any) => setDetail(e.payload.message)],
      [
        "ultra-update-available",
        (e: any) =>
          toast.info(
            `Meetily Ultra ${e.payload.version} is available. See Settings → About.`,
          ),
      ],
    ] as const) {
      void listen(name, handler).then((fn) => {
        if (alive) off.push(fn);
        else fn();
      });
    }
    const changed = () => {
      setJobs([]);
      setFiles([]);
      setBatch(null);
      setDetail("");
      lastFiles.current = "";
      void poll();
    };
    const open = () => setView("expanded");
    window.addEventListener(LIBRARY_CHANGED, changed);
    window.addEventListener("open-background-activity", open);
    void poll();
    const timer = setInterval(() => void poll(), 1000);
    return () => {
      alive = false;
      mounted.current = false;
      off.forEach((fn) => fn());
      clearInterval(timer);
      window.removeEventListener(LIBRARY_CHANGED, changed);
      window.removeEventListener("open-background-activity", open);
    };
  }, []);
  const rows = mergeActivity(jobs, files, batch, isRemoteLibrary(), detail).sort((a,b)=>activityPriority(a.status)-activityPriority(b.status));
  const live = rows.filter(active);
  const activeBefore=useRef(0);
  useEffect(()=>{if(activeBefore.current>0&&live.length===0)setView('closed');else if(activeBefore.current===0&&live.length>0)setView(v=>v==='closed'?'compact':v);activeBefore.current=live.length;},[live.length]);
  const current = live.find((j) => j.status === "running") ?? live[0];
  async function control(action: string, id?: string) {
    try {
      await invoke("control_background_activity", { id: id ?? null, action });
      void poll();
    } catch (e) {
      toast.error(String(e));
    }
  }
  async function clear() {
    const commands = [
      "clear_background_activity",
      "clear_completed_batch_entries",
      ...(isNative() ? ["clear_completed_imports"] : []),
    ];
    const results = await Promise.allSettled(
      [...commands,...(isNative()?['clear_audio_compression_jobs','control_meetily_migration']:[])].map((command) =>
        invoke(
          command,
          command === "control_meetily_migration"?{action:"clear",id:null,conflictId:null}:command === "clear_completed_imports"
            ? { includeFailed: true }
            : undefined,
        ),
      ),
    );
    if(librarySession())await serverApi.request(librarySession()!,'api/v1/audio-compression/clear','POST').catch(()=>{});
    void poll();
    const failures = results.filter(
      (r): r is PromiseRejectedResult => r.status === "rejected",
    );
    if (failures.length) {
      const error = failures.map((r) => String(r.reason)).join("; ");
      toast.error(
        error.includes("405")
          ? "Update the Meetily server to enable clearing server queue history (HTTP 405). Local history that could be cleared was cleared."
          : error,
      );
    }
  }
  const progress = (j: Job, compact = false) => (
    <div
      role="progressbar"
      aria-label={`${j.label}${compact ? " current" : ""} progress`}
      aria-valuenow={j.progress ?? undefined}
      aria-valuemin={0}
      aria-valuemax={100}
      className="my-2 h-1.5 overflow-hidden rounded bg-af-border"
    >
      <div
        className={`h-full bg-af-accent ${j.progress == null ? "w-1/3 animate-pulse" : ""}`}
        style={
          j.progress == null
            ? undefined
            : { width: `${Math.max(0, Math.min(100, j.progress))}%` }
        }
      />
    </div>
  );
  const icon = (
    action: string,
    label: string,
    id?: string,
    disabled = false,
  ) => (
    <button
      title={label}
      aria-label={label}
      disabled={disabled}
      className="inline-flex h-8 w-8 items-center justify-center rounded hover:bg-af-border disabled:opacity-40"
      onClick={() => void control(action, id)}
    >
      {action === "cancel" ? (
        <X size={16} />
      ) : action === "resume" ? (
        <Play size={16} />
      ) : (
        <Pause size={16} />
      )}
    </button>
  );
  const stopImports = () =>
    void invoke("cancel_import_queue")
      .then(poll)
      .catch((e) => toast.error(String(e)));
  const controls = (
    <div className="flex flex-wrap items-center gap-2">
      {icon(
        "pause",
        "Pause all",
        undefined,
        !live.some((j) => j.canPause !== false),
      )}
      {icon(
        "resume",
        "Resume all",
        undefined,
        !live.some((j) => j.canPause !== false),
      )}
      {icon(
        "cancel",
        "Cancel all",
        undefined,
        !live.some((j) => j.canCancel !== false),
      )}
      <button className="ml-auto text-af-accent" onClick={() => void clear()}>
        Clear finished
      </button>
      {isNative() &&
        files.some((f) =>
          ["running", "queued", "paused"].includes(f.status),
        ) && (
          <button className="text-af-accent" onClick={stopImports}>
            Stop file imports after current file
          </button>
        )}
    </div>
  );
  const panel = (
    <>
      <button
        aria-label="Hide background processes"
        className="fixed inset-0 z-[79] cursor-default"
        onClick={() => setView("compact")}
      />
      <aside
        aria-label="Background processes"
        className="fixed bottom-0 right-0 top-0 z-[80] flex w-[min(440px,100vw)] flex-col border-l border-af-border bg-af-bg p-4 text-sm shadow-2xl"
      >
        <header className="mb-3 flex items-center justify-between">
          <h2 className="font-semibold">Activity · {live.length} active</h2>

        </header>
        {controls}
        <p className="my-2 text-xs text-af-text-3">
          Closing or minimizing keeps work running. Pause/cancel applies between
          safe processing steps.
        </p>
        <div className="min-h-0 flex-1 overflow-y-auto">
          {rows.length === 0 && <p>No background jobs</p>}
          <ul className="space-y-3">
            {rows.map((j) => (
              <li
                key={j.id}
                className="min-w-0 rounded border border-af-border p-2"
              >
                <strong className="block break-words">{j.label}</strong>
                <p className="break-words text-af-text-3">
                  {j.status} · {j.stage}
                </p>
                {j.id.startsWith('migration:')&&j.stage.includes('Waiting for merge')&&<button className="mt-2 rounded border border-af-border px-3 py-2" onClick={()=>window.dispatchEvent(new CustomEvent('meetily-review-migration',{detail:j.id.slice('migration:'.length)}))}>Review merge or skip</button>}
                {active(j) && (
                  <>
                    {showsProgress(j.status)&&progress(j)}
                    {(j.canPause!==false||j.canCancel!==false)&&<div className="flex gap-2">
                      {icon(
                        ["paused", "pause_requested"].includes(j.status)
                          ? "resume"
                          : "pause",
                        `${["paused", "pause_requested"].includes(j.status) ? "Resume" : "Pause"} ${j.label}`,
                        j.id,
                        j.status === "cancelling" || j.canPause === false,
                      )}
                      {icon(
                        "cancel",
                        `Cancel ${j.label}`,
                        j.id,
                        j.status === "cancelling" || j.canCancel === false,
                      )}
                    </div>}
                  </>
                )}
              </li>
            ))}
          </ul>
        </div>
        {isNative() &&
          files.some((f) =>
            ["failed", "interrupted", "cancelled"].includes(f.status),
          ) && (
            <button
              onClick={() =>
                void invoke("start_import_queue", {
                  paths: [],
                  options: {},
                  retry: true,
                })
                  .then(poll)
                  .catch((e) => toast.error(String(e)))
              }
            >
              Retry unfinished file imports
            </button>
          )}
        <footer className="flex justify-between border-t border-af-border pt-3"><button className="min-h-10 rounded-lg border border-af-border px-4" aria-label="Close activity" onClick={()=>setView("closed")}>Close</button>
          <button
            aria-label="Minimize background processes"
            onClick={() => setView("compact")}
          >
            Minimize
          </button>
        </footer>
      </aside>
    </>
  );
  return (
    <>
      {view === "closed" ? (
        <button
          className="mx-2 my-1 text-xs text-af-accent"
          aria-label="Open activity"
          onClick={() => setView("expanded")}
        >
          Activity · {live.length} active
        </button>
      ) : view === "compact" ? (
        <section
          aria-label="Activity"
          className="mx-2 my-1 min-w-0 rounded-lg border border-af-border p-2 text-xs"
        >
          <header className="flex items-center justify-between gap-2">
            <button onClick={() => setView("expanded")}>
              Activity · {live.length} active
            </button>

          </header>
          {current && (
            <>
              <p
                className="mt-1 truncate text-af-text-3"
                title={`${current.label} · ${current.stage}`}
              >
                {current.label} · {current.stage}
              </p>
              {showsProgress(current.status)&&progress(current, true)}
            </>
          )}
          <footer className="mt-2 flex flex-wrap items-center justify-between gap-2"><button className="min-h-8 rounded border border-af-border px-3" aria-label="Close activity" onClick={()=>setView("closed")}>Close</button>
            <button className="text-af-accent" onClick={() => void clear()}>
              Clear finished
            </button>
            <button
              className="text-af-accent"
              onClick={() => setView("expanded")}
            >
              Expand
            </button>
          </footer>
        </section>
      ) : null}
      {view === "expanded" &&
        (typeof document === "undefined"
          ? panel
          : createPortal(panel, document.body))}
    </>
  );
}
