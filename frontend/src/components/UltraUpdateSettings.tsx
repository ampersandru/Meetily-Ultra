"use client";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "./ui/button";
type Prefs = {
  beta: boolean;
  checkAtStartup: boolean;
  autoInstallIdle: boolean;
};
type Result = {
  history?: Array<{ version: string; notes: string }>;
  error?: string;
  preferences: Prefs;
  installedVersion: string;
  release: null | { version: string; notes: string; page: string };
};
export function UltraUpdateSettings() {
  const [result, setResult] = useState<Result | null>(null),
    [prefs, setPrefs] = useState<Prefs>({
      beta: false,
      checkAtStartup: false,
      autoInstallIdle: false,
    }),
    [busy, setBusy] = useState(false),
    [message, setMessage] = useState(""),
    [downloaded, setDownloaded] = useState(false);
  const check = async (preferences?: Prefs) => {
    setBusy(true);
    setDownloaded(false);
    try {
      const r = await invoke<Result>("check_ultra_updates", {
        preferences: preferences ?? null,
      });
      setResult(r);
      setPrefs(r.preferences);
      setMessage(
        r.error ??
          (r.release
            ? `Version ${r.release.version} is available`
            : "You are up to date for this platform/backend."),
      );
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    void check();
  }, []);
  return (
    <section className="space-y-3 rounded-2xl border border-af-border p-5">
      <h3 className="font-semibold">Updates</h3>
      <p className="text-sm">
        Installed version: {result?.installedVersion ?? "…"}
      </p>
      <label className="block text-sm">
        Update channel{" "}
        <select
          disabled={busy}
          value={prefs.beta ? "beta" : "release"}
          onChange={(e) =>
            void check({ ...prefs, beta: e.target.value === "beta" })
          }
          className="ml-2 rounded border border-af-border bg-af-bg p-1"
        >
          <option value="release">Release</option>
          <option value="beta">Beta</option>
        </select>
      </label>
      <p className="text-xs text-af-text-3">
        Release: official releases only. Beta: official releases and
        prereleases.
      </p>
      <label className="flex items-center gap-2 text-sm">
        <input
          type="checkbox"
          disabled={busy}
          checked={prefs.checkAtStartup}
          onChange={(e) =>
            void check({ ...prefs, checkAtStartup: e.target.checked })
          }
        />
        Check for updates at startup
      </label>
      <label className="flex items-center gap-2 text-sm">
        <input
          type="checkbox"
          disabled={busy}
          checked={prefs.autoInstallIdle}
          onChange={(e) =>
            void check({ ...prefs, autoInstallIdle: e.target.checked })
          }
        />
        Automatically download and install when recording and processing are
        idle
      </label>
      <p className="text-xs text-af-text-3">
        On macOS, the verified DMG opens for manual installation. Windows keeps
        your current CPU/CUDA variant.
      </p>
      <div className="flex flex-wrap gap-2">
        <Button size="sm" disabled={busy} onClick={() => void check()}>
          Check for updates
        </Button>
        {result?.release && (
          <Button
            size="sm"
            disabled={busy}
            onClick={() => {
              setBusy(true);
              void invoke("download_ultra_update")
                .then(() => {
                  setDownloaded(true);
                  setMessage("Download verified. Ready to install.");
                })
                .catch((e) => setMessage(String(e)))
                .finally(() => setBusy(false));
            }}
          >
            Download update
          </Button>
        )}
        {downloaded && (
          <Button
            size="sm"
            disabled={busy}
            onClick={() =>
              void invoke("install_ultra_update").catch((e) =>
                setMessage(String(e)),
              )
            }
          >
            Install verified update
          </Button>
        )}
      </div>
      <p role="status" className="text-sm">
        {busy ? "Working…" : message}
      </p>
      {result?.release && (
        <details>
          <summary className="cursor-pointer text-sm">
            Release notes · {result.release.version}
          </summary>
          <div className="mt-2 whitespace-pre-wrap text-sm text-af-text-2">
            {result.release.notes}
          </div>
        </details>
      )}
      <details>
        <summary className="cursor-pointer text-sm">Release history</summary>
        {result?.history?.map((item) => (
          <details key={item.version} className="mt-2">
            <summary>{item.version}</summary>
            <div className="whitespace-pre-wrap text-sm text-af-text-2">
              {item.notes}
            </div>
          </details>
        ))}
      </details>
      <p className="text-xs text-af-text-3">
        Updates come only from Meetily Ultra on GitHub and must pass SHA-256
        verification. Installers are unsigned.
      </p>
    </section>
  );
}
