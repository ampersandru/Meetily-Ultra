"use client";
import {mediaPreview} from '@/lib/media-preview-queue';
import {librarySession} from '@/lib/library-session';
import {connectionScope} from '@/lib/server-api';
import { useEffect, useState } from "react";
import { invoke } from "@/lib/desktop-api";
import { Film } from "lucide-react";
export function SearchVideoPreview({
  meetingId,
  frameId,
}: {
  meetingId: string;
  frameId: string;
}) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    setSrc(null);
    const scope=librarySession()?connectionScope(librarySession()!):'local';
    void mediaPreview(`${scope}:${meetingId}:${frameId}`,()=>{
      if((librarySession()?connectionScope(librarySession()!):'local')!==scope)throw new Error('Library changed');
      return invoke<string>("get_video_frame_preview", { meetingId, frameId });
    })
      .then((value) => {
        if (active&&(librarySession()?connectionScope(librarySession()!):'local')===scope) setSrc(value);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [meetingId, frameId]);
  return src ? (
    <img
      src={src}
      alt="Matching video frame"
      className="h-16 w-24 shrink-0 rounded border border-af-border object-contain"
    />
  ) : (
    <Film className="h-8 w-8 shrink-0 text-af-text-3" />
  );
}
