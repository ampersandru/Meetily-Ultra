import {expect,test} from "bun:test";
import {mergeInterleavedSpeakerTurns,liveTurnIdentity} from "../../src/lib/nearLiveCaptions";
import {mergeTranscriptTurns,visibleTranscriptParts} from "../../src/lib/transcript-turns";
const row=(id:string,start:number,end:number,speaker="Lydia")=>({id,timestamp:start,endTime:end,speaker,text:`Text ${id}`});
test("short same-speaker fragments combine up to the configured minute without changing sources",()=>{
 const input=Array.from({length:61},(_,i)=>row(String(i),i,i+1));
 const original=JSON.stringify(input);
 const turns=mergeTranscriptTurns(input,2.5,60);
 expect(turns).toHaveLength(2);expect(turns[0].parts).toHaveLength(60);
 expect(turns[0].memberIds).toEqual(input.slice(0,60).map(x=>x.id));
 expect(JSON.stringify(input)).toBe(original);
});
test("speaker changes, pauses and screenshots retain display boundaries",()=>{
 expect(mergeTranscriptTurns([row("a",0,1),row("b",1,2,"Other"),row("c",6,7)])).toHaveLength(3);
 expect(mergeTranscriptTurns([{...row("a",0,1),imagesAfter:[{}] as any},row("b",1,2)])).toHaveLength(2);
});
test("source offsets and word timings survive grouping and streaming",()=>{
 const words=[{wordID:"word-1",text:"Text b",startTime:1000,endTime:2000}];
 const turn=mergeTranscriptTurns([row("a",0,1),{...row("b",1,2),sourceId:"canonical",sourceTextOffset:8,words}])[0];
 expect(turn.parts[1].sourceId).toBe("canonical");expect(turn.parts[1].sourceTextOffset).toBe(8);
 expect(turn.parts[1].words).toEqual(words);
 expect(visibleTranscriptParts(turn,"Text a Te").map(x=>x.text)).toEqual(["Text a","Te"]);
});

test("display rows can span pauses while respecting the minute cap",()=>{expect(mergeTranscriptTurns([row("a",0,2),row("b",8,10)],Infinity,60)).toHaveLength(1);expect(mergeTranscriptTurns([row("a",0,2),row("b",61,63)],Infinity,60)).toHaveLength(2);});

test("overlapping ASR windows stay together without shrinking row duration",()=>{
 const turns=mergeTranscriptTurns([row("a",16,34),row("b",32,36),row("c",35,35.5),row("d",37,44)],Infinity,60);
 expect(turns).toHaveLength(1);expect(turns[0].endTime).toBe(44);
 expect(turns[0].parts.map(p=>[p.timestamp,p.endTime])).toEqual([[16,34],[32,36],[35,35.5],[37,44]]);
 expect(mergeTranscriptTurns([row("a",0,59),row("b",58,62)],Infinity,60)).toHaveLength(2);
 expect(mergeTranscriptTurns([row("a",5,10),row("b",4,8)],Infinity,60)).toHaveLength(2);
});

test("identical names never merge distinct or missing diarizer channels",()=>{
 const a={...row('a',0,1,'Chris'),speakerChannel:'Speaker 1'};
 const b={...row('b',1,2,'Chris'),speakerChannel:'Speaker 2'};
 expect(mergeTranscriptTurns([a,b],Infinity,60)).toHaveLength(2);
 expect(mergeTranscriptTurns([a,{...b,speakerChannel:'Speaker 1'}],Infinity,60)).toHaveLength(1);
 expect(mergeTranscriptTurns([a,row('c',1,2,'Chris')],Infinity,60)).toHaveLength(2);
});

test("near-live grouping and retained text also distinguish original channels",()=>{
 const a={...row('a',0,1,'Chris'),speakerChannel:'Speaker 1'};
 const b={...row('b',0.5,2,'Chris'),speakerChannel:'Speaker 2'};
 expect(mergeInterleavedSpeakerTurns([a,b])).toHaveLength(2);
 expect(liveTurnIdentity(a)).not.toBe(liveTurnIdentity(b));
});
