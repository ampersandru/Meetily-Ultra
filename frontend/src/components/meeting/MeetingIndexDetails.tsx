"use client";
import { useEffect, useState, useRef } from "react";
import { invoke } from "@/lib/desktop-api";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
} from "@/components/ui/dialog";
import {INDEX_CHANGED} from '@/lib/transcript-editor';
import { Button } from "@/components/ui/button";
export function MeetingIndexDetails({
  meetingId,
  indexed,
}: {
  meetingId: string;
  indexed: boolean;
}) {
  const [open, setOpen] = useState(false),
    [data, setData] = useState<any>(null),
    [busy, setBusy] = useState(false),
    [error, setError] = useState("");
  const [queued,setQueued]=useState(false);
  useEffect(()=>{let active=true;const poll=()=>void invoke<string[]>("get_indexing_meetings").then(ids=>{if(active)setQueued(ids.includes(meetingId));}).catch(()=>{});poll();const timer=setInterval(poll,1000);return()=>{active=false;clearInterval(timer);};},[meetingId]);
  const activeMeeting = useRef(meetingId);
  activeMeeting.current = meetingId;
  useEffect(() => {
    setOpen(false);
    setBusy(false);
    setData(null);
    setError("");
  }, [meetingId]);
  useEffect(() => {
    let gone = false;
    if (open) {
      setData(null);
      setError("");
      void invoke("get_meeting_index_details", { meetingId })
        .then((d) => {
          if (!gone) setData(d);
        })
        .catch((e) => {
          if (!gone) setError(String(e));
        });
    }
    return () => {
      gone = true;
    };
  }, [open, meetingId]);
  return (
    <>
      <button
        className="text-xs underline decoration-dotted underline-offset-4 hover:text-af-accent"
        onClick={() => setOpen(true)}
      >
        {indexed ? "Indexed for search" : "Not indexed"}
      </button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-h-[85vh] overflow-auto">
          <DialogHeader>
            <DialogTitle>Meeting search index</DialogTitle>
            <DialogDescription>
              Stored vector coverage and content statistics for this meeting.
            </DialogDescription>
          </DialogHeader>
          {data && (
            <div className="space-y-3 text-sm">
              <p>
                Selected provider: {data.provider} ·{" "}
                {data.activeModel || "None"}
              </p>
              <p>
                Transcript: {data.transcriptSegments} segments ·{" "}
                {data.transcriptCharacters.toLocaleString()} characters
              </p>
              {data.videoSources?.length>0&&<section className="space-y-2 rounded border border-af-border p-3"><h3 className="font-medium">Video frame indexing</h3><p className="text-xs text-af-text-3">Visual frame embeddings and OCR are indexed separately from the transcript. A transcript index does not mean the video frames were indexed.</p>{data.videoSources.map((video:any)=><div key={video.id} className="text-xs"><p>{video.name} · {video.status} · {video.chunks} passages · {video.visualEmbedded??0}/{video.visualTotal??0} visual frames{video.incompleteCoverage?' · partial semantic coverage':''}</p>{video.coverage&&<p>{video.coverage.sampled_frames} frames sampled at {Number(video.coverage.interval_seconds).toFixed(1)}s intervals{video.coverage.duration_known?' across the video':' (duration unknown; coverage may be partial)'}</p>}{video.error&&<p role="alert">{video.error}</p>}<Button size="sm" variant="outline" disabled={busy||['queued','running','cancel_requested'].includes(video.status)} onClick={()=>{const selected=meetingId;setBusy(true);setError('');void invoke('index_video_asset',{meetingId:selected,assetId:video.id}).then(()=>invoke('get_meeting_index_details',{meetingId:selected})).then(next=>{if(activeMeeting.current===selected)setData(next);}).catch(e=>{if(activeMeeting.current===selected)setError(String(e));}).finally(()=>{if(activeMeeting.current===selected)setBusy(false);});}}>Index video</Button></div>)}<button className="text-xs underline" onClick={()=>void invoke('get_meeting_index_details',{meetingId}).then(next=>{if(activeMeeting.current===meetingId)setData(next);}).catch(e=>setError(String(e)))}>Refresh video status</button></section>}
              {data.records.length === 0 && (
                <p>No content has been vectorized.</p>
              )}
              {data.records.map((row: any, i: number) => (
                <article
                  key={i}
                  className="rounded border border-af-border p-3"
                >
                  <strong>{row.source}</strong>
                  {row.requiresReindex&&<p role="status" className="text-xs text-amber-600">Embedding model or input format changed. Reindex this meeting to include it in semantic search.</p>}
                  {row.incompleteCoverage&&<p role="status" className="text-xs text-amber-600">Semantic coverage: {row.embeddedPassages} of {row.totalPassages} passages. Keyword search includes current text; semantic search covers embedded passages only.</p>}
                  <p className="break-all text-xs">
                    {row.model}
                    {row.model === data.activeModel ? " · Active model" : ""}
                  </p>
                  <p>
                    {row.chunks} chunks · {row.dimensions} dimensions ·{" "}
                    {row.characters.toLocaleString()} characters ·{" "}
                    {(row.bytes / 1024).toFixed(1)} KiB vectors
                  </p>
                  <p className="text-xs text-af-text-3">
                    Indexed: {typeof row.indexedAt==='number'?new Date(row.indexedAt*1000).toLocaleString():row.indexedAt}
                  </p>
                </article>
              ))}
              <details>
                <summary>Indexed excerpts (up to 20)</summary>
                {data.samples?.map((s: any, i: number) => (
                  <p
                    key={i}
                    className="my-2 rounded border border-af-border p-2 text-xs"
                  >
                    <strong>
                      {s.source} · chunk {s.index}
                    </strong>
                    <br />
                    {s.text}{s.stale&&<span className="block text-af-text-3">Current transcript preview; this older index did not retain its source text. Reindex to store the exact excerpt.</span>}
                  </p>
                ))}
              </details>
              <p className="text-xs text-af-text-3">
                Only listed sources were vectorized. Recent edits may require
                reindexing. Images and video frames appear as their own listed sources when enabled.
              </p>
            </div>
          )}
          {error && (
            <p role="alert" className="text-red-600">
              {error}
            </p>
          )}
          <Button
            disabled={busy||queued}
            onClick={() =>
              void (async () => {
                setBusy(true);
                setError("");
                try {
                  await invoke("index_meeting_embeddings", { meetingId });
                  window.dispatchEvent(new CustomEvent(INDEX_CHANGED,{detail:{meetingId}}));
                  const next=await invoke("get_meeting_index_details",{meetingId});
                  if(activeMeeting.current===meetingId)setData(next);
                } catch (e) {
                  if(activeMeeting.current===meetingId)setError(String(e));
                } finally {
                  if(activeMeeting.current===meetingId)setBusy(false);
                }
              })()
            }
          >
            {busy||queued ? "Indexing queued / running…" : "Reindex this meeting"}
          </Button>
        </DialogContent>
      </Dialog>
    </>
  );
}
