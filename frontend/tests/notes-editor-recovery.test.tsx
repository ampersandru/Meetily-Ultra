import React from 'react';
import {test,expect,mock} from 'bun:test';
import {create,act} from 'react-test-renderer';
let initial:any, changed:()=>Promise<void>=async()=>{};let reject=false;
const editor={document:[{type:'paragraph',content:'saved'}],tryParseMarkdownToBlocks:async()=>[],replaceBlocks:()=>{},onChange:(fn:any)=>{changed=fn;return ()=>{};}};
mock.module('@blocknote/react',()=>({useCreateBlockNote:(options:any)=>{initial=options.initialContent;if(reject)throw new Error('synthetic invalid block');if(initial&&!Array.isArray(initial))throw new Error('invalid initialContent');return editor;},GridSuggestionMenuController:()=>null,SuggestionMenuController:()=>null}));
mock.module('@blocknote/shadcn',()=>({BlockNoteView:()=>React.createElement('div',null,'Editor')}));
mock.module('../src/lib/app-theme',()=>({themeInfo:()=>({dark:false}),useAppTheme:()=>['light']}));
mock.module('../src/lib/blocknote-markdown',()=>({blocksToMarkdownSafely:async()=>({ok:true,markdown:'saved'})}));
mock.module('../src/components/editor/blocknote-menus',()=>({useBlockNoteLayer:()=>null,blockNoteMenus:{},BlockNoteLayerProvider:({children}:any)=>children}));
(globalThis as any).window={setTimeout};
const {NotesEditor}=await import('../src/components/editor/NotesEditor');
test('legacy serialized notes open as blocks and can save later edits',async()=>{
 let view:any;let saves=0;
 await act(async()=>{view=create(<NotesEditor initialBlocks={JSON.stringify([{id:'stable',type:'paragraph',content:'Saved note'}])} onChange={()=>{saves++;}}/>);});
 expect(initial[0].id).toBe('stable');expect(initial[0].content).toBe('Saved note');
 await new Promise(r=>setTimeout(r,80));await act(async()=>{await changed();});expect(saves).toBe(1);await act(async()=>view.unmount());
});
test('partially malformed notes keep valid blocks but cannot autosave over originals',async()=>{
 let view:any;let saves=0;
 await act(async()=>{view=create(<NotesEditor initialBlocks={[{type:'paragraph',content:'Kept'},null]} onChange={()=>{saves++;}}/>);});
 expect(JSON.stringify(view.toJSON())).toContain('Autosave is paused');
 await new Promise(r=>setTimeout(r,80));await act(async()=>{await changed();});expect(saves).toBe(0);await act(async()=>view.unmount());
});
test('an unsupported editor schema cannot crash the surrounding meeting',async()=>{
 reject=true;let view:any;try{await act(async()=>{view=create(<NotesEditor initialBlocks={[{type:'futureBlock'}]} initialMarkdown="Original preserved"/>);});expect(JSON.stringify(view.toJSON())).toContain('Original preserved');expect(JSON.stringify(view.toJSON())).toContain('autosave is paused');}finally{reject=false;await act(async()=>view?.unmount());}
});
