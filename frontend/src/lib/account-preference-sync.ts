import type {PreferencePatch,PreferenceStatus} from './account-preference-events';
type Doc={data:Record<string,unknown>;revision:number};
export class AccountPreferenceSync{
 private active=true;private serial=0;private revision=-1;private queued=0;
 private tail:Promise<void>=Promise.resolve();private draft:PreferencePatch={};
 constructor(private request:<T>(path:string,method?:string,body?:unknown)=>Promise<T>,private apply:(data:Record<string,unknown>)=>void,private status:(s:PreferenceStatus)=>void,private current:()=>boolean){}
 private live(){return this.active&&this.current();}
 async refresh(){
  if(!this.live()||this.queued||Object.keys(this.draft).length)return;
  const serial=this.serial;
  try{const doc=await this.request<Doc>('api/v1/account-preferences');if(this.live()&&serial===this.serial&&doc.revision>=this.revision){if(doc.revision!==this.revision)this.apply(doc.data??{});this.revision=doc.revision;this.status({state:'saved'});}}
  catch(e){if(this.live())this.status({state:'error',error:String(e)});}
 }
 save(patch:PreferencePatch):Promise<void>{
  if(!this.live())return Promise.reject(new Error('The server account changed.'));
  if(this.queued>=64){const error='Too many pending settings changes. Wait and retry.';this.status({state:'error',error});return Promise.reject(new Error(error));}
  Object.assign(this.draft,patch);this.serial++;this.queued++;this.status({state:'saving'});
  const operation=this.tail.then(async()=>{
   if(!this.live())throw new Error('The server account changed.');
   try{const doc=await this.request<Doc>('api/v1/account-preferences','PATCH',patch);
    if(this.live()){this.revision=Math.max(this.revision,doc.revision);for(const [k,v]of Object.entries(patch))if(this.draft[k]===v)delete this.draft[k];this.apply({...doc.data,...this.draft});}
   }catch(e){if(this.live())this.status({state:'error',error:String(e)});throw e;}
   finally{this.queued--;if(this.live()&&!this.queued&&!Object.keys(this.draft).length)this.status({state:'saved'});}
  });this.tail=operation.catch(()=>{});return operation;
 }
 retry(){return Object.keys(this.draft).length?this.save({...this.draft}):this.refresh();}
 stop(){this.active=false;this.serial++;}
}
