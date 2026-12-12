"use client";
import { useEffect, useState } from "react";
import { useConfig } from "@/contexts/ConfigContext";
import { useTranscriptionModels } from "@/hooks/useTranscriptionModels";
import { useDiarizationEngine } from "@/hooks/useDiarizationEngine";
import { setWatchFolders, type WatchFolderConfig } from "@/lib/workspace-api";
import { Button } from "@/components/ui/button";
import { toast } from "sonner";
export function WatchFolderProcessingOptions({
  config,
  onSaved,
}: {
  config: WatchFolderConfig;
  onSaved: (c: WatchFolderConfig) => void;
}) {
  const { transcriptModelConfig } = useConfig();
  const { availableModels, fetchModels, loadingModels } =
    useTranscriptionModels(transcriptModelConfig);
  const { engine, nemotronAvailable, pyannoteAvailable } =
    useDiarizationEngine(true);
  const [auto, setAuto] = useState(config.autoTranscribe ?? true);
  const [options, setOptions] = useState(config.options ?? { diarize: true });
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    void fetchModels();
  }, [fetchModels]);
  useEffect(() => {
    setAuto(config.autoTranscribe ?? true);
    setOptions(config.options ?? { diarize: true });
  }, [config]);
  const change = (
    key: keyof NonNullable<WatchFolderConfig["options"]>,
    value: unknown,
  ) => setOptions((old) => ({ ...old, [key]: value }));
  return (
    <section className="min-w-0 space-y-3 rounded border border-af-border p-3 text-xs">
      <label className="block">
        <input
          type="checkbox"
          checked={auto}
          onChange={(e) => setAuto(e.target.checked)}
        />{" "}
        Automatically transcribe new files
      </label>
      <label className="block">
        Transcription model
        <select
          aria-label="Watch folder transcription model"
          className="mt-1 w-full min-w-0 rounded border border-af-border bg-af-bg p-2"
          disabled={loadingModels || busy}
          value={
            options.provider && options.model
              ? `${options.provider}:${options.model}`
              : ""
          }
          onChange={(e) => {
            const i = e.target.value.indexOf(":");
            setOptions((old) => ({
              ...old,
              provider: i < 0 ? null : e.target.value.slice(0, i),
              model: i < 0 ? null : e.target.value.slice(i + 1),
            }));
          }}
        >
          <option value="">Use saved post-call transcription model</option>
          {availableModels.map((m) => (
            <option
              key={`${m.provider}:${m.name}`}
              value={`${m.provider}:${m.name}`}
            >
              {m.displayName}
            </option>
          ))}
        </select>
      </label>
      <label className="block">
        <input
          type="checkbox"
          checked={options.diarize ?? true}
          onChange={(e) => change("diarize", e.target.checked)}
        />{" "}
        Detect speakers and match saved voice profiles
      </label>
      <label className="block">
        Speaker detection model
        <select
          aria-label="Watch folder speaker model"
          className="mt-1 w-full min-w-0 rounded border border-af-border bg-af-bg p-2"
          value={options.diarizationEngine ?? ""}
          onChange={(e) => change("diarizationEngine", e.target.value || null)}
        >
          <option value="">Use saved speaker model ({engine})</option>
          {nemotronAvailable && (
            <option value="nemotron">NVIDIA Nemotron-3</option>
          )}
          {pyannoteAvailable && <option value="pyannote">Pyannote</option>}
        </select>
      </label>
      {(
        [
          ["summary", "Generate AI summary, title and action items"],
          ["reindex", "Index after transcription / summary"],
          [
            "useFileDate",
            "Use file creation date (modified date if unavailable)",
          ],
        ] as const
      ).map(([key, label]) => (
        <label key={key} className="block">
          <input
            type="checkbox"
            checked={options[key] ?? false}
            onChange={(e) => change(key, e.target.checked)}
          />{" "}
          {label}
        </label>
      ))}
      <p className="text-af-text-3">
        Applies to newly queued files after saving. Failed jobs stay visible in
        the import queue for retry.
      </p>
      <Button
        size="sm"
        disabled={busy}
        onClick={async () => {
          setBusy(true);
          try {
            onSaved(
              await setWatchFolders(
                config.enabled,
                config.folders,
                auto,
                options,
              ),
            );
            toast.success("Watch folder processing saved");
          } catch (e) {
            toast.error(String(e));
          } finally {
            setBusy(false);
          }
        }}
      >
        Save processing options
      </Button>
    </section>
  );
}
