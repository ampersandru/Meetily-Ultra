import { describe, expect, test } from 'bun:test';
import { normalizeBlockNoteBlocks } from '../../src/lib/blocknote-normalize';

describe('normalizeBlockNoteBlocks', () => {
  test('normalizes array of JSON-stringified BlockNote paragraphs and preserves ids/props/text', () => {
    const raw = [
      JSON.stringify({
        id: 'b-1',
        type: 'paragraph',
        props: { textAlignment: 'left' },
        content: [{ type: 'text', text: 'First line', styles: {} }],
      }),
      JSON.stringify({
        id: 'b-2',
        type: 'heading',
        props: { level: 2 },
        content: [{ type: 'text', text: 'Decisions', styles: { bold: true } }],
      }),
    ];

    const result = normalizeBlockNoteBlocks(raw);
    expect(result.hadInvalid).toBe(false);
    expect(result.hadSerialized).toBe(true);
    expect(result.error).toBeNull();
    expect(result.blocks).toHaveLength(2);
    expect(result.blocks?.[0]).toEqual({
      id: 'b-1',
      type: 'paragraph',
      props: { textAlignment: 'left' },
      content: [{ type: 'text', text: 'First line', styles: {} }],
    });
    expect(result.blocks?.[1]?.id).toBe('b-2');
  });

  test('handles top-level serialized JSON string and nested children recursively', () => {
    const nested = JSON.stringify([
      {
        id: 'parent-1',
        type: 'bulletListItem',
        content: [{ type: 'text', text: 'Parent', styles: {} }],
        children: [
          JSON.stringify({
            id: 'child-1',
            type: 'bulletListItem',
            content: [{ type: 'text', text: 'Child', styles: {} }],
          }),
          '{broken-child',
        ],
      },
    ]);

    const result = normalizeBlockNoteBlocks(nested);
    expect(result.hadSerialized).toBe(true);
    expect(result.hadInvalid).toBe(true);
    expect(result.error).toBeTruthy();
    expect(result.blocks).toHaveLength(1);
    expect(result.blocks?.[0]?.children).toHaveLength(1);
    expect((result.blocks?.[0]?.children?.[0] as { id?: string })?.id).toBe('child-1');
  });

  test('handles mixed legacy plain strings and invalid entries without crashing', () => {
    const raw = [
      'Legacy plain text note',
      '{malformed json',
      null,
      { type: 'paragraph', content: [{ type: 'text', text: 'Valid object', styles: {} }] },
    ];

    const result = normalizeBlockNoteBlocks(raw);
    expect(result.hadInvalid).toBe(true);
    expect(result.error).toContain('Autosave is paused');
    expect(result.blocks).toHaveLength(2);
    expect(result.blocks?.[0]?.type).toBe('paragraph');
    expect(result.blocks?.[1]?.type).toBe('paragraph');
  });

  test('returns null blocks and visible recovery error when all blocks are malformed', () => {
    const result = normalizeBlockNoteBlocks(['{broken', 123, {}, null]);
    expect(result.blocks).toBeNull();
    expect(result.hadInvalid).toBe(true);
    expect(result.error).toContain('Autosave is paused');
  });

  test('returns clean null for empty or absent input', () => {
    expect(normalizeBlockNoteBlocks(null)).toEqual({ blocks: null, hadInvalid: false, hadSerialized: false, error: null });
    expect(normalizeBlockNoteBlocks([])).toEqual({ blocks: null, hadInvalid: false, hadSerialized: false, error: null });
  });
});
