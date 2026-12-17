class MeetilyLiveAudio extends AudioWorkletProcessor {
 constructor(){super();this.phase=0;this.sum=0;this.count=0;this.buffer=new Float32Array(16000*8);this.length=0;this.paused=true;this.clock=0;this.port.onmessage=event=>{if(event.data.reset)this.clock=0;this.paused=!!event.data.paused;this.length=0;this.phase=0;this.sum=0;this.count=0;};}
 process(inputs,outputs){
  if(this.paused)return true;
  const channels=inputs[0];if(!channels?.length)return true;
  for(let i=0;i<channels[0].length;i++){
   let sample=0;for(const channel of channels)sample+=channel[i]/channels.length;
   this.sum+=sample;this.count++;this.phase+=16000;
   if(this.phase>=sampleRate){this.phase-=sampleRate;this.buffer[this.length++]=this.sum/this.count;this.clock++;this.sum=0;this.count=0;}
   if(this.length===this.buffer.length){this.port.postMessage({samples:this.buffer,start:(this.clock-this.buffer.length)/16000,end:this.clock/16000},[this.buffer.buffer]);this.buffer=new Float32Array(16000*8);this.length=0;}
  }
  return true;
 }
}
registerProcessor('meetily-live-audio',MeetilyLiveAudio);
