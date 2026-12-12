"use client";
import { useEffect, useState, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "@/components/ui/button";
import { toast } from "sonner";
import type { EmbeddingSettingsData } from "./EmbeddingSettings";
type Asset = { installed: boolean; path: string; sizeBytes: number };
type Assets = { model: Asset; projector: Asset };
export function EmbeddingModelAssets({
  settings,
  onChanged,
}: {
  settings: EmbeddingSettingsData;
  onChanged: () => Promise<void>;
}) {
  const [assets, setAssets] = useState<Assets | null>(null),
    [busy, setBusy] = useState<string | null>(null);
  const refresh = useCallback(
    async () => setAssets(await invoke<Assets>("get_embedding_assets")),
    [],
  );
  useEffect(() => {
    void refresh().catch(() => {});
  }, [refresh, settings.imageEmbeddingsEnabled, settings.localModelPath]);
  const run = async (key: string, action: () => Promise<unknown>) => {
    setBusy(key);
    try {
      await action();
      await refresh();
      await onChanged();
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(null);
    }
  };
  return (
    <section
      aria-label="Downloaded embedding models"
      className="space-y-3 rounded-lg border border-af-border p-3 text-xs"
    >
      <p className="font-medium">Downloaded local models</p>
      {(["model", "projector"] as const).map((key) => (
        <div key={key} className="min-w-0 space-y-1">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span>
              {key === "model"
                ? "EmbeddingGemma 2 · Q8"
                : "Image projector · mmproj Q8"}{" "}
              ·{" "}
              {assets?.[key].installed
                ? `Installed (${Math.round(assets[key].sizeBytes / 1024 / 1024)} MB)`
                : "Not installed"}
            </span>
            {assets?.[key].installed ? (
              <Button
                size="sm"
                variant="outline"
                disabled={!!busy}
                onClick={() =>
                  void run(key, () =>
                    invoke("uninstall_embedding_asset", { asset: key }),
                  )
                }
              >
                Uninstall {key === "model" ? "model" : "mmproj"}
              </Button>
            ) : key === "model" ? (
              <Button
                size="sm"
                disabled={!!busy}
                onClick={() =>
                  void run(key, () => invoke("download_local_embedding_model"))
                }
              >
                Download model
              </Button>
            ) : (
              <Button
                size="sm"
                disabled={!!busy || settings.provider !== "local"}
                onClick={() =>
                  void run(key, () => invoke("enable_image_embeddings"))
                }
              >
                Download & enable images
              </Button>
            )}
          </div>
          <p className="break-all text-af-text-3">{assets?.[key].path}</p>
        </div>
      ))}
      {busy && (
        <p role="status">
          Updating {busy === "model" ? "embedding model" : "projector"}… Keep
          the app open.
        </p>
      )}
      <p className="text-af-text-3">
        Uninstall removes app-managed downloads only. Custom GGUF files, meeting
        attachments and saved indexes are retained. Remote image projectors are
        managed on the server.
      </p>
    </section>
  );
}
