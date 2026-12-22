import React from 'react';import {test,expect} from 'bun:test';import {act,create} from 'react-test-renderer';import {ServerUsers} from '../src/components/server/ServerUsers';
test('Create User reveals the form and submits role, quota and compression in one request',async()=>{
 const calls:any[]=[];let users:any[]=[];const request:any=async(path:string,method='GET',body?:any)=>{calls.push([path,method,body]);if(path==='api/v1/users'&&method==='POST'){const u={id:'new',username:body.username,role:body.role,disabled:false};users=[u];return u;}if(path==='api/v1/users')return users;if(path.endsWith('/storage-policy'))return {quota_bytes:2*1024**3,require_compression:true};return {};};
 let view:any;try{await act(async()=>{view=create(<ServerUsers request={request}/>);});expect(view.root.findAllByType('form')).toHaveLength(0);
 await act(async()=>view.root.findAllByType('button').find((b:any)=>b.props.children==='Create User').props.onClick());
 await act(async()=>{view.root.findByProps({'aria-label':'Username'}).props.onChange({target:{value:'alice'}});view.root.findByProps({'aria-label':'User password'}).props.onChange({target:{value:'synthetic-password'}});view.root.findByProps({'aria-label':'User role'}).props.onChange({target:{value:'admin'}});view.root.findByProps({'aria-label':'User quota GiB'}).props.onChange({target:{value:'2'}});view.root.findByProps({type:'checkbox'}).props.onChange({target:{checked:true}});});
 await act(async()=>view.root.findByType('form').props.onSubmit({preventDefault(){}}));expect(calls).toContainEqual(['api/v1/users','POST',{username:'alice',password:'synthetic-password',role:'admin',quota_bytes:2*1024**3,require_compression:true}]);expect(view.root.findAllByType('form')).toHaveLength(0);expect(JSON.stringify(view.toJSON())).toContain('alice');
 }finally{if(view)await act(async()=>view.unmount());}
});

test('selected user editor contains policy and bottom Save/Cancel; Delete removes the account',async()=>{
 const calls:any[]=[];let users=[{id:'alice',username:'alice',role:'member',disabled:false},{id:'bob',username:'bob',role:'member',disabled:false}];
 const request:any=async(path:string,method='GET',body?:any)=>{calls.push([path,method,body]);if(method==='DELETE'){users=users.filter(u=>u.id!=='alice');return {};}if(path==='api/v1/users')return users;if(path.endsWith('storage-policy'))return {quota_bytes:2*1024**3,require_compression:true};return {};};
 const previous=(globalThis as any).window;(globalThis as any).window={confirm:()=>true};let view:any;
 try{await act(async()=>{view=create(<ServerUsers request={request}/>);});
 const select=()=>view.root.findAllByType('button').find((b:any)=>Array.isArray(b.props.children)&&b.props.children[0]==='alice');
 await act(async()=>select().props.onClick());expect(view.root.findByType('form').parent.type).toBe('li');
 const buttons=view.root.findByType('form').findAllByType('button');expect(buttons.map((b:any)=>b.props.children)).toEqual(['Delete','Save','Cancel']);
 await act(async()=>view.root.findByProps({'aria-label':'User quota GiB'}).props.onChange({target:{value:'3'}}));
 await act(async()=>view.root.findByType('form').props.onSubmit({preventDefault(){}}));
 expect(calls).toContainEqual(['api/v1/users/alice/storage-policy','PUT',{quota_bytes:3*1024**3,require_compression:true}]);
 await act(async()=>select().props.onClick());await act(async()=>view.root.findAllByType('button').find((b:any)=>b.props.children==='Delete').props.onClick());
 expect(calls).toContainEqual(['api/v1/users/alice','DELETE',undefined]);expect(view.root.findAllByType('form')).toHaveLength(0);
 }finally{if(view)await act(async()=>view.unmount());(globalThis as any).window=previous;}
});
