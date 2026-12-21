"use client";
import {mediaPreview} from '@/lib/media-preview-queue';
import {librarySession} from '@/lib/library-session';
import {connectionScope} from '@/lib/server-api';
import { useEffect, useState } from "react";
import { invoke, convertFileSrc } from "@/lib/desktop-api";
export function AttachmentPreview({ chunkId,compact=false }: { chunkId: string;compact?:boolean }) {
  const [src, setSrc] = useState("");
  useEffect(() => {
    let active = true;
    setSrc("");
    const scope=librarySession()?connectionScope(librarySession()!):'local';
    void mediaPreview(`${scope}:attachment:${chunkId}`,()=>{
      if((librarySession()?connectionScope(librarySession()!):'local')!==scope)throw new Error('Library changed');
      return invoke<string>("attachment_preview", { chunkId });
    })
      .then((s) => {
        if (active&&(librarySession()?connectionScope(librarySession()!):'local')===scope) setSrc(s);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [chunkId]);
  return src ? (
    <img
      src={convertFileSrc(src)}
      alt="Indexed attachment frame"
      className={compact?"h-16 w-24 shrink-0 rounded border border-af-border object-contain":"max-h-40 max-w-full object-contain"}
    />
  ) : null;
}
