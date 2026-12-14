import React from "react";
import {act,create} from "react-test-renderer";
import {expect,mock,test} from "bun:test";
const events=new EventTarget();
(globalThis as any).window={addEventListener:events.addEventListener.bind(events),removeEventListener:events.removeEventListener.bind(events),getSelection:()=>({isCollapsed:true,removeAllRanges(){}})};
mock.module("sonner",()=>({toast:{error(){},info(){}}}));
const {TranscriptTurnText}=await import("../src/components/meeting/TranscriptTurnText");
const {mergeTranscriptTurns}=await import("../src/lib/transcript-turns");
test("grouped speech has one row bookmark and preserves later word seeking",async()=>{
 const turn=mergeTranscriptTurns([{id:"first",timestamp:0,endTime:1,text:"Hello",speaker:"Lydia"},{id:"second",timestamp:1,endTime:2,text:"again",speaker:"Lydia",words:[{wordID:"word-1",text:"again",startTime:1200,endTime:1800}]}])[0];
 const marks:any[]=[],seeks:number[]=[];let root:any;
 await act(async()=>{root=create(<TranscriptTurnText turn={turn} text={turn.text} mode="verbatim" wordTimestamps annotations={[]} onAnnotate={async mark=>{marks.push(mark)}} onSeek={time=>seeks.push(time)}/>)});
 expect(root.root.findAllByProps({"data-transcript-source":"second"})).toHaveLength(1);
 await act(async()=>{expect(root.root.findAllByProps({"aria-label":"Bookmark segment"})).toHaveLength(1);root.root.findAllByProps({"aria-label":"Bookmark segment"})[0].props.onClick()});
 expect(marks[0].transcriptId).toBe("first");
 root.root.findByProps({title:"Play from 1.20s"}).props.onClick({stopPropagation(){}});
 expect(seeks).toEqual([1.2]);await act(async()=>root.unmount());
});
