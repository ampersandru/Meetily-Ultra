import React from 'react';
import {act, create} from 'react-test-renderer';
import {test, expect, mock} from 'bun:test';
(globalThis as any).window = new EventTarget();
mock.module('@tauri-apps/api/core',()=>({invoke:async()=>{}}));
const marks = [{id:'b',kind:'bookmark',transcriptId:'t',label:''},{id:'h',kind:'highlight',transcriptId:'t',label:'',quote:'word',color:'yellow'}];
mock.module('@/lib/transcript-editor',()=>({ANNOTATIONS_CHANGED:'marks',loadDocument:async()=>({annotations:marks,lines:[{id:'t',transcript:'word',audioStartTime:0}]}),saveEdit:async()=>{},highlightClass:()=>''}));
mock.module('@/lib/live-annotations',()=>({readLiveAnnotations:()=>marks.map(annotation=>({annotation,time:0,text:'word'})),removeLiveAnnotation:()=>{}}));
mock.module('next/link',()=>({default:({children,...props}:any)=><a {...props}>{children}</a>}));
const {MeetingBookmarks}=await import('../src/components/meeting/MeetingBookmarks');
const {LiveBookmarks}=await import('../src/components/recording/LiveBookmarks');
for(const live of [false,true]) test(`${live?'live':'saved'} filters default to both and preserve independent visibility`,async()=>{
 let root:any;await act(async()=>{root=create(live?<LiveBookmarks onJumpTo={()=>{}}/>:<MeetingBookmarks meetingId="m"/>);});
 const boxes=()=>root.root.findAllByType('input').filter((n:any)=>n.props.type==='checkbox');
 const articles=()=>root.root.findAllByType('article');
 expect(boxes().map((n:any)=>n.props.checked)).toEqual([true,true]);expect(articles()).toHaveLength(2);
 await act(async()=>boxes()[0].props.onChange({target:{checked:false}}));expect(articles()).toHaveLength(1);expect(articles()[0].findAllByType('p')[0].props.children).toBe('word');
 await act(async()=>boxes()[1].props.onChange({target:{checked:false}}));expect(articles()).toHaveLength(0);
 await act(async()=>boxes()[0].props.onChange({target:{checked:true}}));expect(articles()).toHaveLength(1);
 await act(async()=>root.unmount());
});

test('saved annotations search matches notes and quoted text',async()=>{
 let root:any;await act(async()=>{root=create(<MeetingBookmarks meetingId="m"/>)});
 const search=root.root.findByProps({'aria-label':'Search bookmarks and highlights'});
 await act(async()=>search.props.onChange({target:{value:'missing'}}));
 expect(root.root.findAllByType('article')).toHaveLength(0);
 await act(async()=>search.props.onChange({target:{value:'WORD'}}));
 expect(root.root.findAllByType('article')).toHaveLength(2);
 await act(async()=>root.unmount());
});
