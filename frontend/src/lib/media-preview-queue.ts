// Bound expensive frame extraction across both search panels and attachment details.
const cache=new Map<string,string>(),pending=new Map<string,Promise<string>>();
let active=0;const waiting:(()=>void)[]=[];
async function slot(){if(active<2){active++;return;}if(waiting.length>=128)throw new Error('Preview queue is full');await new Promise<void>(r=>waiting.push(r));}
function release(){const next=waiting.shift();if(next)next();else active--;}
export function mediaPreview(key:string,load:()=>Promise<string>):Promise<string>{
 const found=cache.get(key);if(found)return Promise.resolve(found);
 const ongoing=pending.get(key);if(ongoing)return ongoing;
 const task=(async()=>{await slot();try{let value='';for(let attempt=0;attempt<3;attempt++){try{value=await load();break;}catch(e){if(attempt===2||!/(429|busy)/i.test(String(e)))throw e;await new Promise(r=>setTimeout(r,250*(attempt+1)));}}
 if(value&&value.length<=3*1024*1024){cache.set(key,value);while(cache.size>16)cache.delete(cache.keys().next().value!);}return value;
 }finally{release();}})();pending.set(key,task);void task.then(()=>pending.delete(key),()=>pending.delete(key));return task;
}
