import {serverApi, connectionScope, isNative} from './server-api';
import type {ServerConnection} from './server-connection';

let session:ServerConnection|null=null;
let remote=false;
const DISPLAY_KEYS=['meetily_user_name','meetily-transcript-left-aligned','meetily-transcript-hide-speaker-dots','meetily_theme','meetily-labs-v1','meetily-hide-guest-live-v1','summaryLanguageDefault','meetily-transcript-line-limit'];
const LOCAL_DISPLAY='meetily-local-display-before-server';
let stopSync:(()=>void)|undefined;let syncEpoch=0;let syncTask:Promise<void>=Promise.resolve();
async function restoreDisplay(next:ServerConnection,epoch:number){
 try{const {startServerPreferenceSync}=await import('./server-display-preferences');if(epoch!==syncEpoch)return;
 const owner=startServerPreferenceSync(next,()=>epoch===syncEpoch&&!!librarySession()&&connectionScope(librarySession()!)===connectionScope(next));stopSync=owner.stop;await owner.ready;
 }catch{/* Sync status remains separate from capture and library authentication. */}
}

const localCaptureIds=new Map<string,string>();
export const LIBRARY_CHANGED='meetily-library-changed';
export function librarySession(){return remote?session:null;}
export function isRemoteLibrary(){return remote&&!!session;}
export function localCapture(id:string){if(session)localCaptureIds.set(id,connectionScope(session));}
export function isLocalCapture(id:unknown){return typeof id==='string'&&!!session&&localCaptureIds.get(id)===connectionScope(session);}
export function setLibrarySession(next:ServerConnection|null,enabled:boolean){
 const willRemote=enabled&&!!next;
 const changed=remote!==willRemote||(session?connectionScope(session):'')!==(next?connectionScope(next):'');
 if(changed){syncEpoch++;stopSync?.();stopSync=undefined;}
 if(typeof window!=='undefined'){
  try{
   if(!remote&&enabled&&next&&!localStorage.getItem(LOCAL_DISPLAY))localStorage.setItem(LOCAL_DISPLAY,JSON.stringify(Object.fromEntries(DISPLAY_KEYS.map(key=>[key,localStorage.getItem(key)]))));
   if(remote&&!willRemote){const saved=JSON.parse(localStorage.getItem(LOCAL_DISPLAY)||'null');if(saved){for(const key of DISPLAY_KEYS){if(Object.hasOwn(saved,key)){if(saved[key]===null)localStorage.removeItem(key);else localStorage.setItem(key,saved[key]);}}localStorage.removeItem(LOCAL_DISPLAY);window.dispatchEvent(new Event('meetily-transcript-layout-changed'));window.dispatchEvent(new Event('af-user-name'));for(const event of ['meetily-labs-changed','meetily-hide-guest-live-changed','meetily-summary-default-changed','meetily-transcript-line-limit-changed'])window.dispatchEvent(new Event(event));void import('./app-theme').then(m=>{if(!librarySession())m.applyAppTheme(m.getSavedAppTheme());});}}
  }catch{/* Device storage can be disabled. */}
 }
 session=next;remote=enabled&&!!next;
 if(typeof document!=='undefined')document.title=remote&&next?`Meetily Ultra - ${next.user.username}`:'Meetily Ultra';
 if(typeof window!=='undefined'){
  localStorage.setItem('meetily-active-library',remote?'server':'local');
  if(changed&&remote){localStorage.setItem('meetily_user_name','');window.dispatchEvent(new Event('af-user-name'));}
  if(changed&&remote&&next)syncTask=restoreDisplay(next,syncEpoch);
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
 await syncTask;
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
 if(enabled){
  const epoch=syncEpoch;
  const next=await serverApi.status();
  // Ignore a status request begun before sign-out or an account switch.
  if(epoch!==syncEpoch)return librarySession();
  setLibrarySession(next,!!next);
  if(next)await syncTask;
  return librarySession();
 }
 return null;
}
