"use client";
import { useRef, useState, useEffect, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Bookmark } from "lucide-react";
import { toast } from "sonner";
import { projectionOffsets, type Annotation } from "@/lib/transcript-editor";
export interface AnnotationSource { key:string; id:string; text:string; base:number; provisional?:boolean }
export function InlineTranscriptTools({
  id,
  inline=false,
  showBookmark=true,
  bookmarkText="",
  sources,
  text,
  base = 0,
  bookmarked=false,
  onAnnotate,
  children,
}: {
  id: string;
  inline?:boolean;
  showBookmark?:boolean;
  bookmarkText?:string;
  sources?:AnnotationSource[];
  text: string;
  base?: number;
  bookmarked?:boolean;
  onAnnotate?: (mark: Annotation) => Promise<void>;
  children: ReactNode;
}) {
  const root = useRef<HTMLElement|null>(null),
    [selection, setSelection] = useState<{
      targets: Array<{id:string;quote:string;start:number;end:number}>;
      x: number;
      y: number;
    } | null>(null),
    [color, setColor] = useState<Annotation["color"]>("yellow"),
    [busy, setBusy] = useState(false);
  useEffect(() => {
    const clear = (event: Event) => {
      if (event.type === "keydown" && (event as KeyboardEvent).key !== "Escape")
        return;
      if(event.type==='keydown'){setSelection(null);return;}
      if ((event.target as Element)?.closest?.("[data-highlight-popup]")) return;
      if (
        event.type === "keydown" ||
        !root.current?.contains(event.target as Node)
      )
        setSelection(null);
    };
    window.addEventListener("pointerdown", clear);
    window.addEventListener("keydown", clear);
    return () => {
      window.removeEventListener("pointerdown", clear);
      window.removeEventListener("keydown", clear);
    };
  }, []);
  const save = async (kind: Annotation["kind"]) => {
    if (!onAnnotate) return;
    setBusy(true);
    try {
      const targets=kind==='highlight'?selection?.targets??[]:[{id,quote:bookmarkText,start:0,end:0}];
      // A display row may span several persisted fragments. Save one exact
      // range per source; never attach a cross-source offset to the first row.
      for(const target of targets)await onAnnotate({
        id:crypto.randomUUID(),transcriptId:target.id,kind,
        remove:kind==='bookmark'&&bookmarked,quote:target.quote,label:'',color,
        startOffset:kind==='highlight'?target.start:null,
        endOffset:kind==='highlight'?target.end:null,
      });
      setSelection(null);
      window.getSelection()?.removeAllRanges();
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };
  const Root=inline?"span":"div";
  return (
    <Root
      ref={(element:HTMLDivElement|HTMLSpanElement|null)=>{root.current=element;}}
      className={inline?"relative inline":"relative pr-7"}
      onPointerUp={(event) => {
        if ((event.target as Element).closest("[data-highlight-popup]")) return;
        if (!onAnnotate) return;
        const selected = window.getSelection();
        if (!selected || selected.isCollapsed || selected.rangeCount !== 1) {
          setSelection(null);
          return;
        }
        const range = selected.getRangeAt(0);
        if(!root.current?.contains(range.startContainer)||!root.current.contains(range.endContainer)){
          toast.info('Select text within one displayed transcript row');return;
        }
        const targets:Array<{id:string;quote:string;start:number;end:number}>=[];
        const bodies=Array.from(root.current?.querySelectorAll<HTMLElement>('[data-annotation-text]')??[]);
        for(const body of bodies){
          if(!range.intersectsNode(body))continue;
          const source=sources?.find(s=>s.key===body.dataset.annotationPart)??(!sources?{id,text,base}:undefined);
          if(!source)continue;
          const clipped=range.cloneRange();
          if(range.comparePoint(body,0)===-1)clipped.setStart(body,0);
          if(range.comparePoint(body,body.childNodes.length)===1)clipped.setEnd(body,body.childNodes.length);
          if(!clipped.toString().length)continue;
          if('provisional' in source&&source.provisional){toast.info('Wait for the selected speech to finalize');return;}
          const prefix=range.cloneRange();prefix.selectNodeContents(body);prefix.setEnd(clipped.startContainer,clipped.startOffset);
          const start=prefix.toString().length,end=start+clipped.toString().length;
          const map=projectionOffsets(body.textContent??'',source.text);
          if(!map||map[start]===undefined||map[end-1]===undefined){toast.info('This selection cannot be mapped safely to the original transcript');return;}
          targets.push({id:source.id,quote:source.text.slice(map[start],map[end-1]+1),start:source.base+map[start],end:source.base+map[end-1]+1});
        }
        if(!targets.length){setSelection(null);return;}
        const rect = range.getBoundingClientRect();
        setSelection({
          targets,
          x: Math.max(8, Math.min(rect.left, window.innerWidth - 260)),
          y: Math.max(8, rect.top - 48),
        });
      }}
    >
      {children}
      {onAnnotate && showBookmark && (
        <button
          type="button"
          aria-label={bookmarked?"Remove bookmark":"Bookmark segment"}
          title={bookmarked?'Remove bookmark':'Bookmark this segment'}
          className={inline?"mx-0.5 inline-flex align-middle rounded text-af-text-4 hover:bg-af-hover hover:text-af-accent":"absolute right-1 top-1 rounded p-1 text-af-text-4 hover:bg-af-hover hover:text-af-accent"}
          disabled={busy}
          onClick={() => void save("bookmark")}
        >
          <Bookmark size={14} fill={bookmarked?'currentColor':'none'} />
        </button>
      )}
      {selection &&
        createPortal(
          <div
            data-highlight-popup
            role="dialog"
            aria-label="Highlight selected text"
            className="fixed z-[100] flex items-center gap-2 rounded-lg border border-af-border bg-af-panel p-2 shadow-xl"
            style={{ left: selection.x, top: selection.y }}
            onPointerDown={(e) => e.stopPropagation()}
          >
            <select
              aria-label="Highlight color"
              value={color}
              onChange={(e) => setColor(e.target.value as Annotation["color"])}
            >
              <option value="yellow">Yellow</option>
              <option value="green">Green</option>
              <option value="pink">Pink</option>
            </select>
            <button
              className="text-xs text-af-accent"
              disabled={busy}
              onClick={() => void save("highlight")}
            >
              Highlight
            </button>
            <button
              aria-label="Cancel highlight"
              onClick={() => setSelection(null)}
            >
              ×
            </button>
          </div>,
          document.body,
        )}
    </Root>
  );
}
