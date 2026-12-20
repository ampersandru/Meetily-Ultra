import React from 'react';
import {act,create,type ReactTestRenderer} from 'react-test-renderer';
import {test,expect,mock,afterEach} from 'bun:test';
Object.assign(globalThis,{window:Object.assign(new EventTarget(),{setTimeout,clearTimeout})});
let fetchPeople:()=>Promise<any[]>=async()=>[];
const event='fixture-workspace-change';
mock.module('../src/lib/library-session',()=>({LIBRARY_CHANGED:'fixture-library-change'}));
mock.module('../src/lib/action-item-sync',()=>({backfillActionItems:async()=>{}}));
mock.module('../src/lib/workspace-api',()=>({listGroups:async()=>[],listPeople:()=>fetchPeople(),onWorkspaceChange:(kinds:string[],callback:any)=>{const listener=(e:any)=>{if(kinds.includes(e.detail.kind))callback(e.detail);};window.addEventListener(event,listener);return()=>window.removeEventListener(event,listener);}}));
const {WorkspaceProvider,useWorkspace}=await import('../src/contexts/WorkspaceContext');
let latest:any;let view:ReactTestRenderer|null=null;
function Observe(){latest=useWorkspace();return null;}
const person=(n:number)=>[{id:'contact',displayName:'Fixture',meetingCount:n}];
async function mount(){await act(async()=>{view=create(<WorkspaceProvider><Observe/></WorkspaceProvider>);});}
afterEach(async()=>{await act(async()=>view?.unmount());view=null;});
test('meeting transfer events refresh contact counts without waiting for a contact mutation',async()=>{
 fetchPeople=async()=>person(0);await mount();expect(latest.people[0].meetingCount).toBe(0);
 fetchPeople=async()=>person(1);await act(async()=>{window.dispatchEvent(new CustomEvent(event,{detail:{kind:'meetings'}}));});expect(latest.people[0].meetingCount).toBe(1);
});
test('older responses cannot replace newer contact counts',async()=>{
 fetchPeople=async()=>person(0);await mount();let old:any,next:any;
 fetchPeople=()=>new Promise(resolve=>old=resolve);let first:Promise<void>;await act(async()=>{first=latest.refreshPeople();});
 fetchPeople=()=>new Promise(resolve=>next=resolve);let second:Promise<void>;await act(async()=>{second=latest.refreshPeople();});
 await act(async()=>{next(person(2));await second!;});await act(async()=>{old(person(1));await first!;});expect(latest.people[0].meetingCount).toBe(2);
});
test('library switch clears old contacts and invalidates in-flight work',async()=>{
 fetchPeople=async()=>person(3);await mount();let previous:any;
 fetchPeople=()=>new Promise(resolve=>previous=resolve);let pending:Promise<void>;await act(async()=>{pending=latest.refreshPeople();});
 fetchPeople=async()=>[{id:'new-account',displayName:'Other',meetingCount:4}];await act(async()=>{window.dispatchEvent(new Event('fixture-library-change'));});
 await act(async()=>{previous(person(9));await pending!;});expect(latest.people[0].id).toBe('new-account');
});
