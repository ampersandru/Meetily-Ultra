"use client";
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { Button } from "./ui/button";
import { Switch } from "./ui/switch";
interface VisualSettings {
  videoEnabled: boolean;
  intervalSeconds: number;
  skipSimilar: boolean;
  decodeDevice: string;
  gpuDevice: string;
  cpuFallback: boolean;
  ocrEnabled: boolean;
}
interface Tools {
  ffmpegPath: string | null;
  ffmpegBundled: boolean;
  ocrInstalled: boolean;
}
export function VisualIndexSettings({embedded=false}:{embedded?:boolean}) {
  const [settings, setSettings] = useState<VisualSettings | null>(null),
    [tools, setTools] = useState<Tools | null>(null),
    [busy, setBusy] = useState(false);
  const load = async () => {
    const [s, t] = await Promise.all([
      invoke<VisualSettings>("get_visual_index_settings"),
      invoke<Tools>("visual_tool_status"),
    ]);
    setSettings(s);
    setTools(t);
  };
  useEffect(() => {
    let active = true;
    let off: (() => void) | undefined;
    void load().catch((e) => toast.error(String(e)));
    void listen("visual-index-settings-changed", () => {
      if (active) void load().catch((e) => toast.error(String(e)));
    }).then((fn) => {
      if (active) off = fn;
      else fn();
    });
    return () => {
      active = false;
      off?.();
    };
  }, []);
  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await fn();
      await load();
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };
  if (!settings) return null;
  return (
    <section className={embedded?"space-y-4 border-t border-af-border pt-4":"space-y-4 rounded-2xl border border-af-border p-5"}>
      <h3 className="font-semibold">Video frames and OCR</h3>
      <label className="flex items-center justify-between gap-3">
        Index video frames
        <Switch
          aria-label="Index video frames"
          checked={settings.videoEnabled}
          disabled={busy}
          onCheckedChange={(videoEnabled) =>
            void run(() =>
              invoke("save_visual_index_settings", {
                settings: { ...settings, videoEnabled },
              }),
            )
          }
        />
      </label>
      <p className="text-xs text-af-text-3">
        Embeds sampled pictures with EmbeddingGemma 2 and the image projector.
        Video audio is indexed through transcription only. Local activation
        downloads missing embedding assets; remote servers must pass the image
        capability test.
      </p>
      {settings.videoEnabled && (
        <div className="space-y-3">
          <label className="block text-sm">
            Frame sampling interval (seconds)
            <input
              aria-label="Frame sampling interval"
              type="number"
              min={1}
              max={60}
              step={1}
              value={settings.intervalSeconds}
              onChange={(e) =>
                setSettings({
                  ...settings,
                  intervalSeconds: Number(e.target.value),
                })
              }
              className="ml-3 w-20 rounded border border-af-border bg-af-bg p-1"
            />
          </label>
          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={settings.skipSimilar}
              onChange={(e) =>
                setSettings({ ...settings, skipSimilar: e.target.checked })
              }
            />
            Skip near-identical frames
          </label>
          <label className="block text-sm">
            FFmpeg decoding device{" "}
            <select
              aria-label="Video decoding device"
              value={settings.decodeDevice}
              onChange={(e) =>
                setSettings({ ...settings, decodeDevice: e.target.value })
              }
              className="ml-2 rounded border border-af-border bg-af-bg p-1"
            >
              <option value="auto">Auto (try GPU)</option>
              <option value="cpu">CPU</option>
              <option value="gpu">GPU</option>
            </select>
          </label>
          <label className="block text-sm">
            GPU adapter/device (optional)
            <input
              aria-label="Video GPU adapter"
              placeholder="System default"
              value={settings.gpuDevice}
              onChange={(e) =>
                setSettings({ ...settings, gpuDevice: e.target.value })
              }
              className="ml-2 w-32 rounded border border-af-border bg-af-bg p-1"
            />
          </label>
          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={settings.cpuFallback}
              onChange={(e) =>
                setSettings({ ...settings, cpuFallback: e.target.checked })
              }
            />
            Fall back to CPU if GPU decoding fails
          </label>
          <p className="text-xs text-af-text-3">
            Video decoding is separate from embedding inference. Codec and
            driver support determine acceleration. Maximum 20,000 samples / 1 GB
            retained frames per video; increase the interval for longer videos.
            Disable duplicate skipping when small slide-text changes matter.
          </p>
        </div>
      )}
      <label className="flex items-center justify-between gap-3">
        Recognize text in images and video frames (OCR)
        <Switch
          aria-label="Enable OCR"
          checked={settings.ocrEnabled}
          disabled={busy}
          onCheckedChange={(ocrEnabled) =>
            void run(() =>
              invoke("save_visual_index_settings", {
                settings: { ...settings, ocrEnabled },
              }),
            )
          }
        />
      </label>
      <p className="text-xs text-af-text-3">
        Optional local OCR adds recognized text to keyword/semantic search, Ask
        AI and MCP. English/Latin text model; recognition can be wrong. Reindex
        existing meetings after changing these options.
      </p>
      <Button
        disabled={busy}
        onClick={() =>
          void run(() => invoke("save_visual_index_settings", { settings }))
        }
      >
        Save video/OCR settings
      </Button>
      <div className="space-y-2 border-t border-af-border pt-4 text-xs">
        <h4 className="font-semibold">Indexing downloads</h4>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span>
            OCR models (~12 MB) ·{" "}
            {tools?.ocrInstalled ? "Installed" : "Not downloaded"}
          </span>
          {tools?.ocrInstalled ? (
            <Button
              size="sm"
              variant="outline"
              disabled={busy}
              onClick={() =>
                void run(() => invoke("uninstall_visual_tool", { tool: "ocr" }))
              }
            >
              Uninstall OCR models
            </Button>
          ) : (
            <Button
              size="sm"
              disabled={busy}
              onClick={() => void run(() => invoke("download_ocr_models"))}
            >
              Download OCR models
            </Button>
          )}
        </div>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span>
            FFmpeg · {tools?.ffmpegPath ? "Available" : "Unavailable"}
          </span>
          <Button
            size="sm"
            variant="outline"
            disabled
            title="Bundled runtime required by recording and imports"
          >
            Uninstall FFmpeg
          </Button>
        </div>
        <p className="text-af-text-3">
          FFmpeg ships with Meetily and is shared by recording/imports, so it
          cannot be removed independently. Video indexing requires no additional
          FFmpeg download. OCR uninstall removes only Meetily-managed models;
          existing indexes remain until reindexed.
        </p>
      </div>
    </section>
  );
}
