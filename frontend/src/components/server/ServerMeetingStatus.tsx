'use client';
import {invoke as nativeInvoke} from '@tauri-apps/api/core';
import {connectionScope} from '@/lib/server-api';
import {useCallback,useEffect,useRef,useState} from 'react';
import {usePathname,useSearchParams,useRouter} from 'next/navigation';
import {librarySession,isLocalCapture} from '@/lib/library-session';
import {serverApi,isNative,type ServerMeeting} from '@/lib/server-api';
import {announceChange} from '@/lib/workspace-api';
import {ServerProcessing} from './ServerModels';
/** Processing belongs to the server, even while the existing desktop page renders it. */
export function ServerMeetingStatus(){
 const router=useRouter();const previousRevision=useRef<number|null>(null);const synced=useRef(new Set<string>());
 const path=usePathname();const id=useSearchParams().get('id');const session=librarySession();const [meeting,setMeeting]=useState<ServerMeeting|null>(null);const [visible,setVisible]=useState(false);
 const request=useCallback(<T,>(p:string,method='GET',body?:unknown)=>serverApi.request<T>(session!,p,method,body),[session]);
 useEffect(()=>{
  if(path!=='/meeting-details'||!id||!session)return;let active=true;setMeeting(null);previousRevision.current=null;
  const load=async()=>{try{
   if(isLocalCapture(id)){if(isNative()){const transfers=await serverApi.transfers();const copy=transfers.find(t=>(t.recording_id===`desktop:${id}`||t.recording_id===id)&&t.state==='uploaded');if(active&&copy?.meeting_id){announceChange('meetings');router.replace(`/meeting-details?id=${copy.meeting_id}`);}}return;}
   const key=`${connectionScope(session)}|${id}`;if(isNative()&&!synced.current.has(key)){try{const result=await nativeInvoke<{done:boolean;changed:boolean}>('sync_meetily_server_marks',{scope:connectionScope(session),meetingId:id});if(result.done)synced.current.add(key);if(result.changed){window.dispatchEvent(new CustomEvent('meetily-server-content-updated',{detail:{meetingId:id}}));announceChange('meetings');}}catch{synced.current.add(key);}}
   const m=await request<ServerMeeting>(`api/v1/meetings/${id}`);if(!active)return;setMeeting(m);
   if(previousRevision.current!==null&&previousRevision.current!==m.revision){window.dispatchEvent(new CustomEvent('meetily-server-content-updated',{detail:{meetingId:id}}));announceChange('meetings');}
   previousRevision.current=m.revision;
  }catch{if(active)setMeeting(null);}};
  void load();const timer=setInterval(()=>void load(),3000);return()=>{active=false;clearInterval(timer);};
 },[path,id,request,router,session]);
 if(path==='/meeting-details'&&isLocalCapture(id))return <p className="fixed bottom-3 right-5 rounded-xl border border-af-border bg-af-panel p-3 text-xs">Saved on this computer · preparing server upload</p>;
 if(path!=='/meeting-details'||!meeting)return null;
 return <div className="fixed bottom-3 right-5 z-40 max-h-[70vh] max-w-xl overflow-auto rounded-xl border border-af-border bg-af-panel shadow-xl"><button className="px-4 py-2 text-xs text-af-text-2" onClick={()=>setVisible(v=>!v)}>Meeting Status {visible?'⌄':'⌃'}</button>{visible&&<ServerProcessing key={meeting.id} request={request} meetingId={meeting.id} revision={meeting.revision} onReload={()=>{announceChange('meetings');window.location.reload();}}/>}</div>;
}
