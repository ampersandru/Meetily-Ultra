import { sha256 } from '@noble/hashes/sha2.js';
import { browserRequest, connectionScope, type ServerAsset, type ServerMeeting } from './server-api';
import type { ServerConnection } from './server-connection';

export interface BrowserTake {id:string;scope:string;title:string;created_at:string;state:string;duration:number;remote_post?:boolean;manifest?:Record<string,unknown>;meeting_id?:string}
interface Chunk {take:string;key:string;index:number;name:string;kind:string;blob:Blob;audio_time?:number}
const LIMIT=2*1024*1024*1024;
function database():Promise<IDBDatabase>{return new Promise((resolve,reject)=>{const request=indexedDB.open('meetily-server-capture-v1',1);request.onupgradeneeded=()=>{request.result.createObjectStore('takes',{keyPath:'id'});const chunks=request.result.createObjectStore('chunks',{keyPath:['take','key','index']});chunks.createIndex('take','take');};request.onsuccess=()=>resolve(request.result);request.onerror=()=>reject(new Error('Cannot open browser recording storage.'));});}
async function transaction<T>(store:string,mode:IDBTransactionMode,action:(store:IDBObjectStore)=>IDBRequest<T>):Promise<T>{
  const db=await database();return new Promise((resolve,reject)=>{const tx=db.transaction(store,mode);const req=action(tx.objectStore(store));let value:T;req.onsuccess=()=>{value=req.result;};tx.oncomplete=()=>{db.close();resolve(value);};tx.onerror=tx.onabort=()=>{db.close();reject(new Error('Browser storage write failed. Check free space.'));};});
}
const save=(take:BrowserTake)=>transaction('takes','readwrite',s=>s.put(take));
export async function browserTakes(scope:string){const all=await transaction<BrowserTake[]>('takes','readonly',s=>s.getAll());return all.filter(t=>t.scope===scope);}
async function chunks(id:string){return transaction<Chunk[]>('chunks','readonly',s=>s.index('take').getAll(id));}

export async function importBrowserFiles(session:ServerConnection,files:FileList|File[],title:string):Promise<BrowserTake>{
  const take:BrowserTake={id:crypto.randomUUID(),scope:connectionScope(session),title,created_at:new Date().toISOString(),state:'captured',duration:0};
  await save(take);let total=0;
  for(let fileIndex=0;fileIndex<files.length;fileIndex++){
    const file=files[fileIndex];total+=file.size;if(total>LIMIT)throw new Error('Browser package exceeds the 2 GB storage limit.');
    for(let offset=0,index=0;offset<file.size;offset+=4*1024*1024,index++){const data=await file.slice(offset,offset+4*1024*1024).arrayBuffer();await transaction('chunks','readwrite',s=>s.put({take:take.id,key:`file-${fileIndex}`,index,name:file.name,kind:file.type.startsWith('audio/')?'audio':'attachment',blob:new Blob([data])}));}
  }return take;
}

export async function uploadBrowserTake(session:ServerConnection,take:BrowserTake,onProgress:(message:string)=>void){
  if(take.scope!==connectionScope(session))throw new Error('Sign in to the original account to upload this recording.');
  if(take.state==='recording')take.state='captured'; // An interrupted tab retains all committed chunks.
  const all=await chunks(take.id);const keys=[...new Set(all.map(c=>c.key))];
  if(keys.length===0)throw new Error('No captured chunks were saved.');
  const assets=[];
  for(const key of keys){const parts=all.filter(c=>c.key===key).sort((a,b)=>a.index-b.index);const hash=sha256.create();let size=0;
    for(const part of parts){const data=new Uint8Array(await part.blob.arrayBuffer());hash.update(data);size+=data.length;}
    assets.push({key,name:parts[0].name,kind:parts[0].kind,size,sha256:Array.from(hash.digest(),b=>b.toString(16).padStart(2,'0')).join(''),audio_time:parts[0].audio_time??0});
  }
  // Persist the exact manifest: retries after server-side edits still identify the same import.
  if(!take.manifest)take.manifest={recording_id:`browser:${take.id}`,title:take.title,created_at:take.created_at,duration_seconds:take.duration,content:{transcripts:[],notes:null,summary:null,metadata:{source:'browser',interrupted:take.state!=='captured',remote_post:take.remote_post??false}},assets};
  take.state='uploading';await save(take);
  const meeting=await browserRequest<ServerMeeting>('api/v1/meetings','POST',take.manifest,session.user.id);
  for(const asset of meeting.assets){
    const parts=all.filter(c=>c.key===asset.key).sort((a,b)=>a.index-b.index);let position=0;
    for(const part of parts){const end=position+part.blob.size;if(end>asset.offset && !asset.complete){
      let offset=Math.max(0,asset.offset-position);
      while(offset<part.blob.size){const data=part.blob.slice(offset,offset+4*1024*1024);const ack=await browserRequest<ServerAsset>(`api/v1/assets/${asset.id}/chunks?offset=${position+offset}`,'PUT',data,session.user.id);if(ack.offset!==position+offset+data.size)throw new Error(`Invalid upload acknowledgment: expected ${position+offset+data.size}, received ${ack.offset}.`);offset+=data.size;onProgress(`Uploading ${asset.name}: ${Math.min(position+offset,asset.size)} / ${asset.size} bytes`);}
    }position=end;}
    if(!asset.complete)await browserRequest(`api/v1/assets/${asset.id}/finalize`,'POST',undefined,session.user.id);
  }
  await browserRequest(`api/v1/meetings/${meeting.id}/finalize`,'POST',undefined,session.user.id);
  take.state='uploaded';take.meeting_id=meeting.id;await save(take);return meeting.id;
}

