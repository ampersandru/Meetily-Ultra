/**
 * Stable desktop action owner resolution policy for server-backed meetings.
 * Mirrors database/repositories/action_item.rs::resolve_owner:
 * - Only explicitly linked meeting speaker/contact exact names or known contact IDs.
 * - Never creates contacts from AI headings or unresolved labels.
 * - Unresolved owner labels stay as plain ownerLabel with personId = null.
 */

export interface KnownContact {
  id: string;
  displayName: string;
}

export interface MeetingSpeakerLink {
  personId?: string;
  person_id?: string;
  speakerLabel?: string;
  speaker_label?: string;
}

export function normalizePersonName(value: string): string {
  return value.trim().toLowerCase().replace(/\s+/g, ' ');
}

const NON_PERSON_RE = /^(?:you|me|guest|unknown|unassigned|tbd|n\/a|none|all|team|everyone|speaker\s*\d*)$/i;

export function isPersonName(value: string): boolean {
  const trimmed = value.trim();
  if (!trimmed || trimmed.length > 120) return false;
  return !NON_PERSON_RE.test(trimmed);
}

export function resolveActionOwner(
  ownerLabel: string | null | undefined,
  explicitPersonId: string | null | undefined,
  meetingSpeakerLinks: MeetingSpeakerLink[],
  contacts: KnownContact[],
): { personId: string | null; personName: string | null } {
  const byId = new Map(contacts.map((c) => [c.id, c]));
  const cleanId = typeof explicitPersonId === 'string' ? explicitPersonId.trim() : '';
  if (cleanId) {
    const match = byId.get(cleanId);
    return match ? { personId: match.id, personName: match.displayName } : { personId: null, personName: null };
  }
  const rawLabel = typeof ownerLabel === 'string' ? ownerLabel.trim() : '';
  if (!rawLabel || !isPersonName(rawLabel)) {
    return { personId: null, personName: null };
  }
  const normalized = normalizePersonName(rawLabel);
  for (const link of meetingSpeakerLinks) {
    const linkLabel = (link.speakerLabel ?? link.speaker_label ?? '').trim();
    const linkPid = (link.personId ?? link.person_id ?? '').trim();
    if (linkLabel && linkPid && normalizePersonName(linkLabel) === normalized) {
      const contact = byId.get(linkPid);
      if (contact) {
        return { personId: contact.id, personName: contact.displayName };
      }
    }
  }
  const exact = contacts.filter((c) => normalizePersonName(c.displayName) === normalized);
  if (exact.length === 1) {
    return { personId: exact[0].id, personName: exact[0].displayName };
  }
  return { personId: null, personName: null };
}

export function syncServerActionItems(
  existing: Array<Record<string, any>>,
  drafts: Array<Record<string, any>>,
  meetingSpeakerLinks: MeetingSpeakerLink[],
  contacts: KnownContact[],
  nowIso: string,
): Array<Record<string, any>> {
  const kept = existing.filter((a) => a.source !== 'ai' || a.edited || a.done);
  const seen = new Set(kept.map((a) => normalizePersonName(String(a.text ?? ''))));
  let position = kept.reduce((max, a) => Math.max(max, Number(a.position ?? -1)), -1) + 1;
  const added: Array<Record<string, any>> = [];

  for (const draft of drafts) {
    const text = String(draft.text ?? '').trim();
    const key = normalizePersonName(text);
    if (!text || seen.has(key)) continue;
    seen.add(key);
    const ownerLabel = typeof draft.ownerLabel === 'string' && draft.ownerLabel.trim() ? draft.ownerLabel.trim() : null;
    // Generated headings are not assignments. Resolve first against explicit
    // meeting speaker links, then exact unique known account contacts.
    const resolved = resolveActionOwner(ownerLabel, null, meetingSpeakerLinks, contacts);
    added.push({
      ...draft,
      id: crypto.randomUUID(),
      text,
      ownerLabel: resolved.personId || /^(you|me)$/i.test(ownerLabel??'') ? ownerLabel : null,
      unresolvedOwnerLabel:resolved.personId?null:ownerLabel,
      personId: resolved.personId,
      personName: resolved.personName,
      dueText: typeof draft.dueText === 'string' && draft.dueText.trim() ? draft.dueText.trim() : null,
      source: 'ai',
      edited: false,
      done: false,
      position: position++,
      createdAt: nowIso,
      updatedAt: nowIso,
    });
  }

  return [...kept, ...added];
}

/** Read-time compatibility repair; the saved draft remains available for review. */
export function safeGeneratedOwner(a:Record<string,any>,links:MeetingSpeakerLink[],contacts?:KnownContact[]){
 if(a.source!=='ai'||a.edited||a.done)return a;
 if(!Array.isArray(links))links=[];
 const id=a.personId??a.person_id;
 const label=a.ownerLabel??a.owner_label;
 const knownContacts=Array.isArray(contacts)?contacts:[];
 const knownById=id?knownContacts.some(c=>c.id===id):false;
 const knownByName=!id&&typeof label==='string'&&isPersonName(label)&&knownContacts.filter(c=>normalizePersonName(c.displayName)===normalizePersonName(label)).length===1;
 const linked=id?links.some(l=>(l.personId??l.person_id)===id):links.some(l=>normalizePersonName(l.speakerLabel??l.speaker_label??'')===normalizePersonName(String(label??'')));
 if(linked||knownById||knownByName||/^(you|me)$/i.test(String(label??'')))return a;
 return {...a,personId:null,person_id:null,personName:null,ownerLabel:null,owner_label:null,unresolvedOwnerLabel:a.unresolvedOwnerLabel??label};
}
