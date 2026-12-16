import {saveUserName} from '@/hooks/useUserName';
import {serverApi} from './server-api';
import type {ServerConnection} from './server-connection';
/** Mirror account-owned display preferences only; model/capture settings stay native. */
export async function syncServerDisplayPreferences(session:ServerConnection,isCurrent:()=>boolean){
 const doc=await serverApi.request<any>(session,'api/v1/workspace/preferences/profile');if(!isCurrent())return;
 const data=doc.data??{};
 saveUserName(typeof data.userName==='string'?data.userName:'');
 for(const [field,key]of [['leftAligned','meetily-transcript-left-aligned'],['hideSpeakerDots','meetily-transcript-hide-speaker-dots']])if(typeof data[field]==='boolean')localStorage.setItem(key,String(data[field]));
 window.dispatchEvent(new Event('meetily-transcript-layout-changed'));
}
