import React from 'react';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';
import { afterEach, expect, mock, test } from 'bun:test';
const calls:any[]=[];
let running=false;
mock.module('@tauri-apps/api/core',()=>({invoke:async(command:string,args:any)=>{calls.push([command,args]);if(command==='start_meeting_batch')running=true;return {running,entries:[]}}}));
mock.module('sonner',()=>({toast:{success:()=>{},error:()=>{}}}));
mock.module('@/components/ui/button',()=>({Button:({children,...props}:any)=><button {...props}>{children}</button>}));
mock.module('@/components/ui/dialog',()=>Object.fromEntries(['Dialog','DialogContent','DialogDescription','DialogFooter','DialogHeader','DialogTitle'].map(key=>[key,({children,...props}:any)=><div {...props}>{children}</div>])));
const {BatchActionsDialog}=await import('../src/components/meetings/BatchActionsDialog');
let root:ReactTestRenderer;
afterEach(async()=>{await act(async()=>root?.unmount());calls.length=0;running=false});
test('selected batch operations are handed to a native job; closing does not cancel',async()=>{
 let closed=false;
 await act(async()=>{root=create(<BatchActionsDialog open onOpenChange={()=>closed=true} meetingIds={['a','b']}/>)});
 const run=()=>root.root.findAllByType('button').find(n=>n.props.children==='Run batch')!;
 expect(run().props.disabled).toBe(true);
 await act(async()=>root.root.findAllByType('input')[0].props.onChange({target:{checked:true}}));
 await act(async()=>root.root.findAllByType('input')[2].props.onChange({target:{checked:true}}));
 await act(async()=>run().props.onClick());
 expect(calls).toContainEqual(['start_meeting_batch',{meetingIds:['a','b'],options:{transcribe:true,speakers:false,summary:true,reindex:false,compress:false}}]);
 await act(async()=>root.root.findAllByType('button').find(n=>n.props.children==='Close')!.props.onClick());expect(closed).toBe(true);
 expect(calls.some(([name])=>name.includes('cancel'))).toBe(false);
});

test('selected meetings can be reindexed without other destructive passes',async()=>{
 await act(async()=>{root=create(<BatchActionsDialog open onOpenChange={()=>{}} meetingIds={['a']}/>)});
 await act(async()=>root.root.findAllByType('input')[3].props.onChange({target:{checked:true}}));
 await act(async()=>root.root.findAllByType('button').find(n=>n.props.children==='Run batch')!.props.onClick());
 expect(calls).toContainEqual(['start_meeting_batch',{meetingIds:['a'],options:{transcribe:false,speakers:false,summary:false,reindex:true,compress:false}}]);
});

test('compression can be selected alone without retranscribing or summarizing',async()=>{
 await act(async()=>{root=create(<BatchActionsDialog open onOpenChange={()=>{}} meetingIds={['a']}/>)});
 await act(async()=>root.root.findAllByType('input')[4].props.onChange({target:{checked:true}}));
 const button=root.root.findAllByType('button').find(n=>n.props.children==='Run batch')!;expect(button.props.disabled).toBe(false);
 await act(async()=>button.props.onClick());expect(calls).toContainEqual(['start_meeting_batch',{meetingIds:['a'],options:{transcribe:false,speakers:false,summary:false,reindex:false,compress:true}}]);
});
