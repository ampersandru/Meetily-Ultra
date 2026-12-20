 'use client';
import {useEffect,useState} from 'react';
import {ACCOUNT_PREFERENCE_STATUS,preferenceStatus} from '@/lib/account-preference-events';
export function AccountPreferenceStatus(){const [status,setStatus]=useState(preferenceStatus);useEffect(()=>{const refresh=()=>setStatus(preferenceStatus());window.addEventListener(ACCOUNT_PREFERENCE_STATUS,refresh);refresh();return()=>window.removeEventListener(ACCOUNT_PREFERENCE_STATUS,refresh);},[]);
 if(status.state==='saving')return <div role="status" className="border-b border-af-border bg-af-panel px-3 py-1 text-xs text-af-text-3">Saving account settings…</div>;
 if(status.state!=='error')return null;return <div role="alert" className="border-b border-af-border bg-af-panel p-3 text-sm"><span>Account settings could not sync. {status.error}</span> <button className="text-af-accent underline" onClick={()=>window.dispatchEvent(new Event('meetily-retry-account-preferences'))}>Retry settings sync</button></div>;
}
