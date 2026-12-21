import React from 'react';
import {act,create,type ReactTestRenderer} from 'react-test-renderer';
import {test,expect} from 'bun:test';
const values=new Map<string,string>();const events=new EventTarget();const attributes=new Map<string,string>();const classes=new Set<string>();
Object.assign(globalThis,{window:Object.assign(events,{dispatchEvent:events.dispatchEvent.bind(events),addEventListener:events.addEventListener.bind(events),removeEventListener:events.removeEventListener.bind(events)}),localStorage:{getItem:(k:string)=>values.get(k)??null,setItem:(k:string,v:string)=>values.set(k,v),removeItem:(k:string)=>values.delete(k)},document:{documentElement:{setAttribute:(k:string,v:string)=>attributes.set(k,v),classList:{toggle:(k:string,on:boolean)=>on?classes.add(k):classes.delete(k)}}}});
const {ThemePicker}=await import('../src/components/settings/ThemePicker');
test('shared theme picker persists all desktop themes and switches light/dark tokens in browser',async()=>{let tree!:ReactTestRenderer;await act(async()=>{tree=create(<ThemePicker/>);});const choices=tree.root.findAllByProps({role:'radio'});expect(choices).toHaveLength(4);for(const [index,id] of ['midnight','vanilla','charcoal','deep-night'].entries()){await act(async()=>choices[index].props.onClick());expect(values.get('meetily_theme')).toBe(id);expect(attributes.get('data-theme')).toBe(id);expect(classes.has('dark')).toBe(id!=='vanilla');expect(tree.root.findAllByProps({'aria-checked':true})).toHaveLength(1);}await act(async()=>tree.unmount());});

test('server account theme restores Deep Night without reverting to Midnight',async()=>{
 const {applyServerPreferences}=await import('../src/lib/server-display-preferences');
 applyServerPreferences({theme:'deep-night'});
 expect(values.get('meetily_theme')).toBe('deep-night');expect(attributes.get('data-theme')).toBe('deep-night');
 expect(classes.has('dark')).toBe(true);
});
