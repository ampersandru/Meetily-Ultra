import {expect,test} from "bun:test";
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
