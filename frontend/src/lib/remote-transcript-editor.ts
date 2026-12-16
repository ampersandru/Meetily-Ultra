import {sha256} from '@noble/hashes/sha2.js';
import type {ServerMeeting} from './server-api';
import type {Annotation,TranscriptDocument} from './transcript-editor';
type Snapshot={transcripts:ServerMeeting['content']['transcripts'];annotations:Annotation[]};
const meta=(m:ServerMeeting):Record<string,any>=>m.content.metadata&&typeof m.content.metadata==='object'&&!Array.isArray(m.content.metadata)?m.content.metadata as Record<string,any>:{};
function snapshot(m:ServerMeeting):Snapshot{return structuredClone({transcripts:m.content.transcripts,annotations:meta(m).annotations??[]});}
function canonical(value:any):any{return Array.isArray(value)?value.map(canonical):value&&typeof value==='object'?Object.fromEntries(Object.keys(value).sort().map(key=>[key,canonical(value[key])])):value;}
function hash(value:unknown){return Array.from(sha256(new TextEncoder().encode(JSON.stringify(canonical(value)))),b=>b.toString(16).padStart(2,'0')).join('');}
const idOf=(m:ServerMeeting,t:Record<string,unknown>,i:number)=>String(t.id??`${m.id}-${i}`);
export function remoteDocument(m:ServerMeeting):TranscriptDocument{
 const history=meta(m).transcript_history;
 const lines=m.content.transcripts.map((t,i)=>({id:idOf(m,t,i),transcript:String(t.transcript??t.text??''),timestamp:String(t.timestamp??''),speaker:t.speaker as string??null,audioStartTime:t.audio_start_time as number??t.start as number??null,audioEndTime:t.audio_end_time as number??t.end as number??null,words:t.words?typeof t.words==='string'?t.words:JSON.stringify(t.words):null}));
 return {revision:m.revision,basis:hash(snapshot(m)),lines,annotations:meta(m).annotations??[],canUndo:history?.head===hash(snapshot(m))&&!!history?.undo?.length,canRedo:history?.head===hash(snapshot(m))&&!!history?.redo?.length};
}
/** The server PUT performs revision CAS. History stores transcript/marks only so
 * Undo never rolls back unrelated notes, contact edits or a newly generated summary. */
