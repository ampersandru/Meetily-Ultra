"use client";
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { toast } from "sonner";
import { invoke } from "@tauri-apps/api/core";
type Job = { id: string; label: string; stage: string; status: string };
export function BackgroundActivity() {
  const [jobs, setJobs] = useState<Job[]>([]),
    [open, setOpen] = useState(false);
  useEffect(() => {
    let stop: (() => void) | undefined;
    let mounted = true;
    void listen<{ version: string }>("ultra-update-available", (event) =>
      toast.info(
        `Meetily Ultra ${event.payload.version} is available. See Settings → About.`,
      ),
    ).then((fn) => {
      if (mounted) stop = fn;
      else fn();
    });
    return () => {
      mounted = false;
      stop?.();
    };
  }, []);
  useEffect(() => {
    let active = true;
    const poll = () =>
      void invoke<Job[]>("get_background_activity")
        .then((j) => {
          if (active) setJobs(j);
        })
        .catch(() => {});
    poll();
    const timer = setInterval(poll, 1500);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, []);
  if (!jobs.length) return null;
  const running = jobs.filter((j) => j.status === "running");
  return (
    <section className="mx-2 my-1 rounded-lg border border-af-border p-2 text-xs">
      <button
        onClick={() => setOpen(!open)}
        className="flex w-full justify-between gap-2"
      >
        <span>Background activity · {running.length} running</span>
        <span>{open ? "▴" : "▾"}</span>
      </button>
      {running[0] && (
        <p className="mt-1 truncate text-af-text-3" title={running[0].stage}>
          {running[0].label} · {running[0].stage}
        </p>
      )}
      {open && (
        <ul className="mt-2 max-h-48 space-y-2 overflow-auto">
          {jobs
            .slice()
            .reverse()
            .map((j) => (
              <li key={j.id}>
                <strong>{j.label}</strong>
                <p className="break-words text-af-text-3">
                  {j.status} · {j.stage}
                </p>
              </li>
            ))}
        </ul>
      )}
      <button
        className="mt-2 text-af-accent"
        onClick={() =>
          void invoke("clear_background_activity").then(() =>
            setJobs((old) => old.filter((j) => j.status === "running")),
          )
        }
      >
        Clear finished
      </button>
    </section>
  );
}
