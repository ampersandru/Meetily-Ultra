import { subMonths, subYears } from "date-fns";
import { parseDate } from "./dates";
import { displayTitle } from "./meeting-titles";
export type MeetingSort =
  | "newest"
  | "oldest"
  | "longest"
  | "shortest"
  | "az"
  | "za";
export type MeetingRange = "day" | "week" | "month" | "year" | "any" | "custom";
export type MeetingLimit = 25 | 50 | 100 | "all";
export interface MeetingsView {
  query: string;
  groupFilter: string;
  personFilter: string | null;
  range: MeetingRange;
  sort: MeetingSort;
  limit: MeetingLimit;
  from: string;
  to: string;
}
export const MEETINGS_VIEW_KEY = "ultra-meetings-view-v1";
export const DEFAULT_MEETINGS_VIEW: MeetingsView = {
  query: "",
  groupFilter: "__all__",
  personFilter: null,
  range: "month",
  sort: "newest",
  limit: 25,
  from: "",
  to: "",
};
export const SORT_LABELS: Record<MeetingSort, string> = {
  newest: "Newest First",
  oldest: "Oldest First",
  longest: "Longest First",
  shortest: "Shortest First",
  az: "A-Z",
  za: "Z-A",
};
export const RANGE_LABELS: Record<MeetingRange, string> = {
  day: "Past Day",
  week: "Past Week",
  month: "Past Month",
  year: "Past Year",
  any: "Any Time",
  custom: "Custom range",
};
/** Inputs and calendar use local wall-clock time, never UTC date slicing. */
export function localDateTime(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}
export function parseLocalDateTime(text: string): Date | null {
  if (!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2})?$/.test(text)) return null;
  const date = new Date(text);
  const expanded = text.length === 16 ? text + ":00" : text;
  return Number.isFinite(date.getTime()) && localDateTime(date) === expanded
    ? date
    : null;
}
export function validAbsoluteRange(from: string, to: string): boolean {
  const a = parseLocalDateTime(from),
    b = parseLocalDateTime(to);
  return !!a && !!b && a.getTime() <= b.getTime();
}
export function readMeetingsView(raw: string | null): MeetingsView {
  try {
    const v = JSON.parse(raw || "null");
    if (!v || typeof v !== "object" || Array.isArray(v))
      return { ...DEFAULT_MEETINGS_VIEW };
    const next = { ...DEFAULT_MEETINGS_VIEW };
    if (typeof v.query === "string") next.query = v.query.slice(0, 500);
    if (typeof v.groupFilter === "string" && v.groupFilter.length <= 200)
      next.groupFilter = v.groupFilter;
    if (
      v.personFilter === null ||
      (typeof v.personFilter === "string" && v.personFilter.length <= 200)
    )
      next.personFilter = v.personFilter;
    if (Object.hasOwn(RANGE_LABELS, v.range)) next.range = v.range;
    if (Object.hasOwn(SORT_LABELS, v.sort)) next.sort = v.sort;
    if ([25, 50, 100, "all"].includes(v.limit)) next.limit = v.limit;
    if (next.range === "custom") {
      if (validAbsoluteRange(v.from, v.to)) {
        next.from = v.from;
        next.to = v.to;
      } else next.range = "month";
    }
    return next;
  } catch {
    return { ...DEFAULT_MEETINGS_VIEW };
  }
}
export function meetingBounds(
  view: Pick<MeetingsView, "range" | "from" | "to">,
  now: number,
): { from: number; to: number } | null {
  if (view.range === "any") return null;
  if (view.range === "custom") {
    const a = parseLocalDateTime(view.from),
      b = parseLocalDateTime(view.to);
    return a && b && a <= b
      ? { from: a.getTime(), to: b.getTime() + 999 }
      : null;
  }
  const end = new Date(now);
  const start =
    view.range === "day"
      ? now - 86400000
      : view.range === "week"
        ? now - 7 * 86400000
        : view.range === "month"
          ? subMonths(end, 1).getTime()
          : subYears(end, 1).getTime();
  return { from: start, to: now };
}
export function withinMeetingRange(
  timestamp: string | undefined,
  view: Pick<MeetingsView, "range" | "from" | "to">,
  now: number,
): boolean {
  const bounds = meetingBounds(view, now);
  if (!bounds) return view.range !== "custom";
  const date = parseDate(timestamp);
  return !!date && date.getTime() >= bounds.from && date.getTime() <= bounds.to;
}
type SortableMeeting = {
  id: string;
  title: string;
  created_at?: string;
  duration_seconds?: number;
};
export function compareMeetings(
  a: SortableMeeting,
  b: SortableMeeting,
  sort: MeetingSort,
): number {
  const time = (m: SortableMeeting) => parseDate(m.created_at)?.getTime();
  const at = time(a),
    bt = time(b);
  const dates =
    at == null
      ? bt == null
        ? 0
        : 1
      : bt == null
        ? -1
        : sort === "oldest"
          ? at - bt
          : bt - at;
  let primary = 0;
  if (sort === "longest" || sort === "shortest") {
    const duration = (m: SortableMeeting) =>
      Number.isFinite(m.duration_seconds)
        ? Math.max(0, m.duration_seconds!)
        : 0;
    primary = (duration(b) - duration(a)) * (sort === "shortest" ? -1 : 1);
  }
  if (sort === "az" || sort === "za")
    primary =
      displayTitle(a.title, a.created_at).localeCompare(
        displayTitle(b.title, b.created_at),
        undefined,
        { numeric: true, sensitivity: "base" },
      ) * (sort === "za" ? -1 : 1);
  return primary || dates || a.id.localeCompare(b.id);
}
