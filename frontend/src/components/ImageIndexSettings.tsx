"use client";
import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Images } from "lucide-react";
import { Switch } from "@/components/ui/switch";
import { toast } from "sonner";
import type { EmbeddingSettingsData } from "./EmbeddingSettings";
export function ImageIndexSettings({
  settings,
  onChanged,
}: {
  settings: EmbeddingSettingsData;
  onChanged: () => Promise<void>;
}) {
  const [busy, setBusy] = useState(false),
    [percent, setPercent] = useState<number | null>(null),
    [installed, setInstalled] = useState(false);
  useEffect(() => {
    void invoke<boolean>("get_image_embedding_status")
      .then(setInstalled)
      .catch(() => {});
    let gone = false,
      off: (() => void) | undefined;
    void listen<number>("image-embedding-download-progress", (e) =>
      setPercent(e.payload),
    ).then((fn) => {
      if (gone) fn();
      else off = fn;
    });
    return () => {
      gone = true;
      off?.();
    };
  }, []);
  return (
    <section className="rounded-2xl border border-af-border bg-af-panel-2/40 p-5 space-y-2">
      <div className="flex items-start justify-between gap-4">
        <div>
          <h3 className="flex items-center gap-2 text-[15px] font-semibold">
            <Images className="h-4 w-4 text-af-accent" />
            Index attached images
          </h3>
          <p className="mt-1 text-[13px] text-af-text-3">
            Include meeting screenshots and attached pictures in semantic
            search. Uses the selected embedding provider. With Remote selected,
            attached images are sent to that server.
          </p>
        </div>
        <Switch
          aria-label="Index attached images"
          disabled={busy}
          checked={settings.imageEmbeddingsEnabled}
          onCheckedChange={(checked) => {
            setBusy(true);
            setPercent(null);
            void (async () => {
              try {
                if (checked) {
                  await invoke("enable_image_embeddings");
                  setInstalled(true);
                } else
                  await invoke("save_embedding_settings", {
                    settings: { ...settings, imageEmbeddingsEnabled: false },
                  });
                await onChanged();
                toast.success(
                  checked
                    ? "Image indexing enabled. Reindex meetings to include existing screenshots."
                    : "Image indexing disabled",
                );
              } catch (e) {
                toast.error(String(e));
              } finally {
                setBusy(false);
              }
            })();
          }}
        />
      </div>
      <p className="text-xs text-af-text-3">
        {busy
          ? `Preparing image embeddings${percent == null ? "…" : ` · ${percent}%`}`
          : settings.provider === "remote"
            ? "The server must pass an image embedding test with its vision projector loaded. No local projector download is needed."
            : installed
              ? "Image projector downloaded."
              : "Enabling downloads the 555 MB Q8 image projector and the 310 MB local text model if needed."}{" "}
        Keep the app open during download.
      </p>
      <p className="text-xs text-af-text-3">
        Reindex existing meetings after enabling. This finds visually related
        screenshots; it does not add OCR or image descriptions to Ask AI.
      </p>
    </section>
  );
}
