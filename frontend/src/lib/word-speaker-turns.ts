import { useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { toast } from 'sonner';
import type { TranscriptSegmentData } from '@/types';
import { useCohereLabs } from './cohere-labs';
export interface WordSpeakerProjection { id:string; turns:Array<{text:string;speaker:string;timestamp:number;endTime:number;words:NonNullable<TranscriptSegmentData['words']>}> }
export function projectWordSpeakerTurns(segments:TranscriptSegmentData[],projections:WordSpeakerProjection[]):TranscriptSegmentData[] {
  const byId=new Map(projections.map(p=>[p.id,p]));
  return segments.flatMap(segment=>{
    const projected=byId.get(segment.id);
    if(!projected || !projected.turns.length || projected.turns.map(t=>t.text).join('')!==segment.text) return [segment];
    const words=projected.turns.flatMap(t=>t.words);
    const original=segment.words ?? [];
    if(words.length!==original.length || words.some((word,i)=>word.wordID!==original[i].wordID || word.text!==original[i].text || word.startTime!==original[i].startTime || word.endTime!==original[i].endTime)) return [segment];
    let sourceOffset=segment.sourceTextOffset??0;
    return projected.turns.map((turn,index)=>{const offset=sourceOffset;sourceOffset+=turn.text.length;return {...segment,...turn,id:`${segment.id}:word-speaker:${index}`,sourceId:segment.id,sourceTextOffset:offset,displayOnlySpeakerTurn:true};});
  });
}
export function useWordSpeakerTurns(segments:TranscriptSegmentData[],recording:boolean):TranscriptSegmentData[] {
  const labs=useCohereLabs();
  useEffect(()=>{
    if(recording || !labs.wordSpeakerTurns)return;
    let disposed=false;
    const sub=listen<{error:string}>('word-speaker-turns-error',event=>{
      if(!disposed)toast.warning('Speaker labels saved; word-aware display unavailable',{description:event.payload.error});
    });
    return()=>{disposed=true;void sub.then(unlisten=>unlisten()).catch(()=>{});};
  },[recording,labs.wordSpeakerTurns]);
  const key=useMemo(()=>JSON.stringify(segments.map(s=>[s.id,s.text,s.speaker,s.words])),[segments]);
  const [cache,setCache]=useState<{key:string;projections:WordSpeakerProjection[]}>({key:'',projections:[]});
  useEffect(()=>{
    let disposed=false;
    if(recording || !labs.wordSpeakerTurns || !segments.length)return;
    const load=async()=>{
      const projections:WordSpeakerProjection[]=[];
      for(let offset=0;offset<segments.length;offset+=500){
        const rows=await invoke<WordSpeakerProjection[]>('get_word_speaker_turns',{transcriptIds:segments.slice(offset,offset+500).map(s=>s.id)});
        if(disposed)return;projections.push(...rows);
      }
      setCache({key,projections});
    };
    void load().catch(error=>{if(!disposed){console.error('Word-aware speaker display unavailable',error);setCache({key,projections:[]});}});
    return()=>{disposed=true;};
  },[key,segments,recording,labs.wordSpeakerTurns]);
  return useMemo(()=>!recording && labs.wordSpeakerTurns && cache.key===key ? projectWordSpeakerTurns(segments,cache.projections) : segments,[segments,recording,labs.wordSpeakerTurns,cache,key]);
}
