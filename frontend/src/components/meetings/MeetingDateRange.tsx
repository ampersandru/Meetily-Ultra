"use client";
import { useState } from "react";
import {
  CalendarDays,
  ChevronLeft,
  ChevronRight,
  ChevronDown,
} from "lucide-react";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover";
import { Button } from "@/components/ui/button";
import {
  localDateTime,
  parseLocalDateTime,
  validAbsoluteRange,
  meetingBounds,
  RANGE_LABELS,
  type MeetingsView,
  type MeetingRange,
} from "@/lib/meetings-view";
function Calendar({
  value,
  from,
  to,
  onSelect,
  boundary,
  step,
}: {
  value: string;
  from: string;
  to: string;
  onSelect: (date: Date) => void;
  boundary: string | null;
  step: "from" | "to";
}) {
  const selected = parseLocalDateTime(value) ?? new Date();
  const [month, setMonth] = useState(
    () => new Date(selected.getFullYear(), selected.getMonth(), 1),
  );
  const offset = (month.getDay() + 6) % 7;
  const key = (d: Date) =>
    d.getFullYear() * 10000 + (d.getMonth() + 1) * 100 + d.getDate();
  const a = parseLocalDateTime(from),
    b = parseLocalDateTime(to);
  return (
    <div aria-label="Calendar date selection" className="w-64 space-y-2">
      <p role="status" className="text-sm font-medium">Select {step === "from" ? "From" : "To"} date</p>
      <div className="flex items-center justify-between">
        <button
          type="button"
          aria-label="Previous month"
          onClick={() =>
            setMonth(new Date(month.getFullYear(), month.getMonth() - 1, 1))
          }
        >
          <ChevronLeft size={18} />
        </button>
        <strong className="text-sm">
          {month.toLocaleDateString(undefined, {
            month: "long",
            year: "numeric",
          })}
        </strong>
        <button
          type="button"
          aria-label="Next month"
          onClick={() =>
            setMonth(new Date(month.getFullYear(), month.getMonth() + 1, 1))
          }
        >
          <ChevronRight size={18} />
        </button>
      </div>
      <div className="grid grid-cols-7 text-center text-xs">
        {["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map((day) => (
          <span key={day} className="py-1 text-af-text-3">
            {day}
          </span>
        ))}
        {Array.from(
          { length: 42 },
          (_, i) =>
            new Date(month.getFullYear(), month.getMonth(), 1 - offset + i),
        ).map((date) => {
          const anchor = boundary ? parseLocalDateTime(boundary) : null;
          const disabled = !!anchor && (step === "to" ? key(date) < key(anchor) : key(date) > key(anchor));
          const inRange = a && b && key(date) >= key(a) && key(date) <= key(b);
          return (
            <button
              key={key(date)}
              type="button"
              aria-label={date.toLocaleDateString("en-US", {
                year: "numeric",
                month: "long",
                day: "numeric",
              })}
              disabled={disabled}
              aria-pressed={key(date) === key(selected)}
              className={`h-8 rounded disabled:opacity-25 disabled:pointer-events-none hover:ring-1 hover:ring-af-accent ${key(date) === key(selected) ? "bg-af-accent text-white" : inRange ? "bg-af-accent/20" : ""} ${date.getMonth() !== month.getMonth() ? "opacity-40" : ""}`}
              onClick={() => onSelect(date)}
            >
              {date.getDate()}
            </button>
          );
        })}
      </div>
    </div>
  );
}
export function MeetingDateRange({
  view,
  onChange,
}: {
  view: Pick<MeetingsView, "range" | "from" | "to">;
  onChange: (range: MeetingRange, from: string, to: string) => void;
}) {
  const [open, setOpen] = useState(false),
    [from, setFrom] = useState(""),
    [to, setTo] = useState(""),
    [error, setError] = useState("");
  const [calendarField, setCalendarField] = useState<"from" | "to" | null>(null);
  const [calendarStep, setCalendarStep] = useState<"from" | "to">("from");
  const [anchorDate, setAnchorDate] = useState<string | null>(null);
  const seed = (next: boolean) => {
    if (next) {
      const bounds = meetingBounds(view, Date.now());
      setFrom(
        view.range === "custom"
          ? view.from
          : localDateTime(new Date(bounds?.from ?? Date.now() - 30 * 86400000)),
      );
      setTo(
        view.range === "custom"
          ? view.to
          : localDateTime(new Date(bounds?.to ?? Date.now())),
      );
      setError("");
    }
    setCalendarField(null);
    setOpen(next);
  };
  return (
    <Popover open={open} onOpenChange={seed}>
      <PopoverTrigger asChild>
        <Button
          variant="outline"
          className="w-40 justify-between"
          aria-label="Date range"
        >
          <span
            className="min-w-0 truncate"
            title={
              view.range === "custom"
                ? `${view.from.replace("T", " ")} – ${view.to.replace("T", " ")}`
                : RANGE_LABELS[view.range]
            }
          >
            {view.range === "custom"
              ? `${parseLocalDateTime(view.from)?.toLocaleDateString(undefined, { month: "short", day: "numeric" })} – ${parseLocalDateTime(view.to)?.toLocaleDateString(undefined, { month: "short", day: "numeric" })}`
              : RANGE_LABELS[view.range]}
          </span>
          <ChevronDown size={14} />
        </Button>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        className="w-[min(560px,calc(100vw-2rem))] p-4"
      >
        <div className="flex flex-col gap-4 sm:flex-row">
          <section className="min-w-0 flex-1 space-y-3">
            <h3 className="text-sm font-semibold">Absolute time range</h3>
            {(["from", "to"] as const).map((field) => (
              <div key={field}>
                <label
                  htmlFor={`meeting-range-${field}`}
                  className="block text-xs text-af-text-3"
                >
                  {field === "from" ? "From" : "To"}
                </label>
                <div className="mt-1 flex gap-1">
                  <input
                    id={`meeting-range-${field}`}
                    aria-label={
                      field === "from"
                        ? "From date and time"
                        : "To date and time"
                    }
                    type="datetime-local"
                    step={1}
                    value={field === "from" ? from : to}
                    onChange={(e) => {
                      (field === "from" ? setFrom : setTo)(e.target.value);
                      setError("");
                    }}
                    className="meeting-range-datetime w-full min-w-0 rounded border border-af-border bg-af-bg p-2 text-xs"
                  />
                  <Popover open={calendarField === field} onOpenChange={(next) => {
                    setCalendarField(next ? field : null);
                    if (next) { setCalendarStep(field); setAnchorDate(null); }
                  }}>
                    <PopoverTrigger asChild>
                      <Button
                        variant="outline"
                        size="icon"
                        aria-label={`Open ${field} calendar`}
                      >
                        <CalendarDays size={16} />
                      </Button>
                    </PopoverTrigger>
                    <PopoverContent
                      side="left"
                      align="start"
                      className="w-auto"
                    >
                      <Calendar
                        key={field}
                        value={field === "from" ? from : to}
                        from={from}
                        to={to}
                        boundary={anchorDate}
                        step={calendarStep}
                        onSelect={(date) => {
                          date.setHours(calendarStep === "from" ? 0 : 23, calendarStep === "from" ? 0 : 59, calendarStep === "from" ? 0 : 59, 0);
                          const value = localDateTime(date);
                          (calendarStep === "from" ? setFrom : setTo)(value);
                          setError("");
                          // Keep the same popout/month open while choosing the other endpoint.
                          if (anchorDate === null) {
                            setAnchorDate(value);
                            setCalendarStep(calendarStep === "from" ? "to" : "from");
                          } else setCalendarField(null);
                        }}
                      />
                    </PopoverContent>
                  </Popover>
                </div>
              </div>
            ))}
            <p className="text-xs text-af-text-3">
              Local time · includes both endpoints.
            </p>
            {error && (
              <p role="alert" className="text-xs text-red-600">
                {error}
              </p>
            )}
            <Button
              size="sm"
              onClick={() => {
                if (!validAbsoluteRange(from, to)) {
                  setError("Enter valid dates with From at or before To.");
                  return;
                }
                onChange("custom", from, to);
                setOpen(false);
              }}
            >
              Apply time range
            </Button>
          </section>
          <section className="space-y-1 border-t border-af-border pt-3 sm:w-36 sm:border-l sm:border-t-0 sm:pl-4 sm:pt-0">
            <h3 className="mb-2 text-xs font-semibold text-af-text-3">
              Quick select
            </h3>
            {(["day", "week", "month", "year", "any"] as const).map((range) => (
              <button
                key={range}
                type="button"
                aria-pressed={view.range === range}
                className={`block w-full rounded px-2 py-2 text-left text-sm hover:bg-af-hover ${view.range === range ? "text-af-accent font-semibold" : ""}`}
                onClick={() => {
                  onChange(range, "", "");
                  setOpen(false);
                }}
              >
                {RANGE_LABELS[range]}
              </button>
            ))}
          </section>
        </div>
      </PopoverContent>
    </Popover>
  );
}
