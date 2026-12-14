import {expect,test} from "bun:test";
import {attachmentDropHref,attachmentDropTarget,routeFileDrop} from "../src/lib/attachment-drop";
test("meeting and group drops resolve the current owner including exported routes",()=>{
 expect(attachmentDropTarget("/meeting-details","?id=m%201")).toEqual({meetingId:"m 1",groupId:null,kind:"meeting"});
 expect(attachmentDropTarget("/groups.html","?id=g")).toEqual({meetingId:null,groupId:"g",kind:"group"});
 expect(attachmentDropTarget("/groups/index.html","?id=g")).toEqual({meetingId:null,groupId:"g",kind:"group"});
 expect(attachmentDropTarget("/groups","?id=")).toBeNull();
 expect(attachmentDropTarget("/meetings","?id=m")).toBeNull();
});
test("drops attach all paths once and never open recording import on owner pages",async()=>{
 const calls:any[]=[],imports:any[]=[];
 const attach=async(target:any,paths:string[])=>{calls.push({target,paths});};
 const paths=["C:/slides.pdf","C:/video.mp4"];
 await routeFileDrop(paths,{pathname:"/meeting-details",search:"?id=m"},attach,files=>imports.push(files));
 await routeFileDrop(paths,{pathname:"/groups",search:"?id=g"},attach,files=>imports.push(files));
 expect(calls).toHaveLength(2);expect(calls[0].paths).toEqual(paths);expect(calls[1].target.groupId).toBe("g");expect(imports).toHaveLength(0);
 await routeFileDrop(paths,{pathname:"/",search:""},attach,files=>imports.push(files));
 expect(imports).toEqual([paths]);
});
test("attachment errors do not fall through to new meeting import",async()=>{
 let imported=false;
 await expect(routeFileDrop(["C:/folder"],{pathname:"/groups",search:"?id=g"},async()=>{throw new Error("regular files only");},()=>{imported=true;})).rejects.toThrow("regular files only");
 expect(imported).toBe(false);
});

test("successful meeting drops open Attachments without losing playback or changing a newer destination",()=>{
 const target=attachmentDropTarget("/meeting-details","?id=m")!;
 expect(attachmentDropHref(target,{pathname:"/meeting-details",search:"?id=m&ts=42&play=1"})).toBe("/meeting-details?id=m&ts=42&play=1&section=attachments");
 expect(attachmentDropHref(target,{pathname:"/meeting-details",search:"?id=other"})).toBeNull();
 expect(attachmentDropHref(attachmentDropTarget("/groups","?id=g")!,{pathname:"/groups",search:"?id=g"})).toBeNull();
});
