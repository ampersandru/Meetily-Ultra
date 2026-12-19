"use client";
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { listen } from "@/lib/desktop-events";
import { invoke } from "@/lib/desktop-api";
import { toast } from "sonner";
import {librarySession,LIBRARY_CHANGED} from "@/lib/library-session";
import {connectionScope} from "@/lib/server-api";
import {BatchProgress} from "./meetings/BatchProgress";
import { Pause, Play, X } from "lucide-react";
type Job = {
  id: string;
  label: string;
  stage: string;
  status: string;
  progress?: number | null;
  canPause?:boolean;
  canCancel?:boolean;
};
const scope=()=>{const session=librarySession();return session?connectionScope(session):"local";};
const active = (j: Job) =>
  ["running", "queued", "paused", "pause_requested", "cancelling"].includes(
    j.status,
  );
export function BackgroundActivity() {
  const [jobs, setJobs] = useState<Job[]>([]),
    [expanded, setExpanded] = useState(false),
    [panel, setPanel] = useState(false);
  const poll=()=>{const owner=scope();void invoke<Job[]>("get_background_activity").then(rows=>{if(owner===scope())setJobs(rows);}).catch(()=>{});};
  useEffect(() => {
    let mounted = true;
    let off: (() => void) | undefined;
    void listen<{ version: string }>("ultra-update-available", (e) =>
      toast.info(
        `Meetily Ultra ${e.payload.version} is available. See Settings → About.`,
      ),
    ).then((fn) => {
      if (mounted) off = fn;
      else fn();
    });
    return () => {
      mounted = false;
      off?.();
    };
  }, []);
  useEffect(() => {
    let mounted = true;
    const refresh = () =>{const owner=scope();return void invoke<Job[]>("get_background_activity")
        .then((rows) => {
          if (mounted&&owner===scope()) setJobs(rows);
        })
        .catch(() => {});};
    const changed=()=>{setJobs([]);refresh();};
    window.addEventListener(LIBRARY_CHANGED,changed);
    refresh();
    const timer = setInterval(refresh, 1000);
    const open = () => {
      setPanel(true);
      setExpanded(true);
    };
    window.addEventListener("open-background-activity", open);
    return () => {
      mounted = false;
      clearInterval(timer);
      window.removeEventListener("open-background-activity", open);
      window.removeEventListener(LIBRARY_CHANGED,changed);
    };
  }, []);
  const control = async (action: string, id?: string) => {
    try {
      await invoke("control_background_activity", { id: id ?? null, action });
      poll();
    } catch (e) {
      toast.error(String(e));
    }
  };
  const clear = async()=>{try{await invoke("clear_background_activity");poll();}catch(e){toast.error(String(e));}};
  const live = jobs.filter(active);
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
  const actionIcon = (
    action: string,
    label: string,
    id?: string,
    disabled = false,
  ) => (
    <button
      title={label}
      aria-label={label}
      disabled={disabled}
      className={`inline-flex h-8 w-8 items-center justify-center rounded hover:bg-af-border disabled:opacity-40 ${action === "cancel" ? "text-red-600" : "text-af-accent"}`}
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
  const current = live.find((j) => j.status === "running") ?? live[0];
  const list = (
    <>
      <div className="flex flex-wrap items-center gap-2">
        {actionIcon("pause", "Pause all",undefined,!live.some(j=>j.canPause!==false))}
        {actionIcon("resume", "Resume all",undefined,!live.some(j=>j.canPause!==false))}
        {actionIcon("cancel", "Cancel all")}
        <button className="ml-auto text-af-accent" onClick={()=>void clear()}>Clear finished</button>
      </div>
      <p className="my-2 text-xs text-af-text-3">
        Pause/cancel applies between safe processing steps. A native inference
        or database write may finish its current step first. YouTube downloads
        resume from partial files.
      </p>
      <ul className="space-y-3">
        {jobs
          .slice()
          .reverse()
          .map((j) => (
            <li
              key={j.id}
              className="min-w-0 rounded border border-af-border p-2"
            >
              <strong className="block break-words">{j.label}</strong>
              <p className="break-words text-af-text-3">
                {j.status} · {j.stage}
              </p>
              {active(j) && (
                <>
                  {progress(j)}
                  <div className="flex gap-2">
                    {actionIcon(
                      ["paused", "pause_requested"].includes(j.status)
                        ? "resume"
                        : "pause",
                      `${["paused", "pause_requested"].includes(j.status) ? "Resume" : "Pause"} ${j.label}`,
                      j.id,
                      j.status === "cancelling"||j.canPause===false,
                    )}
                    {actionIcon(
                      "cancel",
                      `Cancel ${j.label}`,
                      j.id,
                      j.status === "cancelling",
                    )}
                  </div>
                </>
              )}
            </li>
          ))}
      </ul>
    </>
  );
  const expandedPanel = (
    <>
      <button
        aria-label="Hide background processes"
        className="fixed inset-0 z-[79] cursor-default"
        onClick={() => setPanel(false)}
      />
      <aside
        aria-label="Background processes"
        className="fixed bottom-0 right-0 top-0 z-[80] flex w-[min(440px,100vw)] flex-col border-l border-af-border bg-af-bg p-4 text-sm shadow-2xl"
      >
        <header className="mb-4 flex items-center justify-between">
          <h2 className="font-semibold">Background processes</h2>
        </header>
        <div className="min-h-0 flex-1 overflow-y-auto">{list}</div>
        <footer className="flex justify-end border-t border-af-border pt-3">
          <button
            aria-label="Minimize background processes"
            onClick={() => setPanel(false)}
          >
            Minimize
          </button>
        </footer>
      </aside>
    </>
  );
  return (
    <>
      {(
        <section className="mx-2 my-1 min-w-0 rounded-lg border border-af-border p-2 text-xs">
          <button
            onClick={() => setExpanded(!expanded)}
            className="flex w-full justify-between gap-2"
          >
            <span>Background activity · {live.length} active</span>
            <span>{expanded ? "▴" : "▾"}</span>
          </button>
          {current && (
            <>
              <p
                className="mt-1 truncate text-af-text-3"
                title={`${current.label} � ${current.stage}`}
              >
                {current.label} � {current.stage}
              </p>
              {progress(current, true)}
            </>
          )}
          {expanded && (
            <div className="mt-1 flex gap-2">
              {actionIcon("pause", "Pause all",undefined,!live.some(j=>j.canPause!==false))}
              {actionIcon("resume", "Resume all",undefined,!live.some(j=>j.canPause!==false))}
              {actionIcon("cancel", "Cancel all")}
            </div>
          )}
          <footer className="mt-2 flex items-center justify-between">
            <button
              className="text-af-accent"
              onClick={()=>void clear()}
            >
              Clear finished
            </button>
            <button className="text-af-accent" onClick={() => setPanel(true)}>
              Expand
            </button>
          </footer>
          <BatchProgress embedded/>
        </section>
      )}
      {panel &&
        (typeof document === "undefined"
          ? expandedPanel
          : createPortal(expandedPanel, document.body))}
    </>
  );
}
