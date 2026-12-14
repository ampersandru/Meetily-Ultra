"use client";
import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  GripVertical,
  ChevronDown,
  ChevronUp,
  X,
  MoveDiagonal,
} from "lucide-react";
import { readGroupLayout, writeGroupLayout, saveDefaultGroupLayout } from "@/lib/group-layout-storage";

import { listGroups } from "@/lib/workspace-api";

type Widget = { id: string; title: string; content: ReactNode };
const defaultColumns = (id: string) =>
  ["open", "meetings"].includes(id)
    ? 8
    : ["people", "ask"].includes(id)
      ? 4
      : 12;
type Placement = {
  id: string;
  columns: number;
  height?: number;
  hidden?: boolean;
  collapsed?: boolean;
};
export function GroupLayout({
  groupId,
  widgets,
  focusId,
  focusKey,
}: {
  groupId: string;
  widgets: Widget[];
  focusId?: string;
  focusKey?: string|null;
}) {
  const [measured, setMeasured] = useState<Record<string, number>>({});
  const key = `meetily:group-layout:${groupId}`;
  const [layout, setLayout] = useState<Placement[]>(() =>
    widgets.map((w) => ({ id: w.id, columns: defaultColumns(w.id) })),
  );
  const [ready, setReady] = useState<string|null>(null),
    [edit, setEdit] = useState(false),
    [wide, setWide] = useState(false);
  const [saveError,setSaveError]=useState("");
  const [defaultOptions,setDefaultOptions]=useState(false),[savingDefault,setSavingDefault]=useState(false),[defaultMessage,setDefaultMessage]=useState("");
  const saveDefault=async(applyToExisting:boolean)=>{
    setSavingDefault(true);setDefaultMessage("");
    try {
      const groups=await listGroups();
      await saveDefaultGroupLayout(layout,groups.map(group=>group.id),applyToExisting);
      setSaveError("");
      setDefaultOptions(false);
      setDefaultMessage(applyToExisting?"Default layout saved and applied to all groups.":"Default layout saved for new groups. Existing groups are unchanged.");
    } catch {setSaveError("Could not save the default layout. Please try again.");}
    finally {setSavingDefault(false);}
  };
  const grid = useRef<HTMLDivElement>(null);
  const [dragging,setDragging]=useState<string|null>(null);
  const moving=useRef<{id:string;x:number;y:number;lastTarget?:string}|null>(null);
  const resizing = useRef<{
    id: string;
    x: number;
    y: number;
    columns: number;
    height: number;
  } | null>(null);
  useEffect(() => {
    let cancelled=false;
    setReady(null);
    void (async()=>{try {
      const saved = await readGroupLayout(key);
      if(cancelled)return;
      if (Array.isArray(saved)) {
        const ids = new Set(widgets.map((w) => w.id));
        const seen = new Set<string>();
        const placements = saved
          .filter(
            (p: any) => ids.has(p.id) && !seen.has(p.id) && seen.add(p.id),
          )
          .map((p: any) => ({
            id: p.id,
            columns: Math.max(4, Math.min(12, Number(p.columns) || 12)),
            height:
              typeof p.height === "number"
                ? Math.max(120, Math.min(1400, p.height))
                : undefined,
            hidden: !!p.hidden,
            collapsed: !!p.collapsed,
          }));
        setLayout([
          ...placements,
          ...widgets
            .filter((w) => !seen.has(w.id))
            .map((w) => ({ id: w.id, columns: defaultColumns(w.id) })),
        ]);
      }
    } catch {if(!cancelled)setSaveError("Could not load the saved layout. Changes will not overwrite it.");return;}
    setReady(key);
    })();
    return ()=>{cancelled=true;};
  }, [key]);
  useEffect(() => {
    if(ready!==key)return;
    let cancelled=false;
    void writeGroupLayout(key,layout).then(()=>{if(!cancelled)setSaveError("");}).catch(()=>{if(!cancelled)setSaveError("Could not save the layout. Try Done editing layout again.");});
    return ()=>{cancelled=true;};
  }, [key, ready, layout]);
  useEffect(() => {
    if (!grid.current) return;
    const observer = new ResizeObserver((entries) =>
      setWide(entries[0].contentRect.width >= 640),
    );
    observer.observe(grid.current);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (!grid.current) return;
    const observer = new ResizeObserver((entries) =>
      setMeasured((old) => {
        const next = { ...old };
        let changed = false;
        for (const entry of entries) {
          const id = (entry.target as HTMLElement).dataset.widgetId;
          if (id && Math.abs((old[id] || 0) - entry.contentRect.height) > 1) {
            next[id] = entry.contentRect.height;
            changed = true;
          }
        }
        return changed ? next : old;
      }),
    );
    for (const node of grid.current.children) observer.observe(node);
    return () => observer.disconnect();
  }, [layout.map((p) => `${p.id}:${p.hidden}:${p.collapsed}`).join(",")]);
  useEffect(() => {
    if (!focusId || ready!==key) return;
    setLayout((old) =>
      old.map((p) =>
        p.id === focusId ? { ...p, hidden: false, collapsed: false } : p,
      ),
    );
    const frame = requestAnimationFrame(() =>
      document
        .getElementById(`group-widget-${focusId}`)
        ?.scrollIntoView({ block: "start" }),
    );
    return () => cancelAnimationFrame(frame);
  }, [focusId,focusKey,ready,key]);
  const update = (id: string, patch: Partial<Placement>) =>
    setLayout((old) => old.map((p) => (p.id === id ? { ...p, ...patch } : p)));
  // Native Windows file-drop handling intercepts HTML5 dragging. Pointer capture
  // keeps layout movement in the WebView without disabling file imports. Capture
  // belongs to the stable grid because reordering may reinsert the handle node.
  const moveWidget=(id:string,target:string)=>setLayout(old=>{const from=old.findIndex(p=>p.id===id),to=old.findIndex(p=>p.id===target);if(from<0||to<0||from===to)return old;const next=[...old];const [item]=next.splice(from,1);next.splice(to,0,item);return next;});
  const finishMove=()=>{moving.current=null;setDragging(null);};
  return (
    <div className="mt-5 space-y-3">
      <div className="flex flex-wrap items-center justify-end gap-2 text-xs">
        {edit && (
          <>
            <button disabled={savingDefault} onClick={()=>setDefaultOptions(!defaultOptions)}>Set as default layout</button>
            <button
              onClick={() =>
                setLayout(
                  widgets.map((w) => ({
                    id: w.id,
                    columns: defaultColumns(w.id),
                  })),
                )
              }
            >
              Reset layout
            </button>
            {layout.map((p) => (
              <label key={p.id} className="flex items-center gap-1">
                <input
                  type="checkbox"
                  checked={!p.hidden}
                  onChange={(e) => update(p.id, { hidden: !e.target.checked })}
                />
                {widgets.find((w) => w.id === p.id)?.title}
              </label>
            ))}
          </>
        )}
        <button
          className="ml-auto shrink-0 rounded border border-af-border px-2 py-1"
          disabled={ready!==key}
          onClick={async () => {if(!edit){setEdit(true);return;}try{await writeGroupLayout(key,layout);setSaveError("");setDefaultOptions(false);setEdit(false);}catch{setSaveError("Could not save the layout. Please try again.");}}}
        >
          {edit ? "Done editing layout" : "Edit layout"}
        </button>
      </div>
      {defaultOptions&&<div role="group" aria-label="Apply default group layout" className="flex flex-wrap items-center gap-3 rounded border border-af-border p-3 text-xs">
        <span>Use this layout for:</span>
        <button disabled={savingDefault} onClick={()=>void saveDefault(false)} className="rounded border border-af-border px-2 py-1">New groups only</button>
        <button disabled={savingDefault} onClick={()=>void saveDefault(true)} className="rounded border border-af-border px-2 py-1">All current and new groups</button>
        <button disabled={savingDefault} onClick={()=>setDefaultOptions(false)}>Cancel</button>
      </div>}
      {defaultMessage&&<p role="status" className="text-xs text-af-text-3">{defaultMessage}</p>}
      {saveError&&<p role="alert" className="text-xs text-red-600">{saveError}</p>}
      <div
        ref={grid}
        onPointerMove={event=>{const drag=moving.current;if(!drag||Math.hypot(event.clientX-drag.x,event.clientY-drag.y)<8)return;const target=(document.elementFromPoint(event.clientX,event.clientY)?.closest('[data-widget-id]') as HTMLElement|null)?.dataset.widgetId;if(target&&target!==drag.id&&target!==drag.lastTarget){drag.lastTarget=target;moveWidget(drag.id,target);}}}
        onPointerUp={finishMove}
        onPointerCancel={finishMove}
        className="grid items-start gap-4"
        style={{
          gridTemplateColumns: `repeat(${wide ? 12 : 1},minmax(0,1fr))`,
          gridAutoFlow: "row dense",
          gridAutoRows: wide ? "20px" : "auto",
        }}
      >
        {layout
          .filter((p) => !p.hidden)
          .map((p) => {
            const widget = widgets.find((w) => w.id === p.id);
            if (!widget) return null;
            return (
              <section
                key={p.id}
                id={`group-widget-${p.id}`}
                data-widget-id={p.id}
                aria-label={`${widget.title} layout box`}
                className="relative min-w-0 rounded-xl border border-af-border"
                style={{
                  gridColumn: `span ${wide ? p.columns : 1}`,
                  gridRowEnd: wide
                    ? `span ${Math.max(1, Math.ceil(((measured[p.id] || 200) + 16) / 36))}`
                    : undefined,
                }}
              >
                <header className="flex items-center gap-2 border-b border-af-border px-2 py-1 text-xs">
                  {edit && (
                    <button
                      className="touch-none select-none cursor-grab active:cursor-grabbing"
                      aria-grabbed={dragging===p.id}
                      onPointerDown={event=>{event.preventDefault();grid.current?.setPointerCapture(event.pointerId);moving.current={id:p.id,x:event.clientX,y:event.clientY};setDragging(p.id);}}
                      onKeyDown={event=>{if(!['ArrowUp','ArrowDown'].includes(event.key))return;event.preventDefault();const visible=layout.filter(v=>!v.hidden);const index=visible.findIndex(v=>v.id===p.id);const target=visible[index+(event.key==='ArrowUp'?-1:1)];if(target)moveWidget(p.id,target.id);}}
                      aria-label={`Move ${widget.title}`}
                      title="Drag to move, or use Up/Down arrow keys"
                    >
                      <GripVertical size={14} />
                    </button>
                  )}
                  <span className="mr-auto text-af-text-3">{widget.title}</span>
                  {edit && (
                    <>
                      <label>
                        Width{" "}
                        <select
                          aria-label={`${widget.title} width`}
                          value={p.columns}
                          onChange={(e) =>
                            update(p.id, { columns: Number(e.target.value) })
                          }
                        >
                          {[4, 5, 6, 7, 8, 9, 10, 11, 12].map((n) => (
                            <option key={n} value={n}>
                              {n}/12
                            </option>
                          ))}
                        </select>
                      </label>
                      <button
                        aria-label={`Hide ${widget.title}`}
                        onClick={() => update(p.id, { hidden: true })}
                      >
                        <X size={14} />
                      </button>
                    </>
                  )}
                  <button
                    aria-label={`${p.collapsed ? "Expand" : "Collapse"} ${widget.title}`}
                    onClick={() => update(p.id, { collapsed: !p.collapsed })}
                  >
                    {p.collapsed ? (
                      <ChevronDown size={14} />
                    ) : (
                      <ChevronUp size={14} />
                    )}
                  </button>
                </header>
                {!p.collapsed && (
                  <div
                    className={`min-w-0 overflow-auto [&>*]:min-h-0 ${p.height ? "[&>*]:h-full" : ""}`}
                    style={p.height ? { height: p.height } : p.id==="open" ? {maxHeight:420} : undefined}
                  >
                    {widget.content}
                  </div>
                )}
                {edit && !p.collapsed && (
                  <button
                    className="absolute bottom-0 right-0 cursor-se-resize rounded bg-af-panel p-1 touch-none"
                    aria-label={`Resize ${widget.title}`}
                    onPointerDown={(e) => {
                      e.currentTarget.setPointerCapture(e.pointerId);
                      resizing.current = {
                        id: p.id,
                        x: e.clientX,
                        y: e.clientY,
                        columns: p.columns,
                        height:
                          e.currentTarget.parentElement?.getBoundingClientRect()
                            .height || 200,
                      };
                    }}
                    onPointerMove={(e) => {
                      const start = resizing.current;
                      if (!start || start.id !== p.id) return;
                      const column = (grid.current?.clientWidth || 1) / 12;
                      update(p.id, {
                        columns: wide
                          ? Math.max(
                              4,
                              Math.min(
                                12,
                                Math.round(
                                  start.columns +
                                    (e.clientX - start.x) / column,
                                ),
                              ),
                            )
                          : 12,
                        height: Math.max(
                          120,
                          Math.min(1400, start.height + e.clientY - start.y),
                        ),
                      });
                    }}
                    onPointerUp={() => {
                      resizing.current = null;
                    }}
                    onPointerCancel={() => {
                      resizing.current = null;
                    }}
                  >
                    <MoveDiagonal size={14} />
                  </button>
                )}
              </section>
            );
          })}
      </div>
    </div>
  );
}
