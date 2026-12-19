"use client";
import { useState, useEffect } from "react";
import { invoke, convertFileSrc } from "@/lib/desktop-api";
import {isRemoteLibrary,isLocalCapture} from "@/lib/library-session";
import { ImageIcon } from "lucide-react";
export function SearchImagePreview({
  meetingId,
  imageId,
}: {
  meetingId: string;
  imageId: string;
}) {
  const [path, setPath] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    setPath(null);
    if(isRemoteLibrary()&&!isLocalCapture(meetingId)){
      void invoke<string>("get_search_image_preview",{meetingId,imageId}).then(value=>{if(active)setPath(value);}).catch(()=>{});
      return()=>{active=false;};
    }
    void invoke<Array<{ id: string; path: string }>>("list_meeting_images", {
      meetingId,
      live: false,
    })
      .then((rows) => {
        if (active) setPath(rows.find((i) => i.id === imageId)?.path ?? null);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [meetingId, imageId]);
  return path ? (
    <img
      src={convertFileSrc(path)}
      alt="Matching meeting screenshot"
      className="h-16 w-24 shrink-0 rounded border border-af-border object-contain"
    />
  ) : (
    <ImageIcon className="h-8 w-8 shrink-0 text-af-text-3" />
  );
}
