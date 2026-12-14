export interface ChatSource {
  attachmentId?:string|null;
  attachmentChunkId?:string|null;
  groupId?:string|null;
  meetingId: string;
  meetingTitle: string;
  sourceType: string;
  snippet: string;
  transcriptId?: string | null;
  audioStartTime?: number | null;
}
export function sourceHref(source: ChatSource): string {
  if(source.attachmentId){const params=new URLSearchParams({id:source.meetingId||source.groupId||"",attachment:source.attachmentId,section:"attachments"});if(source.attachmentChunkId)params.set("chunk",source.attachmentChunkId);return `${source.meetingId?"/meeting-details":"/groups"}?${params}`;}
  const params = new URLSearchParams({ id: source.meetingId });
  if (source.sourceType === "transcript") {
    if (source.transcriptId) params.set("t", source.transcriptId);
    if (
      source.audioStartTime != null &&
      Number.isFinite(source.audioStartTime) &&
      source.audioStartTime >= 0
    )
      params.set("ts", String(source.audioStartTime));
  } else if (["notes", "summary", "action"].includes(source.sourceType)) {
    params.set("section", source.sourceType);
  }
  return `/meeting-details?${params}`;
}
type Node = { type: string; value?: string; url?: string; children?: Node[] };
/** Transform prose text nodes only: code, existing links and unknown references stay intact. */
export function remarkSourceCitations({ count }: { count: number }) {
  return (tree: unknown) => {
    const walk = (node: Node) => {
      if (
        ["link", "linkReference", "code", "inlineCode", "html"].includes(
          node.type,
        ) ||
        !node.children
      )
        return;
      node.children = node.children.flatMap((child) => {
        if (child.type !== "text") {
          walk(child);
          return [child];
        }
        const value = child.value || "";
        const parts: Node[] = [];
        let offset = 0;
        const pattern = /\[(\d+(?:\s*,\s*\d+)*)\]/g;
        for (const match of value.matchAll(pattern)) {
          const ids = match[1].split(",").map(Number);
          if (ids.some((id) => id < 1 || id > count)) continue;
          parts.push({ type: "text", value: value.slice(offset, match.index) });
          ids.forEach((id, index) => {
            if (index) parts.push({ type: "text", value: " " });
            parts.push({
              type: "link",
              url: `#source=${id}`,
              children: [{ type: "text", value: `[${id}]` }],
            });
          });
          offset = match.index! + match[0].length;
        }
        if (!offset) return [child];
        parts.push({ type: "text", value: value.slice(offset) });
        return parts;
      });
    };
    walk(tree as Node);
  };
}
