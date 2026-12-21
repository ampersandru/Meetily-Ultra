import React from 'react';
import {act,create,type ReactTestRenderer} from 'react-test-renderer';
import {test,expect} from 'bun:test';
import {useTranscriptJump} from '../src/lib/use-transcript-jump';

test('navigation survives page refresh, re-arms for new requests and cancels stale frames',()=>{
 const originalFrame=globalThis.requestAnimationFrame,originalCancel=globalThis.cancelAnimationFrame;
 const pending=new Map<number,FrameRequestCallback>();let next=0;const jumps:number[]=[];let root:ReactTestRenderer|undefined;
 globalThis.requestAnimationFrame=callback=>{pending.set(++next,callback);return next;};
 globalThis.cancelAnimationFrame=id=>{pending.delete(id);};
 function View({request,index}:{request:string|null;index:number}){useTranscriptJump(request,index,i=>jumps.push(i));return null;}
 const show=(request:string|null,index:number)=>act(()=>{if(root)root.update(<View request={request} index={index}/>);else root=create(<View request={request} index={index}/>);});
 const flush=()=>act(()=>{const frames=[...pending.values()];pending.clear();frames.forEach(f=>f(0));});
 try{
  show('meeting-a:target',-1);flush();expect(jumps).toEqual([]);
  show('meeting-a:target',3);flush();expect(jumps).toEqual([3]);
  show('meeting-a:target',-1);show('meeting-a:target',8);flush();expect(jumps).toEqual([3]);
  // A different navigation resets consumption even if its target is absent.
  show('meeting-b:missing',-1);show('meeting-a:target',8);flush();expect(jumps).toEqual([3,8]);
  show('meeting-b:target',6);show('meeting-c:target',7);flush();expect(jumps).toEqual([3,8,7]);
  show('meeting-d:target',9);act(()=>root?.unmount());root=undefined;flush();expect(jumps).toEqual([3,8,7]);
 }finally{act(()=>root?.unmount());globalThis.requestAnimationFrame=originalFrame;globalThis.cancelAnimationFrame=originalCancel;}
});
