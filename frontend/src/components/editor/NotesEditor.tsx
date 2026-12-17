'use client';

/**
 * The rich-text editor behind meeting notes and the editable AI summary.
 * Themed through the --bn-* variables in globals.css. Content loads once per
 * mount (remount with a new `key` to load different content), and every edit
 * reports both BlockNote JSON (exact) and markdown (for search, export, AI).
 */
import { Component, useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import type { Block, PartialBlock } from '@blocknote/core';
import { GridSuggestionMenuController, SuggestionMenuController, useCreateBlockNote } from '@blocknote/react';
import { BlockNoteView } from '@blocknote/shadcn';
import '@blocknote/shadcn/style.css';
import { cn } from '@/lib/utils';
import { themeInfo, useAppTheme } from '@/lib/app-theme';
import { blocksToMarkdownSafely } from '@/lib/blocknote-markdown';
import { normalizeBlockNoteBlocks } from '@/lib/blocknote-normalize';
import { BlockNoteLayerProvider, blockNoteMenus, useBlockNoteLayer } from '@/components/editor/blocknote-menus';

/** Space between a menu and the line, and between a menu and the window's edge. */
const MENU_GAP = 10;
const MENU_EDGE = 8;
/** A suggestion menu's height when there is room for all of it. */
const MENU_HEIGHT = 360;

/**
 * Opens a suggestion menu below the line when it fits there (or there is more
 * room below than above), otherwise above the line. BlockNote decides this
 * from the menu's measured height, which is only a sliver when it opens (its
 * items load a moment later), so near the bottom of the window the menu stayed
 * below the line, squeezed to nothing. The room on screen decides it here.
 */
const placeAgainstWindow = {
  name: 'placeAgainstWindow',
  fn({
    x,
    rects,
    elements,
  }: {
    x: number;
    rects: { floating: { width: number } };
    elements: { reference: { getBoundingClientRect(): { top: number; bottom: number } }; floating: HTMLElement };
  }) {
    const line = elements.reference.getBoundingClientRect();
    const below = window.innerHeight - line.bottom - MENU_GAP - MENU_EDGE;
    const above = line.top - MENU_GAP - MENU_EDGE;
    const opensBelow = below >= MENU_HEIGHT || below >= above;
    // Above the line the menu hangs from its bottom edge (globals.css), so it
    // stays against the line while its items load or filter.
    elements.floating.dataset.afMenuSide = opensBelow ? 'below' : 'above';
    elements.floating.style.maxHeight = `${Math.max(0, Math.min(MENU_HEIGHT, opensBelow ? below : above))}px`;
    return {
      x: Math.max(MENU_EDGE, Math.min(x, window.innerWidth - rects.floating.width - MENU_EDGE)),
      y: opensBelow ? line.bottom + MENU_GAP : line.top - MENU_GAP,
    };
  },
};

const suggestionMenuPlacement = { strategy: 'fixed' as const, placement: 'bottom-start' as const, middleware: [placeAgainstWindow] };

/**
 * The slash menu ("/" and the + button) and the emoji picker, drawn in the
 * page-level layer so the notes panel cannot clip them. BlockNote's defaults
 * otherwise; its own copies are turned off below.
 */
function EditorSuggestionMenus({ layer }: { layer: HTMLElement | null }) {
  if (!layer) return null;
  return createPortal(
    <>
      <SuggestionMenuController triggerCharacter="/" floatingOptions={suggestionMenuPlacement} />
      <GridSuggestionMenuController triggerCharacter=":" columns={10} minQueryLength={2} floatingOptions={suggestionMenuPlacement} />
    </>,
    layer,
  );
}

export interface NotesContent {
  json: Block[];
  markdown: string;
}

export interface NotesEditorProps {
  initialBlocks?: unknown;
  initialMarkdown?: string | null;
  placeholder?: string;
  editable?: boolean;
  onChange?: (content: NotesContent) => void;
  className?: string;
  /** Called once the initial content is in the editor. */
  onReady?: () => void;
}

function NotesEditorContent({
  initialBlocks,
  initialMarkdown,
  placeholder = 'Write your notes…',
  editable = true,
  onChange,
  className,
  onReady,
}: NotesEditorProps) {
  const [theme] = useAppTheme();
  const dark = themeInfo(theme).dark;
  const menuLayer = useBlockNoteLayer(dark);
  const normalized = useMemo(() => normalizeBlockNoteBlocks(initialBlocks), [initialBlocks]);
  const [recoveryError, setRecoveryError] = useState<string | null>(normalized.error);
  const [autosavePaused, setAutosavePaused] = useState<boolean>(normalized.hadInvalid);
  const autosavePausedRef = useRef(autosavePaused);
  autosavePausedRef.current = autosavePaused;
  const loaded = useRef(false);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  const editor = useCreateBlockNote({
    initialContent: normalized.blocks && normalized.blocks.length > 0 ? (normalized.blocks as PartialBlock[]) : undefined,
    placeholders: { emptyDocument: placeholder, default: "Type '/' for headings, lists, and checklists" },
  });

  // Markdown-only or recovered content is parsed after the editor exists.
  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      if (!(normalized.blocks && normalized.blocks.length > 0) && initialMarkdown?.trim()) {
        try {
          const blocks = await editor.tryParseMarkdownToBlocks(initialMarkdown);
          if (!cancelled && blocks.length > 0) editor.replaceBlocks(editor.document, blocks);
        } catch (error) {
          console.error('Could not read notes as markdown', error);
          if (!cancelled) {
            setRecoveryError('Saved notes could not be parsed cleanly. Autosave is paused to protect the original content.');
            setAutosavePaused(true);
          }
        }
      }
      // Let the replace settle before edits count as changes.
      window.setTimeout(() => {
        if (cancelled) return;
        loaded.current = true;
        onReady?.();
      }, 60);
    };
    void load();
    return () => {
      cancelled = true;
    };
    // Content is loaded once per mount; callers remount to load new content.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editor]);

  // If converting to markdown ever fails, keep the last good markdown rather
  // than saving an empty one next to the (still correct) blocks.
  const lastMarkdown = useRef(initialMarkdown ?? '');
  useEffect(() => {
    return editor.onChange(async () => {
      if (!loaded.current || !onChangeRef.current || autosavePausedRef.current) return;
      const result = await blocksToMarkdownSafely(editor, editor.document, { source: 'notes-editor', fallbackMarkdown: lastMarkdown.current });
      if (result.ok && result.markdown !== undefined) lastMarkdown.current = result.markdown;
      onChangeRef.current?.({ json: editor.document, markdown: result.markdown ?? lastMarkdown.current });
    });
  }, [editor]);

  return (
    <div className={cn('af-notes-editor', className)}>
      {recoveryError && (
        <div role="alert" className="mb-2 flex items-center justify-between gap-2 rounded-lg border border-af-warning/40 bg-af-warning/10 px-3 py-2 text-xs text-af-text">
          <span>{recoveryError}</span>
          {editable && autosavePaused && (
            <button
              type="button"
              className="shrink-0 rounded border border-af-border px-2 py-0.5 text-[11px] hover:bg-af-panel-2"
              onClick={() => {
                setAutosavePaused(false);
                setRecoveryError(null);
              }}
            >
              Resume autosave
            </button>
          )}
        </div>
      )}
      <BlockNoteLayerProvider value={menuLayer}>
        <BlockNoteView
          editor={editor}
          editable={editable}
          theme={dark ? 'dark' : 'light'}
          shadCNComponents={blockNoteMenus}
          slashMenu={false}
          emojiPicker={false}
        >
          <EditorSuggestionMenus layer={menuLayer} />
        </BlockNoteView>
      </BlockNoteLayerProvider>
    </div>
  );
}

// A malformed legacy block must not take down the transcript or overwrite saved notes.
class NotesRecoveryBoundary extends Component<NotesEditorProps, {failed:boolean}> {
  state={failed:false};
  static getDerivedStateFromError(){return {failed:true};}
  render(){return this.state.failed ? <section role="alert" className="p-3 text-sm"><p>Saved notes could not be opened in the editor. The original is kept; autosave is paused.</p><pre className="whitespace-pre-wrap">{this.props.initialMarkdown || 'Reload after repairing the saved note format.'}</pre></section> : <NotesEditorContent {...this.props}/>;}
}
export function NotesEditor(props:NotesEditorProps){return <NotesRecoveryBoundary {...props}/>;}
