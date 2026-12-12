"use client";
import { useMemo } from "react";
import { timedTranscriptText } from "@/lib/timed-transcript-text";
import type { EditorLine } from "@/lib/transcript-editor";
import type { WordTiming } from "@/types";
export function EditorPlaybackText({
  line,
  onSeek,
}: {
  line: EditorLine;
  onSeek?: (time: number) => void;
}) {
  const timed = useMemo(() => {
    try {
      const words: WordTiming[] = JSON.parse(line.words || "[]");
      if (
        !Array.isArray(words) ||
        !words.length ||
        words.some(
          (w, i) =>
            typeof w.text !== "string" ||
            !Number.isFinite(w.startTime) ||
            !Number.isFinite(w.endTime) ||
            w.startTime < 0 ||
            w.endTime < w.startTime ||
            (i > 0 && w.startTime < words[i - 1].startTime),
        )
      )
        return null;
      const pieces = timedTranscriptText(line.transcript, words);
      return pieces?.map((text, i) => ({
        text,
        time: words[i].startTime / 1000,
      }));
    } catch {
      return null;
    }
  }, [line.words, line.transcript]);
  const pieces =
    timed ??
    line.transcript
      .split(/(\s+)/u)
      .filter(Boolean)
      .map((text) => ({ text, time: line.audioStartTime }));
  return (
    <p className="whitespace-pre-wrap break-words">
      {pieces.map(({ text, time }, i) =>
        onSeek && time != null && text.trim() ? (
          <button
            key={i}
            type="button"
            className="inline rounded text-left hover:bg-af-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-af-accent"
            aria-label={`Play from word ${text.trim()}`}
            title={
              timed
                ? `Play from ${time.toFixed(2)} seconds`
                : "Word timing unavailable; play from segment start"
            }
            onClick={() => {
              if (window.getSelection()?.isCollapsed === false) return;
              onSeek(time);
            }}
          >
            {text}
          </button>
        ) : (
          <span key={i}>{text}</span>
        ),
      )}
    </p>
  );
}
