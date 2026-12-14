"use client";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
export function AttachmentPreview({ chunkId }: { chunkId: string }) {
  const [src, setSrc] = useState("");
  useEffect(() => {
    let active = true;
    void invoke<string>("attachment_preview", { chunkId })
      .then((s) => {
        if (active) setSrc(s);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [chunkId]);
  return src ? (
    <img
      src={src}
      alt="Indexed attachment frame"
      className="max-h-40 max-w-full object-contain"
    />
  ) : null;
}
