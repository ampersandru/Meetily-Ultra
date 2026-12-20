export type PreferencePatch=Record<string,string|boolean|null>;
export type PreferenceStatus={state:'local'|'loading'|'saving'|'saved'|'error';error?:string};
export const ACCOUNT_PREFERENCE_STATUS='meetily-account-preference-status';
let writer:((patch:PreferencePatch)=>Promise<void>)|null=null;
let status:PreferenceStatus={state:'local'};
export function preferenceStatus(){return status;}
export function reportPreferenceStatus(next:PreferenceStatus){status=next;if(typeof window!=='undefined')window.dispatchEvent(new Event(ACCOUNT_PREFERENCE_STATUS));}
export function installPreferenceWriter(next:typeof writer){writer=next;return()=>{if(writer===next)writer=null;};}
export function saveAccountPreferences(patch:PreferencePatch){return writer?writer(patch):Promise.reject(new Error('Server settings are not connected yet. Reopen the server connection and retry.'));}
// Existing synchronous display controls stay responsive. Failures remain visible
// in the account sync banner and keep their draft for an explicit retry.
export function queueAccountPreference(patch:PreferencePatch){if(writer)void writer(patch).catch(()=>{});}
