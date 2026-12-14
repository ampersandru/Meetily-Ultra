import React from "react";
import {act,create} from "react-test-renderer";
import {expect,mock,test} from "bun:test";
const calls:any[]=[];
const events=new EventTarget();
(globalThis as any).window=events;
const marks=[
 {id:"b",transcriptId:"line1",meetingId:"m1",meetingTitle:"Weekly plan",kind:"bookmark",quote:"",label:"Budget follow-up",color:"yellow",transcript:"Discuss costs",speaker:"Alex",audioStartTime:42.5},
 {id:"h",transcriptId:"line2",meetingId:"m2",meetingTitle:"Review",kind:"highlight",quote:"Ship Friday",label:"",color:"green",transcript:"Ship Friday after review",speaker:"Sam",audioStartTime:90}
];
mock.module("@tauri-apps/api/core",()=>({invoke:async(name:string,args:any)=>{calls.push([name,args]);return marks;}}));
mock.module("@/lib/workspace-api",()=>({onWorkspaceChange:()=>()=>{}}));
mock.module("next/link",()=>({default:({children,...props}:any)=><a {...props}>{children}</a>}));
const {GroupBookmarks}=await import("../src/components/groups/GroupBookmarks");
test("group annotations default to both kinds, filter/search notes and link to segments",async()=>{
 let root:any;
 await act(async()=>{root=create(<GroupBookmarks groupId="g"/>)});
 expect(calls[0]).toEqual(["get_group_annotations",{groupId:"g"}]);
 const inputs=()=>root.root.findAllByType("input").filter((n:any)=>n.props.type==="checkbox");
 expect(inputs().map((n:any)=>n.props.checked)).toEqual([true,true]);
 expect(root.root.findAllByType("li")).toHaveLength(2);
 expect(root.root.findAllByType("a")[0].props.href).toBe("/meeting-details?id=m1&t=line1&ts=42.5");
 await act(async()=>inputs()[0].props.onChange({target:{checked:false}}));
 expect(root.root.findAllByType("li")).toHaveLength(1);
 await act(async()=>inputs()[0].props.onChange({target:{checked:true}}));
 const search=root.root.findByProps({"aria-label":"Search group bookmarks and highlights"});
 await act(async()=>search.props.onChange({target:{value:"budget alex"}}));
 expect(root.root.findAllByType("li")).toHaveLength(1);
 expect(root.root.findAllByType("a")[0].children).toEqual(["Weekly plan"]);
 await act(async()=>search.props.onChange({target:{value:"no match"}}));
 expect(root.root.findAllByType("li")).toHaveLength(0);
 const before=calls.length;
 await act(async()=>{events.dispatchEvent(new Event("ultra-annotations-changed"));});
 expect(calls.length).toBe(before+1);
 await act(async()=>root.update(<GroupBookmarks groupId="other"/>));
 expect(calls.at(-1)).toEqual(["get_group_annotations",{groupId:"other"}]);
 await act(async()=>root.unmount());
});
