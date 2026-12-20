import {test,expect} from 'bun:test';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';

test('live worklet bounds eight-second PCM and discards paused audio',()=>{
 let Processor:any;const received:any[]=[];
 class Base {port:any={postMessage:(data:Float32Array)=>received.push(data),onmessage:null};}
 runInNewContext(readFileSync('public/meetily-live-audio.js','utf8'),{AudioWorkletProcessor:Base,sampleRate:48000,Float32Array,registerProcessor:(_name:string,value:any)=>Processor=value});
 const processor=new Processor();processor.port.onmessage({data:{paused:false,reset:true}});const frame=[new Float32Array(128).fill(0.3)];
 for(let i=0;i<3000;i++)processor.process([frame],[]);
 expect(received.length).toBe(1);expect(received[0].samples.length).toBe(16000*8);expect(Math.abs(received[0].samples[10]-0.3)).toBeLessThan(0.0001);
 processor.port.onmessage({data:{paused:true}});
 for(let i=0;i<6000;i++)processor.process([[new Float32Array(128).fill(0.9)]],[]);
 expect(received.length).toBe(1);
 processor.port.onmessage({data:{paused:false}});
 for(let i=0;i<3000;i++)processor.process([frame],[]);
 expect(received.length).toBe(2);expect(received[0].start).toBe(0);expect(received[0].end).toBe(8);expect(received[1].start).toBe(8);expect(received[1].end).toBe(16);expect(Math.abs(received[1].samples[0]-0.3)).toBeLessThan(0.0001);
});
