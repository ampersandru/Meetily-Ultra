 'use client';
import {useEffect,useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
import type {LiveLine} from '@/lib/live-context';
export function LiveSearch({lines,onJumpTo}:{lines:LiveLine[];onJumpTo:(id:string)=>void}){
 const [query,setQuery]=useState(''),[mode,setMode]=useState('keyword');useEffect(()=>{let active=true;void invoke<{defaultSearchMode:string}>('get_embedding_settings').then(s=>{if(active)setMode(s.defaultSearchMode)}).catch(()=>{});return()=>{active=false}},[]);
 const terms=query.trim().toLowerCase().split(/\s+/).filter(Boolean),hits=terms.length?lines.filter(l=>terms.some(term=>l.text.toLowerCase().includes(term))):[];
 return <section className="h-full overflow-auto p-4 text-sm"><input aria-label="Search live transcript" placeholder="Search this call…" value={query} onChange={e=>setQuery(e.target.value)} className="w-full rounded border border-af-border bg-af-bg p-2"/><p className="my-3 text-xs text-af-text-3">Configured method: {mode}. While recording, search uses keywords to keep transcription running. Semantic search and find/replace are available after the meeting is saved.</p><p className="mb-2 text-xs">{hits.length} matching segments</p>{hits.map(l=><button key={l.id} className="mb-2 block w-full rounded border border-af-border p-2 text-left" onClick={()=>onJumpTo(l.id)}><span className="text-xs text-af-accent">{Math.floor(l.time/60)}:{String(Math.floor(l.time%60)).padStart(2,'0')} · {l.speaker}</span><p className="mt-1 whitespace-pre-wrap">{l.text}</p></button>)}</section>
}
