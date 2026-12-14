import React from "react";
import { act, create } from "react-test-renderer";
import { expect, test, mock } from "bun:test";
const storage = new Map<string, string>();
const disk = new Map<string, unknown>();
mock.module("@tauri-apps/plugin-store",()=>({load:async()=>({get:async(key:string)=>disk.get(key),set:async(key:string,value:unknown)=>{disk.set(key,JSON.parse(JSON.stringify(value)));},save:async()=>{}})}));
(globalThis as any).localStorage = {
  getItem: (key: string) => storage.get(key) ?? null,
  setItem: (key: string, value: string) => storage.set(key, value),
};
(globalThis as any).ResizeObserver = class {
  observe() {}
  disconnect() {}
};
const { GroupLayout } = await import("../src/components/groups/GroupLayout");
const widgets = [
  { id: "a", title: "Alpha", content: <p>Alpha content</p> },
  { id: "b", title: "Beta", content: <p>Beta content</p> },
];
test("group layout persists reorder, width, collapse and visibility independently per group", async () => {
  let root: any;
  await act(async () => {
    root = create(<GroupLayout groupId="g" widgets={widgets} />);
  });
  const edit = () =>
    root.root
      .findAllByType("button")
      .find((n: any) => n.children.includes("Edit layout"));
  await act(async () => edit().props.onClick());
  (globalThis as any).document={elementFromPoint:()=>({closest:()=>({dataset:{widgetId:'a'}})})};
  await act(async()=>root.root.findByProps({'aria-label':'Move Beta'}).props.onPointerDown({preventDefault(){},pointerId:1,clientX:0,clientY:0,currentTarget:{setPointerCapture(){}}}));
  await act(async()=>root.root.findAllByType('div').find((n:any)=>n.props.onPointerMove).props.onPointerMove({clientX:50,clientY:50}));
  await act(async()=>root.root.findAllByType('div').find((n:any)=>n.props.onPointerMove).props.onPointerUp());
  expect(
    root.root.findAllByType("section").map((n: any) => n.props["aria-label"]),
  ).toEqual(["Beta layout box", "Alpha layout box"]);
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Alpha width" })
      .props.onChange({ target: { value: "6" } }),
  );
  await act(async () =>
    root.root.findByProps({ "aria-label": "Collapse Alpha" }).props.onClick(),
  );
  await act(async () =>
    root.root.findByProps({ "aria-label": "Hide Beta" }).props.onClick(),
  );
  await act(async () => root.unmount());
  storage.clear(); // Simulate a fresh WebView: the native store must restore it.
  await act(async () => {
    root = create(<GroupLayout groupId="g" widgets={widgets} />);
  });
  expect(
    root.root.findAllByProps({ "aria-label": "Beta layout box" }),
  ).toHaveLength(0);
  expect(root.root.findByProps({ "aria-label": "Expand Alpha" })).toBeDefined();
  const saved = disk.get("meetily:group-layout:g") as any;
  expect(saved[0].id).toBe("b");
  expect(saved[1].columns).toBe(6);
  await act(async () => root.unmount());
  await act(async () => {
    root = create(<GroupLayout groupId="other" widgets={widgets} />);
  });
  expect(root.root.findAllByType("section")).toHaveLength(2);
  await act(async () => root.unmount());
});

test("following an attachment source reveals its hidden group widget", async () => {
  (globalThis as any).requestAnimationFrame = (callback: any) => {
    callback();
    return 1;
  };
  (globalThis as any).cancelAnimationFrame = () => {};
  (globalThis as any).document = {
    getElementById: () => ({ scrollIntoView() {} }),
  };
  storage.set(
    "meetily:group-layout:focus",
    JSON.stringify([
      { id: "a", columns: 12, hidden: true, collapsed: true },
      { id: "b", columns: 12 },
    ]),
  );
  let root: any;
  await act(async () => {
    root = create(
      <GroupLayout groupId="focus" widgets={widgets} focusId="a" />,
    );
  });
  expect(
    root.root.findAllByProps({ "aria-label": "Alpha layout box" }),
  ).toHaveLength(1);
  expect(
    root.root.findAllByProps({ "aria-label": "Collapse Alpha" }),
  ).toHaveLength(1);
  await act(async () => root.unmount());
});

test("keyboard reordering moves the first widget down past its neighbor",async()=>{let root:any;await act(async()=>{root=create(<GroupLayout groupId="down" widgets={widgets}/>)});await act(async()=>root.root.findAllByType('button').find((n:any)=>n.children.includes('Edit layout')).props.onClick());await act(async()=>root.root.findByProps({'aria-label':'Move Alpha'}).props.onKeyDown({key:'ArrowDown',preventDefault(){}}));expect(root.root.findAllByType('section').map((n:any)=>n.props['aria-label'])).toEqual(['Beta layout box','Alpha layout box']);await act(async()=>root.unmount());});


test("Still open is capped by default and Done is the last toolbar control",async()=>{
 let root:any;
 await act(async()=>{root=create(<GroupLayout groupId="cap" widgets={[{id:"open",title:"Still open",content:<p>Many actions</p>},...widgets]}/>)});
 const section=root.root.findByProps({"aria-label":"Still open layout box"});
 expect(section.findAllByType("div").some((n:any)=>n.props.style?.maxHeight===420)).toBe(true);
 await act(async()=>root.root.findAllByType("button").find((n:any)=>n.children.includes("Edit layout")).props.onClick());
 const done=root.root.findAllByType("button").find((n:any)=>n.children.includes("Done editing layout"));
 expect(done.props.className).toContain("ml-auto");
 const controls=done.parent.children.filter((n:any)=>typeof n!=="string");
 expect(controls[controls.length-1]).toBe(done);
 await act(async()=>done.props.onClick());
 expect(disk.get("meetily:group-layout:cap")).toBeDefined();
 await act(async()=>root.unmount());
});


test("default layouts can preserve existing groups or replace all of them",async()=>{
 const {readGroupLayout,writeGroupLayout,saveDefaultGroupLayout}=await import("../src/lib/group-layout-storage");
 const old=[{id:"a",columns:6}], custom=[{id:"b",columns:4}], next=[{id:"b",columns:12,collapsed:true}];
 await saveDefaultGroupLayout(old,[],false);
 await writeGroupLayout("meetily:group-layout:custom",custom);
 storage.set("meetily:group-layout:legacy",JSON.stringify(custom));
 await saveDefaultGroupLayout(next,["untouched","custom","legacy"],false);
 expect(await readGroupLayout("meetily:group-layout:untouched")).toEqual(old);
 expect(await readGroupLayout("meetily:group-layout:custom")).toEqual(custom);
 expect(await readGroupLayout("meetily:group-layout:legacy")).toEqual(custom);
 expect(await readGroupLayout("meetily:group-layout:new")).toEqual(next);
 await saveDefaultGroupLayout(old,["untouched","custom","legacy"],true);
 expect(await readGroupLayout("meetily:group-layout:custom")).toEqual(old);
 expect(await readGroupLayout("meetily:group-layout:future")).toEqual(old);
});