export async function deleteBrowserTake(take:BrowserTake){
  const all=await chunks(take.id);for(const chunk of all)await transaction('chunks','readwrite',s=>s.delete([chunk.take,chunk.key,chunk.index]));await transaction('takes','readwrite',s=>s.delete(take.id));
}
export interface BrowserCapture {stop:()=>Promise<BrowserTake>;pause:()=>void;resume:()=>void}
export async function startBrowserCapture(session:ServerConnection,title:string,shared:boolean,onWarning:(message:string)=>void,transcribe=true,onLive?:(text:string)=>void):Promise<BrowserCapture>{
  if(!navigator.mediaDevices?.getUserMedia || typeof MediaRecorder==='undefined')throw new Error('Browser recording requires HTTPS, media permission, and MediaRecorder support.');
  const streams:MediaStream[]=[];const recorders:MediaRecorder[]=[];
  const take:BrowserTake={id:crypto.randomUUID(),scope:connectionScope(session),title,created_at:new Date().toISOString(),state:'recording',duration:0,remote_post:transcribe};
  let writes=Promise.resolve();let pending=0;let total=0;let failure:unknown;let stopped:Promise<BrowserTake>|null=null;let started=0;let context:AudioContext|null=null;let pausedAt=0;let pausedMs=0;
  const publish=()=>window.dispatchEvent(new CustomEvent('meetily-browser-recording-state',{detail:{isRecording:!stopped,isPaused:!!pausedAt,isActive:!stopped&&!pausedAt,recordingDuration:started?(performance.now()-started)/1000:0,activeDuration:started?(performance.now()-started-pausedMs-(pausedAt?performance.now()-pausedAt:0))/1000:0}}));
  let liveNode:AudioWorkletNode|null=null;
  let stateTimer:ReturnType<typeof setInterval>|undefined;
  try{
    const mic=await navigator.mediaDevices.getUserMedia({audio:true});streams.push(mic);
    if(shared){const display=await navigator.mediaDevices.getDisplayMedia({video:true,audio:true});streams.push(display);if(!display.getAudioTracks().length)throw new Error('The selected shared source supplied no audio. Select a supported tab with audio sharing enabled, or use the desktop client.');}
    if(shared||onLive){
      context=new AudioContext({sampleRate:48000});
      const output=context.createMediaStreamDestination();
      for(const input of streams.slice(0,shared?2:1)){const source=context.createMediaStreamSource(new MediaStream(input.getAudioTracks()));const gain=context.createGain();gain.gain.value=shared?0.5:1;source.connect(gain).connect(output);}
      if(onLive){
        try{
          await context.audioWorklet.addModule('/meetily-live-audio.js');
          const node=new AudioWorkletNode(context,'meetily-live-audio');liveNode=node;
          context.createMediaStreamSource(output.stream).connect(node);const mute=context.createGain();mute.gain.value=0;node.connect(mute).connect(context.destination);
          let inFlight=false;let warned=false;
          node.port.onmessage=event=>{
            if(inFlight||pausedAt||stopped)return;inFlight=true;
            const samples=event.data as Float32Array;
            void browserRequest<{text:string}>('api/v1/live/transcribe','POST',pcmWav(samples),session.user.id).then(result=>{if(!stopped&&!pausedAt&&result.text.trim())onLive(result.text);}).catch(error=>{if(!warned){warned=true;onWarning(`Live transcription unavailable: ${String(error)}. Recording continues; post-call transcription uses the complete saved audio.`);}}).finally(()=>{inFlight=false;});
          };
        }catch(error){onWarning(`Live preview unavailable: ${String(error)}. Post-call transcription is still enabled.`);}
      }
      await context.resume();if(shared)streams.push(output.stream);
    }
    started=performance.now();take.created_at=new Date().toISOString();
    await save(take);publish();stateTimer=setInterval(publish,1000);
    for(let i=0;i<streams.length;i++){
      const stream=new MediaStream(streams[i].getAudioTracks());
      const type=['audio/webm;codecs=opus','audio/mp4','audio/ogg;codecs=opus'].find(t=>MediaRecorder.isTypeSupported(t));
      const recorder=new MediaRecorder(stream,type?{mimeType:type}:undefined);recorders.push(recorder);let index=0;
      const key=i===0?'microphone':i===1?'system':'audio';const audio_time=(performance.now()-started)/1000;const ext=recorder.mimeType.includes('mp4')?'m4a':recorder.mimeType.includes('ogg')?'ogg':'webm';
      recorder.ondataavailable=event=>{
        if(!event.data.size)return;const blob=event.data;const sequence=index++;pending+=blob.size;total+=blob.size;
        writes=writes.then(async()=>{await transaction('chunks','readwrite',s=>s.put({take:take.id,key,index:sequence,name:`${key}.${ext}`,kind:key,blob,audio_time}));pending-=blob.size;}).catch(error=>{failure=error;onWarning(String(error));void stop();});
        if(pending>32*1024*1024 || total>LIMIT){failure=new Error('Recording stopped at the browser storage budget. Saved chunks remain recoverable.');onWarning(String(failure));void stop();}
      };
      recorder.onerror=()=>{failure=new Error('Browser recorder failed. Saved chunks remain recoverable.');onWarning(String(failure));void stop();};
      recorder.start(5000);
      for(const track of streams[i].getTracks())track.addEventListener('ended',()=>{onWarning('A capture source ended. Stopping and keeping the saved recording.');void stop();},{once:true});
    }
  }catch(error){clearInterval(stateTimer);window.dispatchEvent(new CustomEvent('meetily-browser-recording-state',{detail:{isRecording:false,isPaused:false,isActive:false}}));streams.forEach(s=>s.getTracks().forEach(t=>t.stop()));void context?.close();throw error;}
  async function stop():Promise<BrowserTake>{
    if(stopped)return stopped;
    clearInterval(stateTimer);
    stopped=(async()=>{
      const stoppedRecorders=Promise.all(recorders.map(r=>r.state==='inactive'?Promise.resolve():new Promise<void>(resolve=>{r.addEventListener('stop',()=>resolve(),{once:true});r.stop();})));
      streams.forEach(s=>s.getTracks().forEach(t=>t.stop()));
      let timeout:ReturnType<typeof setTimeout>|undefined;await Promise.race([stoppedRecorders,new Promise<void>(resolve=>{timeout=setTimeout(()=>{failure??=new Error('Browser recorder finalization timed out; saved chunks are retained.');resolve();},5000);})]);clearTimeout(timeout);await context?.close();await writes;
      take.duration=Math.max(0,(performance.now()-started-pausedMs-(pausedAt?performance.now()-pausedAt:0))/1000);take.state=failure?'interrupted':'captured';await save(take);publish();return take;
    })();return stopped;
  }
  return {stop,pause:()=>{if(!pausedAt){pausedAt=performance.now();liveNode?.port.postMessage({paused:true});publish();recorders.forEach(r=>r.state==='recording'&&r.pause());}},resume:()=>{if(pausedAt){pausedMs+=performance.now()-pausedAt;pausedAt=0;liveNode?.port.postMessage({paused:false});publish();recorders.forEach(r=>r.state==='paused'&&r.resume());}}};
}

function pcmWav(samples:Float32Array):Blob{
 const bytes=new ArrayBuffer(44+samples.length*2);const view=new DataView(bytes);
 const text=(offset:number,value:string)=>{for(let i=0;i<value.length;i++)view.setUint8(offset+i,value.charCodeAt(i));};
 text(0,'RIFF');view.setUint32(4,36+samples.length*2,true);text(8,'WAVE');text(12,'fmt ');view.setUint32(16,16,true);view.setUint16(20,1,true);view.setUint16(22,1,true);view.setUint32(24,16000,true);view.setUint32(28,32000,true);view.setUint16(32,2,true);view.setUint16(34,16,true);text(36,'data');view.setUint32(40,samples.length*2,true);
 for(let i=0;i<samples.length;i++)view.setInt16(44+i*2,Math.round(Math.max(-1,Math.min(1,samples[i]))*32767),true);
 return new Blob([bytes],{type:'audio/wav'});
}
