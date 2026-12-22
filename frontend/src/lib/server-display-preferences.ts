import {serverApi} from './server-api';
import type {ServerConnection} from './server-connection';
import {applyAppTheme} from './app-theme';
import {AccountPreferenceSync} from './account-preference-sync';
import {installPreferenceWriter,reportPreferenceStatus} from './account-preference-events';
export const SERVER_PREFERENCE_KEYS=['meetily_user_name','meetily-transcript-left-aligned','meetily-transcript-hide-speaker-dots','meetily_theme','meetily-labs-v1','meetily-hide-guest-live-v1','summaryLanguageDefault','meetily-transcript-line-limit'];
export function applyServerPreferences(data:Record<string,unknown>){
 localStorage.setItem('meetily_user_name',typeof data.userName==='string'?data.userName:'');
 for(const [field,key]of [['leftAligned','meetily-transcript-left-aligned'],['hideSpeakerDots','meetily-transcript-hide-speaker-dots']])localStorage.setItem(key,String(data[field]===true));
 const theme=['midnight','vanilla','charcoal','deep-night'].includes(String(data.theme))?data.theme as 'midnight'|'vanilla'|'charcoal'|'deep-night':'midnight';applyAppTheme(theme,true);
 localStorage.setItem('meetily-hide-guest-live-v1',data.hideGuest===true?'1':'0');
 if(typeof data.summaryLanguage==='string')localStorage.setItem('summaryLanguageDefault',data.summaryLanguage);else localStorage.removeItem('summaryLanguageDefault');
 let line={enabled:false,minutes:1};try{const value=JSON.parse(String(data.transcriptLineLimit??'{}'));if(Number.isSafeInteger(value.minutes)&&value.minutes>=1)line={enabled:value.enabled===true,minutes:value.minutes};}catch{}localStorage.setItem('meetily-transcript-line-limit',JSON.stringify(line));
 let labs:Record<string,unknown>={};try{const parsed=JSON.parse(localStorage.getItem('meetily-labs-v1')||'{}');if(parsed&&typeof parsed==='object'&&!Array.isArray(parsed))labs=parsed;}catch{}
 for(const [field,fallback]of [['transcriptScrubbing',true],['wordTimestamps',false],['cleanTranscript',true]] as const)labs[field]=typeof data[field]==='boolean'?data[field]:fallback;
 localStorage.setItem('meetily-labs-v1',JSON.stringify(labs));
 for(const event of ['af-user-name','meetily-transcript-layout-changed','meetily-hide-guest-live-changed','meetily-labs-changed','meetily-summary-default-changed','meetily-transcript-line-limit-changed'])window.dispatchEvent(new Event(event));
}
export function startServerPreferenceSync(session:ServerConnection,isCurrent:()=>boolean){
 const sync=new AccountPreferenceSync((path,method,body)=>serverApi.request(session,path,method,body),applyServerPreferences,reportPreferenceStatus,isCurrent);
 reportPreferenceStatus({state:'loading'});try{applyServerPreferences({});}catch(e){reportPreferenceStatus({state:'error',error:String(e)});}
 const removeWriter=installPreferenceWriter(patch=>sync.save(patch));
 const refresh=()=>void sync.refresh();const retry=()=>void sync.retry().catch(()=>{});
 const timer=setInterval(refresh,10000);(timer as unknown as {unref?:()=>void}).unref?.();window.addEventListener('focus',refresh);window.addEventListener('online',retry);window.addEventListener('meetily-retry-account-preferences',retry);
 const ready=sync.refresh();
 return {ready,stop:()=>{sync.stop();removeWriter();clearInterval(timer);window.removeEventListener('focus',refresh);window.removeEventListener('online',retry);window.removeEventListener('meetily-retry-account-preferences',retry);reportPreferenceStatus({state:'local'});}};
}
