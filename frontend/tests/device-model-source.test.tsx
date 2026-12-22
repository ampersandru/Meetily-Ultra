import React from 'react';
import {act,create} from 'react-test-renderer';
import {expect,mock,test} from 'bun:test';
const calls:any[]=[];const emitted:any[]=[];let config:any={provider:'builtin-ai',model:'fixture-local'};let source='remote-summary';let rejected=false;
mock.module('@tauri-apps/api/core',()=>({invoke:async(command:string,args:any)=>{calls.push([command,args]);if(command==='api_get_model_config')return config;if(command==='api_get_custom_openai_config')return {endpoint:'https://example.invalid/v1',model:'updated-model',apiKey:'synthetic'};if(args.path==='api/v1/providers')return [{id:'remote-summary',kind:'summary',model:'chat'},{id:'remote-embed',kind:'embed',model:'vectors'}];if(args.method==='PUT'){if(rejected)throw new Error('Finish recording first');if(args.path.includes('task-models'))source=args.body.source;}return {source};}}));
mock.module('@/lib/desktop-events',()=>({emit:async(name:any,payload:any)=>{emitted.push([name,payload]);}}));
const {DeviceModelSource,deviceAiRequest}=await import('../src/components/DeviceModelSource');
test('one task selector reveals local models only after successful activation',async()=>{
 let view:any;try{await act(async()=>{view=create(<DeviceModelSource task="summary"><p>Local downloads</p></DeviceModelSource>);});
 let select=view.root.findByType('select');expect(select.findAllByType('option').map((o:any)=>o.props.value)).toEqual(['local','remote-summary']);expect(JSON.stringify(view.toJSON())).not.toContain('Local downloads');
 rejected=true;await act(async()=>select.props.onChange({target:{value:'local'}}));expect(view.root.findByType('select').props.value).toBe('remote-summary');expect(JSON.stringify(view.toJSON())).toContain('Finish recording first');
 rejected=false;await act(async()=>select.props.onChange({target:{value:'local'}}));expect(JSON.stringify(view.toJSON())).toContain('Local downloads');expect(calls.findLast(c=>c[1]?.method==='PUT')[1].body).toMatchObject({source:'local',model:'fixture-local'});
 expect(view.root.findAllByType('input')).toHaveLength(0);
 }finally{if(view)await act(async()=>view.unmount());}
});

test('editing endpoints refreshes consumers with the committed native configuration',async()=>{
 config={provider:'custom-openai',model:'updated-model'};
 await deviceAiRequest('api/v1/providers','PUT',{kind:'summary',id:'remote-summary'});
 expect(emitted.at(-1)).toEqual(['model-config-updated',{provider:'custom-openai',model:'updated-model',customOpenAIEndpoint:'https://example.invalid/v1',customOpenAIModel:'updated-model',customOpenAIApiKey:'synthetic',maxTokens:undefined,temperature:undefined,topP:undefined}]);
});
