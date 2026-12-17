import { splitSpeakerLabel } from '@/utils/speakerUtils';
import { isPersonName, normalizePersonName, type KnownContact } from './action-owner';
import type { GroupMeetingRow, GroupMember } from './workspace-api';
import type { ServerMeeting } from './server-api';

/**
 * Computes known account contact attendance for a server-backed group using
 * lightweight overview participants, saved person_speakers links, and exact
 * unique normalized contact names. Counts each contact at most once per
 * meeting and computes frequent/rare stats over the full group set regardless
 * of any search query filter.
 */
export function computeGroupPresence(
  groupMeetings: ServerMeeting[],
  contacts: KnownContact[],
  query?: string | null,
): { frequent: GroupMember[]; rare: GroupMember[]; meetings: GroupMeetingRow[] } {
  const byId = new Map<string, KnownContact>(contacts.map((c) => [c.id, c]));
  const byName = new Map<string, KnownContact[]>();
  for (const contact of contacts) {
    const key = normalizePersonName(contact.displayName);
    if (!key) continue;
    const list = byName.get(key) ?? [];
    list.push(contact);
    byName.set(key, list);
  }

  const sorted = [...groupMeetings].sort((a, b) => b.created_at.localeCompare(a.created_at));
  const attendance = new Map<string, { displayName: string; meetingCount: number }>();
  const allRows: GroupMeetingRow[] = [];

  for (const m of sorted) {
    const presentById = new Map<string, string>();
    const addContact = (contact: KnownContact | undefined) => {
      if (contact && !presentById.has(contact.id)) {
        presentById.set(contact.id, contact.displayName);
      }
    };

    const meta =
      m.content?.metadata && typeof m.content.metadata === 'object'
        ? (m.content.metadata as Record<string, any>)
        : {};
    const links = Array.isArray(meta.person_speakers) ? meta.person_speakers : [];
    for (const link of links) {
      const pid = String(link?.personId ?? link?.person_id ?? '').trim();
      if (pid) addContact(byId.get(pid));
    }

    const participants: Array<Record<string,any>> = Array.isArray(m.overview?.participants)
      ? m.overview.participants
      : Array.isArray(m.content?.transcripts)
        ? m.content.transcripts
        : [];
    for (const row of participants) {
      const pid = String(row?.personId ?? row?.person_id ?? '').trim();
      if (pid && byId.has(pid)) {
        addContact(byId.get(pid));
        continue;
      }
      const speaker = String(row?.speaker ?? '').trim();
      if (!speaker) continue;
      for (const label of splitSpeakerLabel(speaker)) {
        if (!isPersonName(label)) continue;
        const matches = byName.get(normalizePersonName(label));
        if (matches && matches.length === 1) {
          addContact(matches[0]);
        }
      }
    }

    for (const [personId, displayName] of presentById) {
      const entry = attendance.get(personId) ?? { displayName, meetingCount: 0 };
      entry.meetingCount += 1;
      attendance.set(personId, entry);
    }

    allRows.push({
      meetingId: m.id,
      title: m.title,
      createdAt: m.created_at,
      durationSeconds: m.duration_seconds,
      present: [...presentById.values()].sort((a, b) => a.localeCompare(b)),
    });
  }

  const meetingTotal = sorted.length;
  const members: GroupMember[] = [...attendance.entries()]
    .map(([personId, { displayName, meetingCount }]) => ({ personId, displayName, meetingCount }))
    .sort((a, b) => b.meetingCount - a.meetingCount || a.displayName.localeCompare(b.displayName));

  const rare: GroupMember[] = [];
  const frequent: GroupMember[] = [];
  for (const member of members) {
    const isRare =
      meetingTotal <= 3
        ? member.meetingCount * 2 < Math.max(meetingTotal, 1)
        : member.meetingCount <= 2;
    if (isRare) rare.push(member);
    else frequent.push(member);
  }

  const needle = (query ?? '').trim().toLowerCase();
  const meetings = needle
    ? allRows.filter(
        (row) =>
          row.title.toLowerCase().includes(needle) ||
          row.present.some((name) => name.toLowerCase().includes(needle)),
      )
    : allRows;

  return { frequent, rare, meetings };
}
