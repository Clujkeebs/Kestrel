import { useEffect, useState } from "react";
import type { CalendarEvents } from "@kestrel/protocols";
import { calendar } from "../lib/host";

const clock = (ms: number) => new Date(ms).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

/**
 * What's on their calendars today (read-only, from private iCal links). Shows nothing until a
 * calendar is connected, and says honestly when one couldn't be read.
 */
export function CalendarToday() {
  const [got, setGot] = useState<CalendarEvents | null>(null);
  useEffect(() => {
    let alive = true;
    const load = () => {
      const start = new Date();
      start.setHours(0, 0, 0, 0);
      const end = new Date(start);
      end.setDate(end.getDate() + 1);
      void calendar
        .list()
        .then((feeds) => (feeds.length ? calendar.events(start.getTime(), end.getTime()) : null))
        .then((r) => alive && setGot(r))
        .catch(() => {});
    };
    load();
    // Calendars change during the day: look again every 10 minutes.
    const t = window.setInterval(load, 10 * 60_000);
    return () => {
      alive = false;
      window.clearInterval(t);
    };
  }, []);
  if (!got) return null;
  const now = Date.now();
  const left = got.events.filter((e) => e.end > now || e.allDay);
  return (
    <section className="mb-2 px-3 pb-1" data-testid="calendar-today">
      <h2 className="mb-1 text-[11px] font-semibold tracking-[0.08em] text-faint uppercase">On your calendar</h2>
      {left.length === 0 && got.errors.length === 0 && (
        <p className="text-[13px] text-mute">{got.events.length ? "Nothing else today." : "Nothing today."}</p>
      )}
      <ul className="space-y-0.5">
        {left.map((e, i) => (
          <li key={`${e.start}-${i}`} className="flex gap-3 text-[13px] leading-snug">
            <span className="w-[68px] shrink-0 text-mute tabular-nums">{e.allDay ? "All day" : clock(e.start)}</span>
            <span className="min-w-0 flex-1 truncate text-ink" title={e.location ? `${e.title} · ${e.location}` : e.title}>
              {e.title}
              {e.location && <span className="text-faint"> · {e.location}</span>}
            </span>
          </li>
        ))}
      </ul>
      {got.errors.map((x) => (
        <p key={x} className="mt-1 text-[12px] text-danger">
          Couldn't read {x}
        </p>
      ))}
    </section>
  );
}
