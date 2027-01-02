import React from 'react';
import {act,create} from 'react-test-renderer';
import {expect,mock,test} from 'bun:test';
Object.assign(globalThis,{React});
let ready=false;let fail=false;const calls:string[]=[];
mock.module('@/lib/desktop-api',()=>({invoke:async(name:string)=>{calls.push(name);if(name==='tinyasr_ready')return ready;if(name==='tinyasr_download'){if(fail)throw new Error('Checksum failed');ready=true;}}}));
const {TinyAsrModelManager}=await import('../src/components/TinyAsrModelManager');
test('verified download does not change the selected provider until explicitly chosen',async()=>{
 ready=false;fail=false;calls.length=0;let selected=0;let view:any;
 try{
  await act(async()=>{view=create(<TinyAsrModelManager active={false} onSelect={async()=>{selected++;return true;}}/>);});
  await act(async()=>view.root.findByType('button').props.onClick({stopPropagation(){}}));
  expect(calls).toContain('tinyasr_download');expect(selected).toBe(0);
  await act(async()=>view.root.findByProps({'aria-label':'TinyASR for live'}).props.onClick());expect(selected).toBe(1);
 }finally{if(view)await act(async()=>view.unmount());}
});
test('failed model verification keeps activation unavailable',async()=>{
 ready=false;fail=true;let selected=0;let view:any;
 try{
  await act(async()=>{view=create(<TinyAsrModelManager active={false} onSelect={async()=>{selected++;return true;}}/>);});
  await act(async()=>view.root.findByType('button').props.onClick({stopPropagation(){}}));
  expect(selected).toBe(0);expect(JSON.stringify(view.toJSON())).toContain('Checksum failed');
 }finally{if(view)await act(async()=>view.unmount());}
});
