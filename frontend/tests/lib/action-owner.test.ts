import { describe, expect, test } from 'bun:test';
import { resolveActionOwner, syncServerActionItems, safeGeneratedOwner } from '../../src/lib/action-owner';

describe('action owner policy', () => {
  const contacts = [
    { id: 'c-priya', displayName: 'Priya Shah' },
    { id: 'c-alex', displayName: 'Alex Rivera' },
  ];
  const links = [
    { personId: 'c-priya', speakerLabel: 'Priya' },
    {personId:'c-alex',speakerLabel:'Alex Rivera'},
  ];

  test('resolves explicit meeting speaker links and exact unique contact names', () => {
    expect(resolveActionOwner('Priya', null, links, contacts)).toEqual({
      personId: 'c-priya',
      personName: 'Priya Shah',
    });
    expect(resolveActionOwner('Alex Rivera', null, links, contacts)).toEqual({
      personId: 'c-alex',
      personName: 'Alex Rivera',
    });
  });

  test('leaves summary headings and non-person labels unassigned', () => {
    for (const heading of ['Key Decisions', 'Next Steps', 'You', 'Guest', 'Speaker 1', 'Follow Up']) {
      expect(resolveActionOwner(heading, null, links, contacts)).toEqual({
        personId: null,
        personName: null,
      });
    }
  });

  test('validates explicit contact IDs against known contacts', () => {
    expect(resolveActionOwner('Custom', 'c-alex', links, contacts)).toEqual({
      personId: 'c-alex',
      personName: 'Alex Rivera',
    });
    expect(resolveActionOwner('Custom', 'c-unknown', links, contacts)).toEqual({
      personId: null,
      personName: null,
    });
  });

  test('syncServerActionItems preserves user/edited/done items and does not assign headings', () => {
    const existing = [
      {
        id: 'a-done',
        text: 'Send contract',
        ownerLabel: 'Priya',
        personId: 'c-priya',
        source: 'ai',
        edited: false,
        done: true,
        position: 0,
      },
      {
        id: 'a-stale',
        text: 'Old AI item',
        ownerLabel: 'Key Decisions',
        personId: 'c-bogus',
        source: 'ai',
        edited: false,
        done: false,
        position: 1,
      },
    ];
    const synced = syncServerActionItems(
      existing,
      [
        { text: 'Send contract', ownerLabel: 'Priya' },
        { text: 'Review budget', ownerLabel: 'Key Decisions' },
        { text: 'Share notes', ownerLabel: 'Alex Rivera' },
      ],
      links,
      contacts,
      '2026-09-01T00:00:00Z',
    );
    expect(synced.map((a) => a.text)).toEqual(['Send contract', 'Review budget', 'Share notes']);
    expect(synced[0].done).toBe(true);
    expect(synced[1].ownerLabel).toBeNull();
    expect(synced[1].unresolvedOwnerLabel).toBe('Key Decisions');
    expect(synced[1].personId).toBeNull();
    expect(synced[2].personId).toBe('c-alex');
  });
});

test('historical AI headings are unassigned without deleting their review label or manual changes',()=>{
 const draft={source:'ai',ownerLabel:'Process Review',personId:'heading',text:'Review process',done:false,edited:false};
 expect(safeGeneratedOwner(draft,[])).toMatchObject({personId:null,ownerLabel:null,unresolvedOwnerLabel:'Process Review',text:'Review process'});
 expect(safeGeneratedOwner({...draft,edited:true},[]).personId).toBe('heading');
 expect(safeGeneratedOwner({...draft,personId:'real'},[{personId:'real',speakerLabel:'Alex'}]).personId).toBe('real');
});
