import React from 'react';
import {act,create} from 'react-test-renderer';
import {expect,test} from 'bun:test';
import {ServerModels} from '../src/components/server/ServerModels';
test('discovered models populate selection and manual model entry remains usable',async()=>{
 const calls:any[]=[];let fail=false;
 const request:any=async(path:string,method:string,body:any)=>{calls.push([path,method,body]);if(path==='api/v1/providers/test'){if(fail)throw new Error('Discovery unsupported');return {models:['alpha','beta']};}return [];};
 let view:any;await act(async()=>{view=create(<ServerModels request={request} task="summary"/>);});
 const root=view.root;
 const add=()=>root.findAllByType('button').find((n:any)=>n.props.children==='Add endpoint');
 expect(root.findAllByType('form')).toHaveLength(0);await act(async()=>add().props.onClick());
 await act(async()=>{root.findAllByType('input').find((n:any)=>n.props.type==='url').props.onChange({target:{value:'https://provider/v1'}});});
 const probe=()=>root.findAllByType('button').find((n:any)=>n.props.children==='Test endpoint & list models');
 await act(async()=>{probe().props.onClick();});
 const choice=root.findAllByType('select').find((n:any)=>n.findAllByType('option').some((o:any)=>o.props.value==='beta'));
 expect(choice).toBeDefined();await act(async()=>choice.props.onChange({target:{value:'beta'}}));
 await act(async()=>root.findByType('form').props.onSubmit({preventDefault(){}}));expect(calls.findLast(c=>c[1]==='PUT')[2].model).toBe('beta');
 fail=true;await act(async()=>add().props.onClick());await act(async()=>probe().props.onClick());
 const manual=root.findAllByType('input').find((n:any)=>n.props.maxLength===256);await act(async()=>manual.props.onChange({target:{value:'custom-model'}}));
 await act(async()=>root.findByType('form').props.onSubmit({preventDefault(){}}));expect(calls.findLast(c=>c[1]==='PUT')[2].model).toBe('custom-model');
 await act(async()=>view.unmount());
});

test('editing stays beneath the selected endpoint and submits its previous ID',async()=>{
 const calls:any[]=[];const p={id:'old',kind:'summary',protocol:'openai',base_url:'https://provider/v1',model:'alpha',idle_seconds:300};
 const request:any=async(path:string,method='GET',body?:any)=>{calls.push([path,method,body]);return path==='api/v1/providers'?[p]:[];};
 let view:any;try{await act(async()=>{view=create(<ServerModels request={request}/>);});
 await act(async()=>view.root.findAllByType('button').find((b:any)=>Array.isArray(b.props.children)&&b.props.children[0]==='old').props.onClick());
 expect(view.root.findByType('form').parent.type).toBe('li');
 await act(async()=>view.root.findByProps({'aria-label':'Provider ID'}).props.onChange({target:{value:'renamed'}}));
 await act(async()=>view.root.findByType('form').props.onSubmit({preventDefault(){}}));
 expect(calls.findLast(c=>c[1]==='PUT')[2]).toMatchObject({id:'renamed',previous_id:'old',api_key:null});
 }finally{if(view)await act(async()=>view.unmount());}
});

test('built-in voice runtimes stay outside the endpoint catalog',async()=>{
 const request:any=async(path:string)=>path==='api/v1/providers'?[{id:'built-in-voice',kind:'voice',protocol:'voice_local',model:'wespeaker',idle_seconds:0},{id:'added-voice',kind:'voice',protocol:'voice_embed',model:'wespeaker',idle_seconds:0}]:[];
 let view:any;try{await act(async()=>{view=create(<ServerModels request={request}/>);});expect(JSON.stringify(view.toJSON())).not.toContain('built-in-voice');expect(JSON.stringify(view.toJSON())).toContain('added-voice');}finally{if(view)await act(async()=>view.unmount());}
});
