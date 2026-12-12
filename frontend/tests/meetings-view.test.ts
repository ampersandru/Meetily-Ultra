import { expect, test } from "bun:test";
import {
  DEFAULT_MEETINGS_VIEW as defaults,
  readMeetingsView,
  meetingBounds,
  withinMeetingRange,
  compareMeetings,
  localDateTime,
  validAbsoluteRange,
} from "../src/lib/meetings-view";
test("view defaults, persistence validation and reset restore Past Month/newest/25", () => {
  expect(readMeetingsView(null)).toEqual(defaults);
  expect(defaults.range).toBe("month");
  expect(defaults.limit).toBe(25);
  const saved: import("../src/lib/meetings-view").MeetingsView = {
    ...defaults,
    query: "budget",
    groupFilter: "g",
    personFilter: "p",
    range: "custom",
    from: "2026-12-08T00:00:00",
    to: "2026-12-12T23:59:59",
    sort: "za",
    limit: "all",
  };
  expect(readMeetingsView(JSON.stringify(saved))).toEqual(saved);
  expect(
    readMeetingsView(
      JSON.stringify({
        ...saved,
        from: "2026-02-31T00:00:00",
        sort: "bad",
        limit: 2,
      }),
    ),
  ).toMatchObject({ range: "month", sort: "newest", limit: 25 });
  expect(readMeetingsView("{bad")).toEqual(defaults);
  expect(readMeetingsView(JSON.stringify(defaults))).toEqual(defaults);
});
test("relative ranges use calendar-month/year boundaries, while custom includes the full last second", () => {
  const now = new Date(2024, 2, 31, 12).getTime();
  const month = meetingBounds({ ...defaults, range: "month" }, now)!;
  expect(localDateTime(new Date(month.from))).toBe("2024-02-29T12:00:00");
  const leap = meetingBounds(
    { ...defaults, range: "year" },
    new Date(2024, 1, 29, 12).getTime(),
  )!;
  expect(localDateTime(new Date(leap.from))).toBe("2023-02-28T12:00:00");
  expect(meetingBounds({ ...defaults, range: "day" }, now)!.from).toBe(
    now - 86400000,
  );
  expect(meetingBounds({ ...defaults, range: "week" }, now)!.from).toBe(
    now - 7 * 86400000,
  );
  const view = {
    ...defaults,
    range: "custom" as const,
    from: "2026-12-08T00:00:00",
    to: "2026-12-12T23:59:59",
  };
  expect(
    withinMeetingRange(
      localDateTime(new Date(2026, 11, 12, 23, 59, 59)) + ".999",
      view,
      now,
    ),
  ).toBe(true);
  expect(withinMeetingRange("2026-12-13T00:00:00", view, now)).toBe(false);
  expect(
    withinMeetingRange(undefined, { ...defaults, range: "any" }, now),
  ).toBe(true);
  expect(validAbsoluteRange(view.to, view.from)).toBe(false);
  expect(
    withinMeetingRange(new Date(now + 1).toISOString(), defaults, now),
  ).toBe(false);
});
test("six sort modes order dates/durations/titles with deterministic ties", () => {
  const rows = [
    { id: "a", title: "Alpha", created_at: "2026-12-01", duration_seconds: 20 },
    { id: "b", title: "Beta", created_at: "2026-12-02", duration_seconds: 10 },
  ];
  for (const [sort, expected] of [
    ["newest", "ba"],
    ["oldest", "ab"],
    ["longest", "ab"],
    ["shortest", "ba"],
    ["az", "ab"],
    ["za", "ba"],
  ] as const)
    expect(
      [...rows]
        .sort((a, b) => compareMeetings(a, b, sort))
        .map((r) => r.id)
        .join(""),
    ).toBe(expected);
});
