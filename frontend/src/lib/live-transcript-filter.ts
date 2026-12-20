import { queueAccountPreference } from '@/lib/account-preference-events';
/** Display-only: retain every original turn for saving, export and later review. */
export const HIDE_GUEST_LIVE_KEY='meetily-hide-guest-live-v1';
export const HIDE_GUEST_LIVE_EVENT='meetily-hide-guest-live-changed';

export function isGuestOnly(speaker?: string | null): boolean {
 return typeof speaker==='string' && /^guest(?:\s+\d+)?$/i.test(speaker.trim());
}
export function visibleLiveTurns<T extends {speaker?: string | null}>(turns:T[],hideGuest:boolean):T[]{
 return hideGuest?turns.filter(turn=>!isGuestOnly(turn.speaker)):turns;
}
export function readAlwaysHideGuestLive(): boolean {
 if(typeof window==='undefined')return false;
 try{return localStorage.getItem(HIDE_GUEST_LIVE_KEY)==='1';}catch{return false;}
}
export function writeAlwaysHideGuestLive(enabled:boolean): void {
 if(typeof window==='undefined')return;
 try{localStorage.setItem(HIDE_GUEST_LIVE_KEY,enabled?'1':'0');window.dispatchEvent(new Event(HIDE_GUEST_LIVE_EVENT));queueAccountPreference({hideGuest:enabled});}catch{}
}
