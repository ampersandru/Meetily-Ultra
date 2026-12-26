import React from 'react';
import {act,create,type ReactTestRenderer} from 'react-test-renderer';
import {test,expect,mock} from 'bun:test';
const session={address:'https://server.test/',user:{id:'account-a',username:'admin',role:'admin'}};
const calls:Array<{owner:string;path:string;method:string;body:any}>=[];
const params=new URLSearchParams('section=general');
mock.module('@/lib/desktop-api',()=>({invoke:async()=>{throw new Error('Browser settings must not invoke native commands');},convertFileSrc:(s:string)=>s}));
mock.module('next/navigation',()=>({useRouter:()=>({replace:()=>{},push:()=>{}}),useSearchParams:()=>params}));
mock.module('@/lib/library-session',()=>({librarySession:()=>session,activateLocal:async()=>{},LIBRARY_CHANGED:'library-changed',isRemoteLibrary:()=>true,isLocalCapture:()=>false,setLibrarySession:()=>{}}));
mock.module('@/lib/server-api',()=>({isNative:()=>false,connectionScope:(s:any)=>s.user.id,serverApi:{request:async(s:any,path:string,method='GET',body?:any)=>{
 calls.push({owner:s.user.id,path,method,body});
 if(path==='api/v1/audio-compression/settings')return method==='GET'?{enabled:false,bitrateKbps:64,channels:2}:{};
 if(path==='api/v1/audio-compression/jobs')return {queued:3};
 if(path==='api/v1/storage-usage')return {reserved_bytes:0,uploaded_bytes:0,pending_bytes:0,trashed_bytes:0,quota_bytes:50000};
 if(path==='api/v1/workspace/preferences/profile')return {data:{userName:'Admin'},revision:1};
 return {};
}}}));
mock.module('@/lib/app-theme',()=>({useAppTheme:()=>['light',()=>{}],themeInfo:()=>({dark:false})}));
mock.module('@/components/settings/ThemePicker',()=>({ThemePicker:()=>null}));
mock.module('@/lib/transcript-layout',()=>({useTranscriptLeftAligned:()=>[false,()=>{}],useTranscriptHideSpeakerDots:()=>[false,()=>{}]}));
mock.module('@/hooks/useLabs',()=>({useLabs:()=>({labs:{voiceProfiles:true}})}));
mock.module('@/components/ui/button',()=>({Button:({children,...props}:any)=><button {...props}>{children}</button>}));
mock.module('@/components/ui/dialog',()=>({Dialog:({open,children}:any)=>open?<div>{children}</div>:null,DialogContent:({children}:any)=><div>{children}</div>,DialogHeader:({children}:any)=><div>{children}</div>,DialogTitle:({children}:any)=><h2>{children}</h2>}));
const events=new EventTarget();
Object.assign(globalThis,{window:{addEventListener:events.addEventListener.bind(events),removeEventListener:events.removeEventListener.bind(events)}});
const {ServerSettings}=await import('../src/components/server/ServerSettings');
test('the server-rendered General view exposes compression, saves the account policy and confirms bulk admission',async()=>{
 let root!:ReactTestRenderer;
 try{
  await act(async()=>{root=create(<ServerSettings/>);});
  expect(JSON.stringify(root.toJSON())).toContain('Audio compression');
  const output=JSON.stringify(root.toJSON());expect(output.indexOf('Theme')).toBeLessThan(output.indexOf('Your name'));expect(output.indexOf('Your name')).toBeLessThan(output.indexOf('Audio compression'));
  expect(calls).toContainEqual({owner:'account-a',path:'api/v1/audio-compression/settings',method:'GET',body:undefined});
  expect(root.root.findAllByProps({'aria-label':'Audio compression storage'})).toHaveLength(0);
  await act(async()=>{root.root.findByProps({'aria-label':'Opus bitrate'}).props.onChange({target:{value:'32'}});root.root.findByProps({'aria-label':'Opus channels'}).props.onChange({target:{value:'1'}});});
  const button=(name:string)=>root.root.findAllByType('button').find(b=>b.props.children===name)!;
  await act(async()=>button('Save compression settings').props.onClick());
  expect(calls).toContainEqual({owner:'account-a',path:'api/v1/audio-compression/settings',method:'PUT',body:{enabled:false,bitrateKbps:32,channels:1}});
  await act(async()=>button('Compress all current meeting audio').props.onClick());
  expect(calls.filter(c=>c.path==='api/v1/audio-compression/jobs')).toHaveLength(0);
  await act(async()=>button('Queue audio compression').props.onClick());
  expect(calls.filter(c=>c.path==='api/v1/audio-compression/jobs')).toEqual([{owner:'account-a',path:'api/v1/audio-compression/jobs',method:'POST',body:undefined}]);
  expect(JSON.stringify(root.toJSON())).toContain('3 meeting(s) queued');
 }finally{if(root)await act(async()=>root.unmount());}
});
