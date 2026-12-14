"use client";
import { Fragment } from "react";
import { InlineTranscriptTools } from "./InlineTranscriptTools";
import { markedPieces, projectAnnotations, highlightClass, type Annotation } from "@/lib/transcript-editor";
import { timedTranscriptText } from "@/lib/timed-transcript-text";
import { visibleTranscriptParts, type TranscriptPart, type TranscriptTurn } from "@/lib/transcript-turns";
import { cleanTranscriptText } from "@/lib/labs";
function shownText(text:string,mode:"tidy"|"clean"|"verbatim"){
  if(mode==="verbatim")return text;
  if(mode==="clean")return cleanTranscriptText(text);
  return text.replace(/\b(?:uh|um|er|ah|hmm|hm|eh)\b[,\s]*/gi," ").replace(/\s+/g," ").trim();
}
function CanonicalText({part,text,mode,wordTimestamps,time,onSeek,annotations,onAnnotate,inline}:{part:TranscriptPart;text:string;mode:"tidy"|"clean"|"verbatim";wordTimestamps:boolean;time?:number|null;onSeek?:(time:number)=>void;annotations:Annotation[];onAnnotate?:(mark:Annotation)=>Promise<void>;inline:boolean}){
  const id=part.sourceId??part.id;
  const stored=annotations.filter(mark=>mark.transcriptId===id);
  const base=part.sourceTextOffset??0;
  const shown=shownText(text,mode)||text;
  const marks=projectAnnotations(shown,part.text,stored,base);
  const words=wordTimestamps&&text===part.text?timedTranscriptText(part.text,part.words??[]):null;
  const timedMarks=projectAnnotations(part.text,part.text,stored,base);
  let offset=0;
  return <InlineTranscriptTools showBookmark={false} inline={inline} id={id} text={part.text} base={base} bookmarked={stored.some(mark=>mark.kind==="bookmark")} onAnnotate={!part.provisional?onAnnotate:undefined}>
    <span data-annotation-text data-transcript-source={id}>
      {words?part.words!.map((word,index)=>{
        const start=offset;offset+=words[index].length;
        const next=part.words![index+1];
        const active=time!=null&&time*1000>=word.startTime&&time*1000<=Math.min(word.endTime+150,next?.startTime??Infinity);
        return <span key={word.wordID} title={onSeek?`Play from ${(word.startTime/1000).toFixed(2)}s`:undefined} onClick={onSeek?event=>{event.stopPropagation();if(window.getSelection()?.isCollapsed!==false)onSeek(word.startTime/1000);}:undefined} className={`${onSeek?"cursor-pointer hover:text-af-accent hover:bg-af-accent/20":""} ${active?"rounded-sm bg-af-accent/25 text-af-accent font-semibold":""}`}>
          {markedPieces(words[index],projectAnnotations(words[index],words[index],timedMarks,start)).map((piece,i)=><span key={i} className={highlightClass(piece.color)}>{piece.text}</span>)}
        </span>;
      }):markedPieces(shown,marks).map((piece,index)=><span key={index} className={highlightClass(piece.color)}>{onSeek?piece.text.split(/(\s+)/).map((word,i)=><span key={i} title="Word timing unavailable; play from segment start. Use Align words to audio for precise seeking." className="cursor-pointer hover:text-af-accent" onClick={()=>{if(window.getSelection()?.isCollapsed!==false)onSeek(part.timestamp);}}>{word}</span>):piece.text}</span>)}
    </span>
  </InlineTranscriptTools>;
}
export function TranscriptTurnText({turn,text,mode,wordTimestamps,time,onSeek,annotations,onAnnotate}:{turn:TranscriptTurn;text:string;mode:"tidy"|"clean"|"verbatim";wordTimestamps:boolean;time?:number|null;onSeek?:(time:number)=>void;annotations:Annotation[];onAnnotate?:(mark:Annotation)=>Promise<void>}){
  // Character-reveal text is a prefix of the grouped row. Retained near-live
  // previews may be longer than incoming data; those have no annotation owner.
  const prefix=turn.text.startsWith(text);
  const parts=prefix?visibleTranscriptParts(turn,text):[{part:{...turn,text},text,separator:""}];
  const owner=parts.find(({part})=>!part.provisional)?.part;
  const bookmarkId=owner?.sourceId??owner?.id;
  return <div className="relative pr-7 text-sm leading-relaxed text-af-text whitespace-pre-wrap select-text">
    {prefix&&owner&&bookmarkId&&onAnnotate&&<div className="absolute right-0 top-0"><InlineTranscriptTools id={bookmarkId} text={owner.text} bookmarked={annotations.some(mark=>mark.transcriptId===bookmarkId&&mark.kind==='bookmark')} onAnnotate={onAnnotate}>{null}</InlineTranscriptTools></div>}
    {parts.map(({part,text:visible,separator})=><Fragment key={part.id}>{separator}<CanonicalText part={part} text={visible} mode={mode} wordTimestamps={wordTimestamps} time={time} onSeek={onSeek} annotations={prefix?annotations:[]} onAnnotate={prefix?onAnnotate:undefined} inline={parts.length>1}/></Fragment>)}
  </div>;
}
