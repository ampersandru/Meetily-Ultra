import 'fake-indexeddb/auto';
import {expect,test,mock} from 'bun:test';
mock.module('../src/lib/server-api',()=>({connectionScope:()=> 'fixture|alice',browserRequest:async()=>({})}));
class Track extends EventTarget {stopped=false;stop(){this.stopped=true;} }
class Stream {tracks:Track[];constructor(tracks?:Track[]){this.tracks=tracks??[new Track()];}getAudioTracks(){return this.tracks;}getTracks(){return this.tracks;}}
const sources:any[]=[];
class Context {destination={};createMediaStreamDestination(){return {stream:new Stream()};}createMediaStreamSource(stream:Stream){const node={stream,disconnected:false,connect:()=>node,disconnect(){node.disconnected=true;}};sources.push(node);return node;}async resume(){}async close(){}}
class Recorder extends EventTarget {static isTypeSupported(){return true;}state='inactive';mimeType='audio/webm';ondataavailable:any;onerror:any;constructor(public stream:Stream,_options:any){super();}start(){this.state='recording';}pause(){this.state='paused';}resume(){this.state='recording';}stop(){this.state='inactive';this.ondataavailable?.({data:new Blob(['fixture-audio'])});this.dispatchEvent(new Event('stop'));}}
const acquired:Stream[]=[];let deny=false;const constraints:any[]=[];
Object.defineProperty(globalThis,'navigator',{configurable:true,value:{mediaDevices:{getUserMedia:async(c:any)=>{constraints.push(c);if(deny)throw new Error('Device unavailable');const stream=new Stream();acquired.push(stream);return stream;}}}});
Object.assign(globalThis,{MediaStream:Stream,MediaRecorder:Recorder,AudioContext:Context,window:new EventTarget()});
const {startBrowserCapture}=await import('../src/lib/browser-meetings');
test('input changes preserve recorder destination, failed selection keeps old mic, Stop releases all inputs',async()=>{
 const capture=await startBrowserCapture({user:{id:'alice'}} as any,'New meeting',false,()=>{},false,undefined,'first');
 expect(constraints[0]).toEqual({audio:{deviceId:{exact:'first'}}});
 await capture.setInputDevice('second');expect(acquired[0].getTracks()[0].stopped).toBe(true);expect(acquired[1].getTracks()[0].stopped).toBe(false);expect(sources[0].disconnected).toBe(true);
 deny=true;await expect(capture.setInputDevice('missing')).rejects.toThrow('Device unavailable');expect(acquired[1].getTracks()[0].stopped).toBe(false);
 const take=await capture.stop();expect(take.state).toBe('captured');expect(acquired[1].getTracks()[0].stopped).toBe(true);
});
