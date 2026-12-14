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
 expect(marks[0].transcriptId).toBe("first");expect(marks[0].quote).toBe("Hello again");
 root.root.findByProps({title:"Play from 1.20s"}).props.onClick({stopPropagation(){}});
 expect(seeks).toEqual([1.2]);await act(async()=>root.unmount());
});

test("selection crossing grouped sources saves exact per-source highlights",async()=>{
 const {InlineTranscriptTools}=await import('../src/components/meeting/InlineTranscriptTools');
 const bodies=[{dataset:{annotationPart:'a'},textContent:'Hello world',childNodes:[{}]},{dataset:{annotationPart:'b'},textContent:'Next sentence',childNodes:[{}]}];
 const range:any={intersectsNode:()=>true,comparePoint:(body:any,offset:number)=>body===bodies[0]?(offset===0?-1:0):(offset===0?0:1),getBoundingClientRect:()=>({left:20,top:100}),cloneRange(){return {body:null as any,startContainer:null as any,startOffset:0,setStart(body:any,offset:number){this.startContainer=body;this.startOffset=offset},setEnd(){},selectNodeContents(body:any){this.body=body},toString(){return this.body?'':this.startContainer===bodies[0]?'Hello world':'Next sentence'}}}};
 (window as any).getSelection=()=>({isCollapsed:false,rangeCount:1,getRangeAt:()=>range,removeAllRanges(){}});
 (globalThis as any).document={body:{nodeType:1}};
 mock.module('react-dom',()=>({createPortal:(children:any)=>children}));
 const marks:any[]=[];let root:any;
 await act(async()=>{root=create(<InlineTranscriptTools id="a" text="Hello world" sources={[{key:'a',id:'original-a',text:'Hello world',base:5},{key:'b',id:'original-b',text:'Next sentence',base:0}]} onAnnotate={async mark=>{marks.push(mark)}}><span/></InlineTranscriptTools>,{createNodeMock:()=>({contains:()=>true,querySelectorAll:()=>bodies})})});
 await act(async()=>root.root.findAllByType('div').find((x:any)=>x.props.onPointerUp).props.onPointerUp({target:{closest:()=>null}}));
 expect(root.root.findByProps({'aria-label':'Highlight selected text'})).toBeDefined();
 await act(async()=>root.root.findAllByType('button').find((x:any)=>x.children.includes('Highlight')).props.onClick());
 expect(marks.map(m=>[m.transcriptId,m.quote,m.startOffset,m.endOffset])).toEqual([['original-a','Hello world',5,16],['original-b','Next sentence',0,13]]);
 await act(async()=>root.unmount());
});
