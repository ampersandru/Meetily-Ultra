import * as nativeCore from '@tauri-apps/api/core';
import { serverConnection, type ServerConnection } from './server-connection';
import {sha256} from '@noble/hashes/sha2.js';

export interface ServerAsset {id:string;key:string;name:string;kind:string;size:number;sha256:string;offset:number;complete:boolean;audio_time:number|null}
export interface ServerContent {transcripts:Array<Record<string,unknown>>;notes:unknown;summary:unknown;metadata:unknown}
export interface ServerMeeting {overview?:{participants:Array<{speaker:string;personId?:string|null;messageCount:number;speakingSeconds:number;excerpt:string}>};id:string;title:string;created_at:string;duration_seconds:number;revision:number;group_id:string|null;status:string;content:ServerContent;assets:ServerAsset[]}
export interface ServerGroup {id:string;name:string;metadata?:Record<string,unknown>}
export interface MeetingPage {meetings:ServerMeeting[];next:string|null}
export interface Transfer {cleanup_status?:string|null;id:string;recording_id?:string;destination:string;title:string;state:string;error:string|null;sent:number;total:number;meeting_id:string|null}
export const isNative = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
export const connectionScope = (session:ServerConnection) => `${session.address}|${session.user.id}`;

export async function browserRequest<T>(path:string,method='GET',body?:unknown,user?:string):Promise<T>{
  const response=await fetch(`/${path}`,{method,credentials:'same-origin',headers:{'x-meetily-csrf':'1',...(user?{'x-meetily-user':user}:{}),...(body instanceof Blob?{}:{'content-type':'application/json'})},body:body===undefined?undefined:body instanceof Blob?body:JSON.stringify(body)});
  const text=await response.text();
  if(!response.ok){let detail:any=null;try{detail=JSON.parse(text);}catch{}throw new Error(response.status===401?'Session expired or account changed. Sign in again.':response.status===409?'This resource changed. Refresh before trying again.':`Server request failed (${response.status})${detail?.error?`: ${detail.error}`:''}.`);}
  if(response.status===204||!text)return null as T;
  try{return JSON.parse(text) as T;}catch{throw new Error(`Server returned incomplete or invalid JSON (${text.length} bytes).`);}
}
export const serverApi={
  async attach(session:ServerConnection,owner:'meetings'|'groups',id:string,file:File,onProgress:(message:string)=>void,metadata?:{kind?:string;audioTime?:number}){
    if(file.size>8*1024*1024*1024)throw new Error('Attachment exceeds the 8 GB limit.');
    const hash=sha256.create();for(let offset=0;offset<file.size;offset+=4*1024*1024){hash.update(new Uint8Array(await file.slice(offset,offset+4*1024*1024).arrayBuffer()));await new Promise(resolve=>setTimeout(resolve,0));}
    const digest=Array.from(hash.digest(),b=>b.toString(16).padStart(2,'0')).join('');
    const asset=await this.request<ServerAsset>(session,`api/v1/${owner}/${encodeURIComponent(id)}/assets`,'POST',{key:`${metadata?.kind??'attachment'}:${digest}`,name:file.name,kind:metadata?.kind??'attachment',audio_time:metadata?.audioTime??null,size:file.size,sha256:digest});
    if(asset.complete){await this.request(session,`api/v1/assets/${asset.id}/finalize`,'POST');return;}
    for(let offset=asset.offset;offset<file.size;){const chunk=file.slice(offset,offset+4*1024*1024);const size=chunk.size;const ack=await this.chunk(session,asset.id,offset,chunk);if(ack.offset!==offset+size)throw new Error('Invalid attachment upload acknowledgment.');offset+=size;onProgress(`Uploading ${file.name}: ${offset} / ${file.size} bytes`);}
    await this.request(session,`api/v1/assets/${asset.id}/finalize`,'POST');
  },
  async status():Promise<ServerConnection|null>{
    if(isNative())return serverConnection.status();
    try{
      const user=await browserRequest<ServerConnection['user']>('api/v1/me');
      const capabilities=await browserRequest<ServerConnection['capabilities']>('api/v1/capabilities','GET',undefined,user.id);
      return {address:`${location.origin}/`,user,capabilities,expires_at:0};
    }catch(error){if(String(error).includes('Session expired'))return null;throw error;}
  },
  async login(address:string,username:string,password:string,remember=false):Promise<ServerConnection>{
    if(isNative())return serverConnection.connect(address,username,password,remember);
    await browserRequest('api/v1/browser/session','POST',{username,password});
    const session=await this.status();if(!session)throw new Error('Sign in failed.');return session;
  },
  async logout(){if(isNative())return serverConnection.disconnect();await browserRequest('api/v1/session','DELETE');},
  request<T>(session:ServerConnection,path:string,method='GET',body?:unknown):Promise<T>{
    return isNative()?nativeCore.invoke<T>('meetily_server_request',{scope:connectionScope(session),path,method,body:body??null}):browserRequest<T>(path,method,body,session.user.id);
  },
  async chunk(session:ServerConnection,id:string,offset:number,blob:Blob):Promise<ServerAsset>{
    if(isNative())return nativeCore.invoke('upload_meetily_asset_chunk',{scope:connectionScope(session),id,offset,bytes:Array.from(new Uint8Array(await blob.arrayBuffer()))});
    return browserRequest(`api/v1/assets/${id}/chunks?offset=${offset}`,'PUT',blob,session.user.id);
  },
  async assetPath(session:ServerConnection,asset:ServerAsset,compatiblePlayback=false):Promise<string>{
    if(!isNative())return `/api/v1/assets/${encodeURIComponent(asset.id)}/content`;
    return nativeCore.invoke<string>('cache_meetily_server_asset',{scope:connectionScope(session),asset,compatiblePlayback});
  },
  async asset(session:ServerConnection,asset:ServerAsset):Promise<string>{
    const path=await this.assetPath(session,asset);return isNative()?nativeCore.convertFileSrc(path):path;
  },
  transfers:()=>nativeCore.invoke<Transfer[]>('list_meetily_transfers'),
  queue:(session:ServerConnection,meetingId:string)=>nativeCore.invoke<Transfer>('queue_meetily_meeting',{destination:connectionScope(session),meetingId}),
};

export function transcriptText(row:Record<string,unknown>):string{return String(row.transcript??row.text??'');}
export function notesText(notes:unknown):string{
  if(typeof notes==='string')return notes;
  if(notes && typeof notes==='object'){const record=notes as Record<string,unknown>;return String(record.notes_markdown??record.markdown??'');}return '';
}
