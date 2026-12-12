"use client";
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { Button } from "./ui/button";
type Job = {
  id: string;
  label: string;
  stage: string;
  status: string;
  progress?: number | null;
};
const active = (j: Job) =>
  ["running", "queued", "paused", "pause_requested", "cancelling"].includes(
    j.status,
  );
export function BackgroundActivity() {
  const [jobs, setJobs] = useState<Job[]>([]),
    [expanded, setExpanded] = useState(false),
    [panel, setPanel] = useState(false);
  const poll = () =>
    void invoke<Job[]>("get_background_activity")
      .then(setJobs)
      .catch(() => {});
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
    const refresh = () =>
      void invoke<Job[]>("get_background_activity")
        .then((rows) => {
          if (mounted) setJobs(rows);
        })
        .catch(() => {});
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
  const live = jobs.filter(active);
  const list = (
    <>
      <div className="flex flex-wrap gap-2">
        <Button
          size="sm"
          variant="outline"
          onClick={() => void control("pause")}
        >
          Pause all
        </Button>
        <Button
          size="sm"
          variant="outline"
          onClick={() => void control("resume")}
        >
          Resume all
        </Button>
        <Button
          size="sm"
          variant="outline"
          onClick={() => void control("cancel")}
        >
          Cancel all
        </Button>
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
                  <div
                    role="progressbar"
                    aria-label={`${j.label} progress`}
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
                          : { width: `${j.progress}%` }
                      }
                    />
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <button
                      className="text-af-accent"
                      disabled={j.status === "cancelling"}
                      onClick={() =>
                        void control(
                          ["paused", "pause_requested"].includes(j.status)
                            ? "resume"
                            : "pause",
                          j.id,
                        )
                      }
                    >
                      {["paused", "pause_requested"].includes(j.status)
                        ? "Resume"
                        : "Pause"}
                    </button>
                    <button
                      className="text-af-danger"
                      disabled={j.status === "cancelling"}
                      onClick={() => void control("cancel", j.id)}
                    >
                      Cancel
                    </button>
                  </div>
                </>
              )}
            </li>
          ))}
      </ul>
    </>
  );
  const expandedPanel = (
    <aside
      aria-label="Background processes"
      className="fixed bottom-0 right-0 top-0 z-[80] flex w-[min(440px,100vw)] flex-col border-l border-af-border bg-af-bg p-4 text-sm shadow-2xl"
    >
      <header className="mb-4 flex items-center justify-between">
        <h2 className="font-semibold">Background processes</h2>
        <button
          aria-label="Minimize background processes"
          onClick={() => setPanel(false)}
        >
          Minimize ×
        </button>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto">{list}</div>
    </aside>
  );
  return (
    <>
      {jobs.length > 0 && (
        <section className="mx-2 my-1 min-w-0 rounded-lg border border-af-border p-2 text-xs">
          <button
            onClick={() => setExpanded(!expanded)}
            className="flex w-full justify-between gap-2"
          >
            <span>Background activity · {live.length} active</span>
            <span>{expanded ? "▴" : "▾"}</span>
          </button>
          {live[0] && (
            <p className="mt-1 truncate text-af-text-3" title={live[0].stage}>
              {live[0].label} · {live[0].stage}
            </p>
          )}
          {expanded && (
            <div className="mt-2 flex flex-wrap gap-2">
              <button className="text-af-accent" onClick={() => setPanel(true)}>
                Expand all processes
              </button>
              <button onClick={() => void control("pause")}>Pause all</button>
              <button onClick={() => void control("cancel")}>Cancel all</button>
            </div>
          )}
          <button
            className="mt-2 text-af-accent"
            onClick={() => void invoke("clear_background_activity").then(poll)}
          >
            Clear finished
          </button>
        </section>
      )}
      {panel &&
        (typeof document === "undefined"
          ? expandedPanel
          : createPortal(expandedPanel, document.body))}
    </>
  );
}
