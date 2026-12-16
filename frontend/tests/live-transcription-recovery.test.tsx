import React from 'react';
import {test,expect,mock} from 'bun:test';
import {act,create} from 'react-test-renderer';
const calls:string[]=[];let listener:any;
mock.module('@tauri-apps/api/core',()=>({invoke:async(name:string)=>{calls.push(name);if(name==='get_live_cohere_status')return {phase:'paused',error:'helper stopped',gaps:[]};}}));
mock.module('@tauri-apps/api/event',()=>({listen:async(_name:string,callback:any)=>{listener=callback;return ()=>{};}}));
const {LiveTranscriptionStatus}=await import('../src/components/recording/LiveTranscriptionStatus');
test('recovery control restores native paused state and requests restart without ending recording',async()=>{
 let root:any;await act(async()=>{root=create(<LiveTranscriptionStatus/>)});
 const button=root.root.findByType('button');expect(button.children).toContain('Restart transcription');
 await act(async()=>button.props.onClick());expect(calls).toContain('restart_live_cohere');expect(calls.some(x=>x.includes('stop_recording'))).toBe(false);
 await act(async()=>listener({payload:{phase:'recovering',gaps:[]}}));expect(root.root.findAllByType('button')).toHaveLength(0);
 await act(async()=>listener({payload:{phase:'ready',gaps:[{start:10,end:12,reason:'queue full'}]}}));expect(root.root.findByType('summary').children.join('')).toContain('transcription gap');
 await act(async()=>root.unmount());
});
