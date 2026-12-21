import {useEffect,useRef} from 'react';

/** Consume a navigation once, even if a summary refresh unloads its target page. */
export function useTranscriptJump(requestKey:string|null|undefined,index:number,jump:(index:number)=>void){
 const consumed=useRef<string|null|undefined>(null);
 useEffect(()=>{
  if(consumed.current===requestKey)return;
  consumed.current=null;
  if(!requestKey||index<0)return;
  const frame=requestAnimationFrame(()=>{consumed.current=requestKey;jump(index);});
  return ()=>cancelAnimationFrame(frame);
 },[requestKey,index,jump]);
}
