"use client";
import { useEffect, useState } from "react";
import Link from "next/link";
import { invoke } from "@tauri-apps/api/core";
import { Bookmark, Highlighter } from "lucide-react";
import { ANNOTATIONS_CHANGED, TRANSCRIPT_CHANGED, highlightClass } from "@/lib/transcript-editor";
import { onWorkspaceChange } from "@/lib/workspace-api";

type Mark = {
  id: string; transcriptId: string; meetingId: string; meetingTitle: string;
  kind: "bookmark" | "highlight"; quote: string; label: string; color: "yellow" | "green" | "pink";
  transcript: string; speaker: string | null; audioStartTime: number | null;
};
export function GroupBookmarks({ groupId }: { groupId: string }) {
  const [marks, setMarks] = useState<Mark[]>([]);
  const [query, setQuery] = useState("");
  const [bookmarks, setBookmarks] = useState(true), [highlights, setHighlights] = useState(true);
  const [loading, setLoading] = useState(true), [error, setError] = useState("");
  useEffect(() => {
    let active = true, generation = 0;
    setMarks([]);
    const reload = async () => {
      const current = ++generation;
      setLoading(true);
      try {
        const result = await invoke<Mark[]>("get_group_annotations", { groupId });
        if (active && generation === current) { setMarks(result); setError(""); }
      } catch(e) { if(active && generation === current) setError(String(e)); }
      finally { if(active && generation === current) setLoading(false); }
    };
    void reload();
    const refresh = () => { void reload(); };
    window.addEventListener(ANNOTATIONS_CHANGED, refresh);
    window.addEventListener(TRANSCRIPT_CHANGED, refresh);
    const unsubscribe = onWorkspaceChange(["groups", "meetings"], refresh);
    return () => {
      active = false;
      window.removeEventListener(ANNOTATIONS_CHANGED, refresh);
      window.removeEventListener(TRANSCRIPT_CHANGED, refresh);
      unsubscribe();
    };
  }, [groupId]);
  const terms = query.toLocaleLowerCase().trim().split(/\s+/).filter(Boolean);
  const visible = marks.filter(mark => {
    if (!(mark.kind === "bookmark" ? bookmarks : highlights)) return false;
    const text = [mark.meetingTitle, mark.speaker, mark.label, mark.quote || mark.transcript].join(" ").toLocaleLowerCase();
    return terms.every(term => text.includes(term));
  });
  return <div className="space-y-3 p-4">
    <input aria-label="Search group bookmarks and highlights" placeholder="Search bookmarks and highlights" value={query} onChange={event=>setQuery(event.target.value)} className="w-full rounded border border-af-border bg-af-bg p-2 text-sm"/>
    <div className="flex flex-wrap gap-4 text-xs">
      <label className="flex items-center gap-1.5"><input type="checkbox" checked={bookmarks} onChange={event=>setBookmarks(event.target.checked)}/><Bookmark size={14}/>Bookmarks</label>
      <label className="flex items-center gap-1.5"><input type="checkbox" checked={highlights} onChange={event=>setHighlights(event.target.checked)}/><Highlighter size={14}/>Highlights</label>
    </div>
    {error && <p role="alert" className="text-xs text-red-600">{error}</p>}
    {loading && <p role="status" className="text-xs text-af-text-3">Loading bookmarks and highlights…</p>}
    {!loading && !error && visible.length===0 && <p className="text-xs text-af-text-3">{marks.length ? "No bookmarks or highlights match these filters." : "No bookmarks or highlights in this group's meetings yet."}</p>}
    <ul className="max-h-[420px] space-y-2 overflow-auto" aria-busy={loading}>
      {visible.map(mark=><li key={mark.id} className="rounded border border-af-border p-3">
        <Link className="text-sm text-af-accent underline" href={`/meeting-details?id=${encodeURIComponent(mark.meetingId)}&t=${encodeURIComponent(mark.transcriptId)}${mark.audioStartTime==null?"":`&ts=${mark.audioStartTime}`}`}>{mark.meetingTitle}</Link>
        <p className="mt-1 text-xs text-af-text-3">{mark.kind==="bookmark"?"Bookmark":"Highlight"}{mark.speaker?` · ${mark.speaker}`:""}{mark.audioStartTime==null?"":` · ${Math.floor(mark.audioStartTime/60)}:${String(Math.floor(mark.audioStartTime%60)).padStart(2,"0")}`}</p>
        <p className={`mt-2 whitespace-pre-wrap break-words text-sm ${highlightClass(mark.kind==="highlight"?mark.color:undefined)}`}>{mark.quote||mark.transcript}</p>
        {mark.label&&<p className="mt-2 whitespace-pre-wrap break-words text-xs text-af-text-3">{mark.label}</p>}
      </li>)}
    </ul>
  </div>;
}
