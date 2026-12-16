"use client";
import {isRemoteLibrary} from '@/lib/library-session';
import { useEffect, useState } from "react";
import { invoke } from "@/lib/desktop-api";
import Link from "next/link";
export function GroupSearch({ groupId }: { groupId: string }) {
  const [query, setQuery] = useState(""),
    [mode, setMode] = useState(isRemoteLibrary()?"keyword":"hybrid"),
    [hits, setHits] = useState<
      Array<{ title: string; text: string; href: string; kind: string }>
    >([]),
    [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    const timer = setTimeout(() => {
      if (!query.trim()) {
        setHits([]);
        return;
      }
      void invoke<typeof hits>("search_group_content", { groupId, query, mode })
        .then((rows) => {
          if (active) {
            setHits(rows);
            setError("");
          }
        })
        .catch((e) => {
          if (active) setError(String(e));
        });
    }, 250);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [groupId, query, mode]);
  return (
    <section className="space-y-3 rounded-xl border border-af-border bg-af-panel p-4">
      <h2 className="font-medium">Search this group</h2>
      <input
        aria-label="Search group meetings and attachments"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="Search meetings and attachments"
        className="w-full rounded border border-af-border bg-af-bg p-2"
      />
      <div role="group" aria-label="Group search method" className="flex gap-2">
        {(isRemoteLibrary()?["keyword"]:["hybrid", "semantic", "keyword"]).map((m) => (
          <button
            key={m}
            aria-pressed={m === mode}
            onClick={() => setMode(m)}
            className={`rounded border px-2 py-1 text-xs ${m === mode ? "border-af-accent text-af-accent" : "border-af-border"}`}
          >
            {m[0].toUpperCase() + m.slice(1)}
          </button>
        ))}
      </div>
      {error && (
        <p role="alert" className="text-xs text-red-600">
          {error}
        </p>
      )}
      <ol className="max-h-96 space-y-2 overflow-auto">
        {hits.map((h, i) => (
          <li
            key={`${h.href}:${i}`}
            className="rounded border border-af-border p-2"
          >
            <Link href={h.href} className="text-sm text-af-accent underline">
              {h.title}
            </Link>
            <span className="ml-2 text-xs text-af-text-3">{h.kind}</span>
            <p className="line-clamp-4 whitespace-pre-wrap break-words text-xs">
              {h.text}
            </p>
          </li>
        ))}
      </ol>
    </section>
  );
}
