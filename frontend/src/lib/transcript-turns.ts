import type { TranscriptSegmentData } from "@/types";
import type { ImageTranscriptSegment } from "./transcript-image-layout";
import { speakerKey } from "@/utils/speakerUtils";
export type TranscriptPart = TranscriptSegmentData & Partial<ImageTranscriptSegment> & { separatorBefore?: string };
export interface TranscriptTurn extends TranscriptPart {
  memberIds: string[];
  parts: TranscriptPart[];
}
/** Group display rows only; each source slice retains its own ID, offsets and timings. */
export function mergeTranscriptTurns(segments: TranscriptPart[], maxGapSecs=2.5, maxDurationSecs=Infinity): TranscriptTurn[] {
  const out:TranscriptTurn[]=[];
  for(const segment of segments){
    const last=out[out.length-1];
    const gap=last ? segment.timestamp-(last.endTime??last.timestamp) : Infinity;
    const end=Math.max(last?.endTime??last?.timestamp??segment.timestamp,segment.endTime??segment.timestamp);
    // ASR windows may overlap even for consecutive speech. Order by start,
    // rather than requiring the next window to begin after the prior end.
    const chronological=!last||segment.timestamp>=last.parts[last.parts.length-1].timestamp;
    if(last&&!last.imagesAfter?.length&&last.speakerChannel===segment.speakerChannel&&speakerKey(last.speaker)===speakerKey(segment.speaker)&&chronological&&gap<=maxGapSecs&&end-last.timestamp<=maxDurationSecs){
      const separator=/\s$/.test(last.text)||/^\s/.test(segment.text)?"":" ";
      last.parts.push({...segment,separatorBefore:separator});
      last.text+=separator+segment.text;
      last.endTime=end;
      last.memberIds=[...new Set([...last.memberIds,segment.sourceId??segment.id])];
      last.imagesAfter=segment.imagesAfter;
      if(segment.translatedText!==undefined)last.translatedText=[last.translatedText,segment.translatedText].filter(Boolean).join(" ");
      last.provisional=last.provisional||segment.provisional;
      last.displayOnlySpeakerTurn=last.displayOnlySpeakerTurn||segment.displayOnlySpeakerTurn;
      if(segment.confidence!=null)last.confidence=Math.min(last.confidence??1,segment.confidence);
      if(last.words||segment.words)last.words=[...(last.words??[]),...(segment.words??[])];
    }else{out.push({...segment,memberIds:[segment.sourceId??segment.id],parts:[{...segment,separatorBefore:""}]});}
  }
  return out;
}
export function visibleTranscriptParts(turn:TranscriptTurn,text:string):Array<{part:TranscriptPart;text:string;separator:string}>{
  let remaining=text.length;
  const result:Array<{part:TranscriptPart;text:string;separator:string}>=[];
  for(const part of turn.parts){
    const separator=(part.separatorBefore??"").slice(0,remaining);remaining-=separator.length;
    if(remaining<=0)break;
    const shown=part.text.slice(0,remaining);
    result.push({part,text:shown,separator});remaining-=shown.length;
  }
  return result;
}
