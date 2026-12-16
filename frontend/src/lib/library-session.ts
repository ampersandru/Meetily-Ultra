import {serverApi, connectionScope, isNative} from './server-api';
import type {ServerConnection} from './server-connection';

let session:ServerConnection|null=null;
let remote=false;
const localCaptureIds=new Map<string,string>();
export const LIBRARY_CHANGED='meetily-library-changed';
export function librarySession(){return remote?session:null;}
export function isRemoteLibrary(){return remote&&!!session;}
export function localCapture(id:string){if(session)localCaptureIds.set(id,connectionScope(session));}
export function isLocalCapture(id:unknown){return typeof id==='string'&&!!session&&localCaptureIds.get(id)===connectionScope(session);}
export function setLibrarySession(next:ServerConnection|null,enabled:boolean){
 const changed=remote!==enabled||(session?connectionScope(session):'')!==(next?connectionScope(next):'');
 session=next;remote=enabled&&!!next;
 if(typeof window!=='undefined'){
  localStorage.setItem('meetily-active-library',remote?'server':'local');
  if(changed)window.dispatchEvent(new Event(LIBRARY_CHANGED));
 }
}
export async function activateServer(next:ServerConnection){
 if(isNative()){
  const {invoke}=await import('@tauri-apps/api/core');
  const options=await invoke<Record<string,unknown>>('get_meetily_client_options');
  await invoke('save_meetily_client_options',{options:{...options,...(!options.configured?{live:'off',post:'server',auto_upload:true}:{}),enabled:true}});
 }
 setLibrarySession(next,true);
}
export async function activateLocal(){
 if(isNative()){
  const {invoke}=await import('@tauri-apps/api/core');
  const options=await invoke<Record<string,unknown>>('get_meetily_client_options');
  await invoke('save_meetily_client_options',{options:{...options,enabled:false}});
 }
 setLibrarySession(session,false);
}
export async function restoreLibrary(){
 const enabled=!isNative()||localStorage.getItem('meetily-active-library')==='server';
 if(enabled){const next=await serverApi.status();setLibrarySession(next,!!next);return next;}
 return null;
}
