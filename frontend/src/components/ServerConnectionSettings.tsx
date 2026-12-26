'use client';

import { useEffect, useRef, useState, type FormEvent } from 'react';
import { serverConnection, type ServerConnection } from '@/lib/server-connection';
import {useRouter} from 'next/navigation';
import {activateServer,activateLocal,setLibrarySession} from '@/lib/library-session';

const PROFILE_KEY = 'meetily-server-login-profile-v1';
const inputClass = 'w-full rounded-lg border border-af-border bg-af-panel px-3 py-2 text-sm text-af-text';
const buttonClass = 'rounded-lg border border-af-border px-3 py-2 text-sm text-af-text disabled:opacity-50';

export function ServerConnectionSettings() {
  const router=useRouter();
  const [remember,setRemember]=useState(false);
  const [address, setAddress] = useState('');
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [connection, setConnection] = useState<ServerConnection | null>(null);
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const mounted = useRef(false);

  useEffect(() => {
    mounted.current = true;
    try {
      const profile = JSON.parse(localStorage.getItem(PROFILE_KEY) || '{}');
      if (typeof profile.address === 'string') setAddress(profile.address);
      if (typeof profile.username === 'string') setUsername(profile.username);
    } catch { /* Storage is optional; authentication is held natively. */ }
    let active = true;
    void serverConnection.status().then(async (session) => {
      if (!active) return;
      setConnection(session);
    }).catch((reason) => { if (active) setError(String(reason)); })
      .finally(() => { if (active) setBusy(false); });
    return () => { active = false; mounted.current = false; };
  }, []);

  async function run(action: () => Promise<void>) {
    setBusy(true); setError(''); setNotice('');
    try { await action(); }
    catch (reason) { if (mounted.current) setError(String(reason)); }
    finally { if (mounted.current) setBusy(false); }
  }

  function signIn(event: FormEvent, browser = false) {
    event.preventDefault();
    const secret = password;
    setPassword('');
    void run(async () => {
      const session = browser ? await serverConnection.browser(address, remember) : await serverConnection.connect(address, username, secret, remember);
      if (!mounted.current) return;
      setConnection(session);
      await activateServer(session);
      router.push('/meetings');
      try { localStorage.setItem(PROFILE_KEY, JSON.stringify({ address: session.address, username: session.user.username })); } catch { /* Sign-in does not require storage. */ }
    });
  }

  return (
    <section className="space-y-4 rounded-xl border border-af-border p-5" aria-labelledby="server-connection-heading">
      <div>
        <h3 id="server-connection-heading" className="font-medium text-af-text">Meetily Server · Preview</h3>
        <p className="mt-1 text-sm text-af-text-3">Sign in to a self-hosted server. Open its library to browse server meetings, or keep using Local. Native audio capture stays on this computer.</p>
      </div>
      {error && <p role="alert" className="text-sm text-red-500">{error}</p>}
      {notice && <p role="status" className="text-sm text-af-text-2">{notice}</p>}
      {connection ? (
        <>
          <p role="status" className="text-sm text-af-text-2">Signed in as {connection.user.username} ({connection.user.role}) at {connection.address}</p>
          <p className="text-xs text-af-text-3">Remembered sessions restore automatically using this device’s protected credential store. Sign out removes the saved session.</p>
          <button type="button" className={buttonClass} disabled={busy} onClick={()=>router.push('/server')}>Open server library</button>
          <button type="button" className={buttonClass} disabled={busy} onClick={() => { void run(async () => {
            try { await serverConnection.disconnect();
            await activateLocal();setLibrarySession(null,false);router.push('/'); }
            finally { if (mounted.current) { setConnection(null); } }
          }); }}>Sign out</button>
          {connection.capabilities.features.user_admin&&<button type="button" className={buttonClass} disabled={busy} onClick={()=>void run(async()=>{await activateServer(connection);router.push('/settings?section=admin');})}>Manage users in Admin</button>}
        </>
      ) : (
        <form onSubmit={signIn} className="space-y-3">
          <label className="block text-sm text-af-text-2" htmlFor="meetily-server-address">Server address</label>
          <input id="meetily-server-address" className={inputClass} type="url" placeholder="https://meetily.example.com" autoComplete="url" value={address} onChange={(event) => setAddress(event.target.value)} disabled={busy} required />
          <p className="text-xs text-af-text-3">Use HTTPS. Local testing also accepts http://localhost:8179.</p>
          <label className="block text-sm text-af-text-2" htmlFor="meetily-server-username">Username</label>
          <input id="meetily-server-username" className={inputClass} autoComplete="username" maxLength={64} value={username} onChange={(event) => setUsername(event.target.value)} disabled={busy} required />
          <label className="block text-sm text-af-text-2" htmlFor="meetily-server-password">Password</label>
          <input id="meetily-server-password" className={inputClass} type="password" autoComplete="current-password" maxLength={1024} value={password} onChange={(event) => setPassword(event.target.value)} disabled={busy} required />
          <label className="flex gap-2 text-sm"><input type="checkbox" checked={remember} onChange={e=>setRemember(e.target.checked)}/>Remember login on this device</label><button className={buttonClass} type="submit" disabled={busy}>{busy ? 'Checking connection…' : 'Sign in'}</button>
          <button className={buttonClass} type="button" disabled={busy || !address} onClick={event => signIn(event, true)}>Sign in with browser (SSO)</button>
        </form>
      )}
    </section>
  );
}
