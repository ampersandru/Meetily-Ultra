import type { PartialBlock } from '@blocknote/core';

export interface NormalizedBlocksResult {
  blocks: PartialBlock[] | null;
  hadInvalid: boolean;
  hadSerialized: boolean;
  error: string | null;
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function tryParseJsonString(value: string, maxDepth = 2): { ok: true; value: unknown } | { ok: false } {
  let current: unknown = value;
  for (let depth = 0; depth < maxDepth; depth++) {
    if (typeof current !== 'string') return { ok: true, value: current };
    const trimmed = current.trim();
    if (!trimmed) return { ok: false };
    try {
      current = JSON.parse(trimmed);
    } catch {
      return depth > 0 ? { ok: true, value: current } : { ok: false };
    }
  }
  return { ok: true, value: current };
}

function normalizeInlineContent(raw: unknown): { content: unknown; hadInvalid: boolean; hadSerialized: boolean } {
  if (raw === undefined) return { content: undefined, hadInvalid: false, hadSerialized: false };
  if (typeof raw === 'string') return { content: raw, hadInvalid: false, hadSerialized: false };
  if (isPlainObject(raw) && raw.type === 'tableContent' && Array.isArray(raw.rows)) {
    return { content: raw, hadInvalid: false, hadSerialized: false };
  }
  if (!Array.isArray(raw)) return { content: undefined, hadInvalid: true, hadSerialized: false };

  const items: unknown[] = [];
  let hadInvalid = false;
  let hadSerialized = false;

  for (const entry of raw) {
    if (typeof entry === 'string') {
      const trimmed = entry.trim();
      if (trimmed.startsWith('{') || trimmed.startsWith('[')) {
        const parsed = tryParseJsonString(entry);
        if (parsed.ok && isPlainObject(parsed.value) && typeof parsed.value.type === 'string') {
          hadSerialized = true;
          items.push(parsed.value);
          continue;
        }
      }
      items.push(entry);
      continue;
    }
    if (isPlainObject(entry) && typeof entry.type === 'string' && entry.type.trim().length > 0) {
      items.push(entry);
      continue;
    }
    hadInvalid = true;
  }

  return { content: items, hadInvalid, hadSerialized };
}

function normalizeSingleBlock(
  raw: unknown,
  depth = 0,
): { block: PartialBlock | null; hadInvalid: boolean; hadSerialized: boolean } {
  if (depth > 32) return { block: null, hadInvalid: true, hadSerialized: false };

  let candidate: unknown = raw;
  let hadSerialized = false;

  if (typeof candidate === 'string') {
    const trimmed = candidate.trim();
    if (!trimmed) return { block: null, hadInvalid: true, hadSerialized: false };
    const parsed = tryParseJsonString(candidate);
    if (parsed.ok && isPlainObject(parsed.value)) {
      candidate = parsed.value;
      hadSerialized = true;
    } else if (trimmed.startsWith('{') || trimmed.startsWith('[')) {
      return { block: null, hadInvalid: true, hadSerialized: false };
    } else {
      return {
        block: {
          type: 'paragraph',
          content: [{ type: 'text', text: candidate, styles: {} }],
        } as PartialBlock,
        hadInvalid: false,
        hadSerialized: true,
      };
    }
  }

  if (!isPlainObject(candidate)) {
    return { block: null, hadInvalid: true, hadSerialized: false };
  }

  if (typeof candidate.type !== 'string' || candidate.type.trim().length === 0) {
    return { block: null, hadInvalid: true, hadSerialized: false };
  }

  const block: Record<string, unknown> = { type: candidate.type };
  let hadInvalid = false;

  if (typeof candidate.id === 'string' && candidate.id.length > 0) {
    block.id = candidate.id;
  }

  if (candidate.props !== undefined) {
    if (isPlainObject(candidate.props)) {
      block.props = candidate.props;
    } else {
      hadInvalid = true;
    }
  }

  if (candidate.content !== undefined) {
    const inline = normalizeInlineContent(candidate.content);
    if (inline.hadInvalid) hadInvalid = true;
    if (inline.hadSerialized) hadSerialized = true;
    if (inline.content !== undefined) block.content = inline.content;
  }

  if (candidate.children !== undefined) {
    if (Array.isArray(candidate.children)) {
      const children: PartialBlock[] = [];
      for (const child of candidate.children) {
        const normalizedChild = normalizeSingleBlock(child, depth + 1);
        if (normalizedChild.hadInvalid) hadInvalid = true;
        if (normalizedChild.hadSerialized) hadSerialized = true;
        if (normalizedChild.block) children.push(normalizedChild.block);
      }
      block.children = children;
    } else {
      hadInvalid = true;
    }
  }

  return { block: block as PartialBlock, hadInvalid, hadSerialized };
}

export function normalizeBlockNoteBlocks(raw: unknown): NormalizedBlocksResult {
  if (raw === null || raw === undefined) {
    return { blocks: null, hadInvalid: false, hadSerialized: false, error: null };
  }

  let input: unknown = raw;
  let hadSerialized = false;

  if (typeof input === 'string') {
    if (!input.trim()) {
      return { blocks: null, hadInvalid: false, hadSerialized: false, error: null };
    }
    const parsed = tryParseJsonString(input);
    if (!parsed.ok) {
      return {
        blocks: null,
        hadInvalid: true,
        hadSerialized: false,
        error: 'Saved note blocks were malformed and could not be loaded. Autosave is paused to protect the original notes.',
      };
    }
    input = parsed.value;
    hadSerialized = true;
  }

  if (isPlainObject(input)) {
    const single = normalizeSingleBlock(input);
    if (single.block) {
      return {
        blocks: [single.block],
        hadInvalid: single.hadInvalid,
        hadSerialized: hadSerialized || single.hadSerialized,
        error: single.hadInvalid
          ? 'Some saved note data was malformed and skipped. Autosave is paused to protect the original notes.'
          : null,
      };
    }
    return {
      blocks: null,
      hadInvalid: true,
      hadSerialized,
      error: 'Saved note blocks were malformed and could not be loaded. Autosave is paused to protect the original notes.',
    };
  }

  if (!Array.isArray(input)) {
    return {
      blocks: null,
      hadInvalid: true,
      hadSerialized,
      error: 'Saved note blocks were malformed and could not be loaded. Autosave is paused to protect the original notes.',
    };
  }

  if (input.length === 0) {
    return { blocks: null, hadInvalid: false, hadSerialized, error: null };
  }

  const blocks: PartialBlock[] = [];
  let hadInvalid = false;

  for (const item of input) {
    const normalized = normalizeSingleBlock(item);
    if (normalized.hadInvalid) hadInvalid = true;
    if (normalized.hadSerialized) hadSerialized = true;
    if (normalized.block) blocks.push(normalized.block);
  }

  if (blocks.length === 0) {
    return {
      blocks: null,
      hadInvalid: true,
      hadSerialized,
      error: 'Saved note blocks were malformed and could not be loaded. Autosave is paused to protect the original notes.',
    };
  }

  return {
    blocks,
    hadInvalid,
    hadSerialized,
    error: hadInvalid
      ? 'Some saved note blocks were malformed and skipped. Autosave is paused to protect the original notes.'
      : null,
  };
}