export function mutateRemoteTranscript(m:ServerMeeting,revision:number,expected:string,e:Record<string,any>):void{
 if(m.revision!==revision||remoteDocument(m).basis!==expected)throw new Error('Transcript changed. Keep your draft and refresh.');
 const metadata=meta(m);const before=snapshot(m);const stored=metadata.transcript_history;const history=structuredClone(stored?.head===hash(before)?stored:{undo:[],redo:[]}) as {undo:Snapshot[];redo:Snapshot[];head?:string};
 if(e.kind==='undo'||e.kind==='redo'){
  const from=e.kind==='undo'?history.undo:history.redo,to=e.kind==='undo'?history.redo:history.undo;const state=from.pop();if(!state)throw new Error('No transcript history available.');to.push(before);m.content.transcripts=state.transcripts;metadata.annotations=state.annotations;
 }else{
  const rows:Array<Record<string,any>&{id:string}>=m.content.transcripts.map((t,i)=>({...t,id:idOf(m,t,i)}));let marks=structuredClone(metadata.annotations??[]) as Annotation[];
  const text=(t:Record<string,any>)=>String(t.transcript??t.text??'');
  const change=(t:Record<string,any>,value:string)=>{if(typeof value!=='string'||value.length>200000)throw new Error('Segment is too long.');if(text(t)!==value){marks=remapMarks(marks,t.id,text(t),value);t.transcript=value;t.text=value;t.words=null;}};
  if(e.kind==='replace'){
   if(!Array.isArray(e.changes)||!e.changes.length||e.changes.length>25000)throw new Error('Invalid replacements.');const seen=new Set();
   for(const c of e.changes){const row=rows.find(t=>t.id===c.id);if(!row||seen.has(c.id)||text(row)!==c.before)throw new Error('Replacement source changed.');seen.add(c.id);change(row,c.after);}
  }else if(e.kind==='insert'){
   if(!e.text?.trim()||!Number.isFinite(e.time)||!Number.isFinite(e.endTime)||e.time<0||e.endTime<=e.time)throw new Error('Enter text and a valid recording-relative range.');
   if(e.speaker&&!rows.some(t=>t.speaker===e.speaker))throw new Error('Choose an existing speaker.');
   rows.push({id:crypto.randomUUID(),text:e.text,transcript:e.text,timestamp:new Date().toISOString(),speaker:e.speaker??null,audio_start_time:e.time,audio_end_time:e.endTime,source:'manual',words:null});rows.sort((a,b)=>Number(a.audio_start_time??a.start??Infinity)-Number(b.audio_start_time??b.start??Infinity));
  }else if(e.kind==='annotate'){
   const a={...e.annotation,id:crypto.randomUUID()} as Annotation;const row=rows.find(t=>t.id===a.transcriptId);
   if(!row||!['bookmark','highlight'].includes(a.kind)||!['yellow','green','pink'].includes(a.color)||a.label.length>500)throw new Error('Invalid annotation.');
   if(a.kind==='highlight'&&(!a.quote||!text(row).includes(a.quote)||(a.startOffset!=null&&text(row).slice(a.startOffset,a.endOffset??undefined)!==a.quote)))throw new Error('Highlight text changed.');
   if(a.kind!=='bookmark'||!marks.some(mark=>mark.kind==='bookmark'&&mark.transcriptId===a.transcriptId))marks.push(a);
  }else if(e.kind==='unannotate'){marks=marks.filter(a=>a.id!==e.id);
  }else if(e.kind==='annotation_note'){const a=marks.find(a=>a.id===e.id);if(!a||typeof e.text!=='string'||e.text.length>500)throw new Error('Invalid annotation note.');a.label=e.text;
  }else{
   const i=rows.findIndex(t=>t.id===e.id);if(i<0)throw new Error('Transcript no longer exists.');const row=rows[i];
   if(e.kind==='edit')change(row,e.text);
   else if(e.kind==='align'){if(text(row)!==e.text)throw new Error('Text changed during alignment.');row.words=e.words;}
   else if(e.kind==='delete'){rows.splice(i,1);marks=marks.filter(a=>a.transcriptId!==e.id);}
   else if(e.kind==='split'){
    const chars=Array.from(text(row));const start=Number(row.audio_start_time??row.start),end=Number(row.audio_end_time??row.end);
    if(!Number.isInteger(e.offset)||e.offset<=0||e.offset>=chars.length||!Number.isFinite(e.time)||!(e.time>start&&e.time<end))throw new Error('Choose a split inside the text and audio range.');
    const left=chars.slice(0,e.offset).join('').trimEnd(),right=chars.slice(e.offset).join('').trimStart();if(!left||!right)throw new Error('Both segments need text.');
    const next={...row,id:crypto.randomUUID(),text:right,transcript:right,audio_start_time:e.time,audio_end_time:end,duration:end-e.time,words:null};change(row,left);row.audio_end_time=e.time;row.duration=e.time-start;rows.splice(i+1,0,next);
   }else if(e.kind==='merge'){
    const next=rows[i+1];if(!next||!row.speaker||next.speaker!==row.speaker||row.source!==next.source||row.audio_end_time==null||next.audio_start_time==null||next.audio_end_time==null||Number(row.audio_end_time)>Number(next.audio_start_time))throw new Error('Merge requires adjacent non-overlapping turns from the same speaker and source.');
    change(row,`${text(row).trimEnd()} ${text(next).trimStart()}`);row.audio_end_time=next.audio_end_time;row.duration=Number(row.audio_end_time)-Number(row.audio_start_time);rows.splice(i+1,1);marks=marks.filter(a=>a.transcriptId!==next.id||a.kind==='bookmark').map(a=>a.transcriptId===next.id?{...a,transcriptId:row.id}:a);
   }else throw new Error('Unknown transcript edit.');
  }
  history.undo.push(before);history.redo=[];m.content.transcripts=rows;metadata.annotations=marks;
 }
 history.undo=history.undo.slice(-20);history.redo=history.redo.slice(-20);
 const historyBytes=()=>new TextEncoder().encode(JSON.stringify(history)).byteLength;
 while(historyBytes()>6_000_000&&(history.undo.length>1||history.redo.length>1)){if(history.undo.length>1)history.undo.shift();else history.redo.shift();}
 if(historyBytes()>8_000_000)throw new Error('Transcript exceeds the undo history safety limit.');
 if(JSON.stringify(before.transcripts)!==JSON.stringify(m.content.transcripts))delete metadata.embedding;m.content.metadata=metadata;history.head=hash(snapshot(m));metadata.transcript_history=history;
}

/** Keep unaffected highlight ranges; relocate an intersecting quote only when unique. */
function remapMarks(marks:Annotation[],id:string,before:string,after:string):Annotation[]{
 let prefix=0;while(prefix<Math.min(before.length,after.length)&&before[prefix]===after[prefix])prefix++;
 let suffix=0;while(suffix<Math.min(before.length,after.length)-prefix&&before[before.length-1-suffix]===after[after.length-1-suffix])suffix++;
 return marks.flatMap(a=>{if(a.transcriptId!==id||a.kind==='bookmark')return[a];const start=a.startOffset,end=a.endOffset;if(start==null||end==null)return after.includes(a.quote)?[a]:[];if(end<=prefix)return[a];if(start>=before.length-suffix)return[{...a,startOffset:start+after.length-before.length,endOffset:end+after.length-before.length}];const found=after.indexOf(a.quote);return found>=0&&after.lastIndexOf(a.quote)===found?[{...a,startOffset:found,endOffset:found+a.quote.length}]:[];});
}
