import { describe, expect, test } from 'bun:test';
import { computeGroupPresence } from '../../src/lib/group-presence';
import type { ServerMeeting } from '../../src/lib/server-api';

function meeting(id: string, title: string, createdAt: string, participants: any[], personSpeakers: any[] = []): ServerMeeting {
  return {
    id,
    title,
    created_at: createdAt,
    duration_seconds: 60,
    revision: 1,
    group_id: 'g1',
    status: 'ready',
    assets: [],
    content: { transcripts: [], notes: null, summary: null, metadata: { person_speakers: personSpeakers } },
    overview: { participants },
  } as unknown as ServerMeeting;
}

describe('computeGroupPresence', () => {
  const contacts = [
    { id: 'c-alice', displayName: 'Alice Chen' },
    { id: 'c-bob', displayName: 'Bob Patel' },
  ];

  test('counts each known contact once per meeting and matches frequent/rare thresholds across full group set', () => {
    const meetings = [
      meeting('m1', 'Kickoff', '2026-09-01', [{ speaker: 'Alice Chen' }, { speaker: 'Alice Chen' }, { speaker: 'Unknown Guest' }]),
      meeting('m2', 'Sync 2', '2026-09-02', [{ speaker: 'Speaker 1' }], [{ personId: 'c-alice', speakerLabel: 'Speaker 1' }]),
      meeting('m3', 'Sync 3', '2026-09-03', [{ speaker: 'Alice Chen', personId: 'c-alice' }, { speaker: 'Bob Patel' }]),
      meeting('m4', 'Sync 4', '2026-09-04', [{ speaker: 'Other Account Person' }]),
    ];

    const full = computeGroupPresence(meetings, contacts);
    expect(full.frequent).toEqual([{ personId: 'c-alice', displayName: 'Alice Chen', meetingCount: 3 }]);
    expect(full.rare).toEqual([{ personId: 'c-bob', displayName: 'Bob Patel', meetingCount: 1 }]);
    expect(full.meetings.find((m) => m.meetingId === 'm1')?.present).toEqual(['Alice Chen']);
    expect(full.meetings.find((m) => m.meetingId === 'm3')?.present).toEqual(['Alice Chen', 'Bob Patel']);
    expect(full.meetings.find((m) => m.meetingId === 'm4')?.present).toEqual([]);

    // Query filtering filters meetings but preserves full-group frequent/rare stats.
    const filtered = computeGroupPresence(meetings, contacts, 'bob');
    expect(filtered.meetings.map((m) => m.meetingId)).toEqual(['m3']);
    expect(filtered.frequent).toEqual(full.frequent);
    expect(filtered.rare).toEqual(full.rare);
  });
});
