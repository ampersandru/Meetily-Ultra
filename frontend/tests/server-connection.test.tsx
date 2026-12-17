import React from 'react';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';
import { afterEach, expect, mock, test } from 'bun:test';

const calls: Array<[string, any]> = [];
mock.module('next/navigation',()=>({useRouter:()=>({push:()=>{}})}));
const stored = new Map<string,string>();
let fail = false;
let initial: any = null;
let session: any = null;
const admin = { address:'https://meetily.example.com/',user:{id:'admin-id',username:'admin',role:'admin',disabled:false},expires_at:123456,
  capabilities:{api_version:1,library_scope:'user:admin-id',features:{multi_user:true,user_admin:true,remote_library:false,uploads:false,remote_transcription:false}} };
Object.defineProperty(globalThis,'localStorage',{configurable:true,value:{getItem:(key:string)=>stored.get(key) ?? null,setItem:(key:string,value:string)=>stored.set(key,value)}});
mock.module('@tauri-apps/api/core',()=>({invoke:async(command:string,args:any)=>{
  calls.push([command,args]);
  if(command==='get_meetily_server_connection') return initial;
  if(command==='connect_meetily_server') { if(fail) throw 'Login failed'; session=admin; return session; }
  if(command==='list_meetily_server_users') return [admin.user];
  if(command==='create_meetily_server_user') return {id:'alice-id',username:args.username,role:args.role,disabled:false};
  if(command==='disconnect_meetily_server') { session=null; if(fail) throw 'Server revocation failed'; }
}}));
const { ServerConnectionSettings } = await import('../src/components/ServerConnectionSettings');
let root: ReactTestRenderer;
afterEach(async()=>{await act(async()=>root?.unmount());calls.length=0;stored.clear();initial=null;session=null;fail=false;});
const field=(id:string)=>root.root.findByProps({id});
async function fill(id:string,value:string){await act(async()=>field(id).props.onChange({target:{value}}));}
async function submit(index=0){await act(async()=>root.root.findAllByType('form')[index].props.onSubmit({preventDefault(){}}));}

test('address and login use native IPC, secrets clear, only public profile is saved',async()=>{
  await act(async()=>{root=create(<ServerConnectionSettings/>);});
  await fill('meetily-server-address','https://meetily.example.com');await fill('meetily-server-username','admin');await fill('meetily-server-password','test-private-password');
  await submit();
  expect(calls).toContainEqual(['connect_meetily_server',{address:'https://meetily.example.com',username:'admin',password:'test-private-password',remember:false}]);
  expect([...stored.values()]).toEqual([JSON.stringify({address:admin.address,username:'admin'})]);
  expect(JSON.stringify(root.toJSON())).not.toContain('test-private-password');
  expect(JSON.stringify(root.toJSON())).toContain('Native audio capture stays on this computer.');
  await fill('server-new-username','alice');await fill('server-new-password','test-alice-password');
  await submit();
  expect(calls).toContainEqual(['create_meetily_server_user',{username:'alice',password:'test-alice-password',role:'member'}]);
  expect(field('server-new-password').props.value).toBe('');
  expect(JSON.stringify(root.toJSON())).toContain('Created alice.');
  fail=true;
  await act(async()=>root.root.findAllByType('button').find(b=>b.props.children==='Sign out')!.props.onClick());
  expect(field('meetily-server-password').props.value).toBe('');
  expect(root.root.findByProps({role:'alert'}).props.children).toContain('revocation failed');
});

test('failed sign-in clears password and does not save a profile',async()=>{
  fail=true;
  await act(async()=>{root=create(<ServerConnectionSettings/>);});
  await fill('meetily-server-password','test-private-password');await submit();
  expect(field('meetily-server-password').props.value).toBe('');expect(stored.size).toBe(0);
  expect(root.root.findByProps({role:'alert'}).props.children).toBe('Login failed');
});

test('member session never exposes account administration',async()=>{
  initial={...admin,user:{...admin.user,role:'member'},capabilities:{...admin.capabilities,features:{...admin.capabilities.features,user_admin:false}}};
  await act(async()=>{root=create(<ServerConnectionSettings/>);});
  expect(calls.some(([command])=>command==='list_meetily_server_users')).toBe(false);
  expect(root.root.findAllByType('select')).toHaveLength(0);
  expect(JSON.stringify(root.toJSON())).not.toContain('Server users');
});

test('remember login is opt-in and never writes passwords to WebView storage',async()=>{
 await act(async()=>{root=create(<ServerConnectionSettings/>);});
 const remember=root.root.findAllByType('input').find(node=>node.props.type==='checkbox')!;
 expect(remember.props.checked).toBe(false);await act(async()=>remember.props.onChange({target:{checked:true}}));
 await fill('meetily-server-password','test-private-password');await submit();
 expect(calls.find(([name])=>name==='connect_meetily_server')?.[1].remember).toBe(true);
 expect(JSON.stringify([...stored.values()])).not.toContain('test-private-password');
});
