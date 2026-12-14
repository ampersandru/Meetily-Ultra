import React from "react";
import { act, create } from "react-test-renderer";
import { test, expect, mock } from "bun:test";
const calls: any[] = [];
const navigations:string[]=[];
const events = new EventTarget();
(globalThis as any).window = {
  addEventListener: events.addEventListener.bind(events),
  removeEventListener: events.removeEventListener.bind(events),
  setTimeout,
  clearTimeout,
};
mock.module("next/navigation", () => ({
  useRouter: () => ({ push: (url:string) => navigations.push(url) }),
  usePathname: () => "/",
}));
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    if (name === "get_embedding_settings")
      return { defaultSearchMode: "hybrid" };
    return [
      {kind:"video",id:"frame",meetingId:"m",title:"Video",snippet:"Frame",audioStartTime:12.34},
      {
        kind: "image",
        id: "pic",
        meetingId: "m",
        title: "Budget",
        snippet: "Screenshot",
        audioStartTime: 12.5,
      },
    ];
  },
}));
mock.module("@/components/SearchVideoPreview",()=>({SearchVideoPreview:({frameId}:any)=><span data-frame-id={frameId}/>}));
mock.module("@/components/SearchImagePreview", () => ({
  SearchImagePreview: ({ imageId }: any) => <span data-image-id={imageId} />,
}));
mock.module("@/components/Sidebar/SidebarProvider", () => ({
  useSidebar: () => ({ meetings: [] }),
}));
mock.module("@/contexts/RecordingStateContext", () => ({
  useRecordingState: () => ({ isRecording: false, isPaused: false }),
}));
mock.module("@/contexts/ImportDialogContext", () => ({
  useImportDialog: () => ({ openImportDialog: () => {} }),
}));
mock.module("@/contexts/WorkspaceContext", () => ({
  useWorkspace: () => ({ groups: [] }),
}));
mock.module("@/lib/app-theme", () => ({
  THEMES: [],
  useAppTheme: () => ["vanilla", () => {}],
}));
mock.module("@/lib/recording-launch", () => ({
  launchRecording: () => {},
  requestRecordingStop: () => {},
}));
mock.module("@/components/groups/GroupEditor", () => ({
  openGroupEditor: () => {},
}));
mock.module("@/components/ui/command", () => ({
  CommandDialog: ({ open, children }: any) =>
    open ? <div>{children}</div> : null,
  CommandGroup: ({ children }: any) => <div>{children}</div>,
  CommandInput: ({ value, onValueChange }: any) => (
    <input
      aria-label="Query"
      value={value}
      onChange={(e) => onValueChange(e.target.value)}
    />
  ),
  CommandItem: ({ children, value, onSelect }: any) => (
    <div data-value={value} onClick={onSelect}>
      {children}
    </div>
  ),
  CommandList: ({ children }: any) => <div>{children}</div>,
  CommandShortcut: ({ children }: any) => <span>{children}</span>,
}));
const { default: GlobalSearchDialog } = await import(
  "../src/components/GlobalSearchDialog"
);
test("all sources start selected, vector image hits render independently, and filters reach native search", async () => {
  let root: any;
  await act(async () => {
    root = create(<GlobalSearchDialog />);
  });
  await act(async () => {
    events.dispatchEvent(new Event("open-global-search"));
  });
  const boxes = () =>
    root.root
      .findAllByType("input")
      .filter((n: any) => n.props.type === "checkbox");
  expect(boxes()).toHaveLength(12);
  expect(boxes().map((n:any)=>n.parent.children.join(" ")).join(" ")).toContain("Bookmarks");
  expect(boxes().every((n: any) => n.props.checked)).toBe(true);
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Query" })
      .props.onChange({ target: { value: "budget" } }),
  );
  await act(async () => {
    await new Promise((r) => setTimeout(r, 280));
  });
  expect(root.root.findAllByProps({ "data-image-id": "pic" })).toHaveLength(1);
  expect(root.root.findAllByProps({"data-frame-id":"frame"})).toHaveLength(1);
  await act(async()=>root.root.findByProps({'data-value':'video-frame'}).props.onClick());
  await act(async()=>{await new Promise(r=>setTimeout(r,150));});
  expect(navigations.at(-1)).toContain('ts=12.34');expect(navigations.at(-1)).toContain('play=1');
  await act(async()=>{events.dispatchEvent(new Event('open-global-search'));});
  await act(async()=>root.root.findByProps({'aria-label':'Query'}).props.onChange({target:{value:'budget'}}));
  await act(async () =>
    boxes()[7].props.onChange({ target: { checked: false } }),
  );
  await act(async () => {
    await new Promise((r) => setTimeout(r, 280));
  });
  expect(
    calls.filter(([name]) => name === "api_global_search").at(-1)[1]
      .sourceKinds,
  ).not.toContain("image");
  expect(root.root.findAllByProps({ "data-image-id": "pic" })).toHaveLength(0);
  await act(async()=>root.root.findByProps({"aria-label":"Select no search types"}).props.onClick());
  expect(boxes().every((n:any)=>!n.props.checked)).toBe(true);
  await act(async()=>{await new Promise(r=>setTimeout(r,280));});
  expect(calls.filter(([name])=>name==="api_global_search").at(-1)[1].sourceKinds).toEqual([]);
  expect(root.root.findAllByProps({"data-frame-id":"frame"})).toHaveLength(0);
  await act(async()=>root.root.findByProps({"aria-label":"Select all search types"}).props.onClick());
  expect(boxes().every((n:any)=>n.props.checked)).toBe(true);
  await act(async()=>{await new Promise(r=>setTimeout(r,280));});
  expect(calls.filter(([name])=>name==="api_global_search").at(-1)[1].sourceKinds).toHaveLength(12);
  await act(async () => root.unmount());
});
