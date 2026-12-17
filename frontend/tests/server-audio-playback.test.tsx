import React from 'react';
import {act,create,type ReactTestRenderer} from 'react-test-renderer';
import {test,expect,mock} from 'bun:test';
const calls:boolean[]=[];const elements:any[]=[];
class FakeAudio {src='';preload='';duration=Infinity;currentTime=0;paused=true;onerror:any;onloadedmetadata:any;onplay:any;onpause:any;onended:any;ontimeupdate:any;load(){}pause(){}removeAttribute(){}play(){return Promise.resolve();}constructor(){elements.push(this);}}
Object.assign(globalThis,{Audio:FakeAudio});
mock.module('../src/lib/workspace-api',()=>({getMeetingAudio:async(id:string,compatible=false)=>{calls.push(compatible);return {path:compatible?'C:\\cache\\playback.wav':'C:\\cache\\original.webm',durationSeconds:21};}}));
mock.module('../src/lib/server-api',()=>({isNative:()=>true}));
mock.module('../src/lib/library-session',()=>({isRemoteLibrary:()=>true}));
mock.module('../src/lib/desktop-api',()=>({convertFileSrc:(path:string)=>`asset:${path}`}));
const {useMeetingAudio}=await import('../src/hooks/useMeetingAudio');
let controls:any;
function Probe(){controls=useMeetingAudio('fixture');return null;}
test('native server playback retries decoding once and retains server duration for stream containers',async()=>{let tree!:ReactTestRenderer;await act(async()=>{tree=create(<Probe/>);});const audio=elements[0];await act(async()=>audio.onloadedmetadata());expect(controls.duration).toBe(21);await act(async()=>audio.onerror());expect(calls).toEqual([false,true]);expect(audio.src).toContain('playback.wav');await act(async()=>audio.onerror());expect(controls.status).toBe('error');expect(calls).toHaveLength(2);await act(async()=>tree.unmount());});
