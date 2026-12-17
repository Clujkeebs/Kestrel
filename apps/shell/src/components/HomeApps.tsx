import { useEffect, useState } from "react";
import { ChevronRight } from "lucide-react";
import type { ForgedApp } from "@kestrel/protocols";
import { forge, hasHost, onAppData } from "../lib/host";
import { summarize, type AppSummary } from "../lib/appSummary";
import { AppMark } from "../lib/appMark";
import { relativeTime } from "../lib/time";
import { openForged, useForge } from "../stores/forgeStore";
import { useShell } from "../stores/shellStore";

/** Each built app's summary, read from its stored rows and refreshed whenever an app's data
 *  changes (the app itself, a widget, or an agent's add_to_app). */
function useSummaries(apps: ForgedApp[]): Record<string, AppSummary | null> {
  const [got, setGot] = useState<Record<string, AppSummary | null>>({});
  const key = apps.map((a) => `${a.name}@${a.updatedAt}`).join("|");
  useEffect(() => {
    if (!hasHost() || apps.length === 0) return;
    let alive = true;
    const load = () =>
      void Promise.all(
        apps.map((a) =>
          forge
            .data(a.name)
            .then((d) => [a.name, summarize(a, d)] as const)
            .catch(() => [a.name, null] as const),
        ),
      ).then((pairs) => alive && setGot(Object.fromEntries(pairs)));
    load();
    let off: (() => void) | undefined;
    void onAppData(load).then((u) => (alive ? (off = u) : u()));
    return () => {
      alive = false;
      off?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return got;
}

function AppCard({ app, s, index }: { app: ForgedApp; s: AppSummary | null | undefined; index: number }) {
  const meta = !s
    ? " "
    : s.rows === 0
      ? "Nothing saved yet"
      : `${s.rows.toLocaleString()} ${s.noun} · updated ${relativeTime(s.updatedAt)}`;
  const figures = s?.totals.slice(0, 2) ?? [];
  return (
    <button
      onClick={() => openForged(app.name)}
      aria-label={`Open ${app.title}`}
      data-testid="app-card"
      className="group/app flex w-full animate-k-step-in flex-col gap-2.5 rounded-[14px] bg-white/[0.035] px-3.5 py-3 text-left shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)] transition-[background,box-shadow] hover:bg-white/[0.06] hover:shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.13)] focus-visible:shadow-[inset_0_0_0_1.5px_var(--k-accent)] focus-visible:outline-none"
      style={{ animationDelay: `${Math.min(index, 8) * 40}ms` }}
    >
      <span className="flex w-full items-center gap-3">
        <AppMark name={app.name} title={app.title} size={34} />
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[14px] font-medium text-ink">{app.title}</span>
          <span className="block truncate text-[12px] text-faint tabular-nums">{meta}</span>
        </span>
        <ChevronRight className="size-4 shrink-0 text-faint transition-transform group-hover/app:translate-x-0.5 group-hover/app:text-mute" />
      </span>
      {figures.length > 0 && (
        <span className="flex w-full gap-5 border-t border-line pt-2.5 pl-[46px]">
          {figures.map((f) => (
            <span key={f.label} className="min-w-0 max-w-[50%]">
              <span className="block truncate text-[16px] leading-tight font-semibold tracking-[-0.01em] text-ink tabular-nums">
                {f.value}
              </span>
              <span className="mt-0.5 block truncate text-[11.5px] text-mute">{f.label}</span>
            </span>
          ))}
        </span>
      )}
    </button>
  );
}

/** "Your apps" on Home: a card per app they built, with its real numbers; one tap opens it. */
export function HomeApps({ columns = 1, showEmpty = false }: { columns?: 1 | 2; showEmpty?: boolean }) {
  const apps = useForge((s) => s.apps);
  useEffect(() => {
    if (useForge.getState().apps.length === 0) void useForge.getState().load();
  }, []);
  const summaries = useSummaries(apps);
  if (apps.length === 0)
    return showEmpty ? (
      <section
        aria-label="Your apps"
        className="rounded-[14px] bg-white/[0.035] px-3.5 py-3 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]"
      >
        <h2 className="text-[11px] font-semibold tracking-[0.06em] text-faint uppercase">Your apps</h2>
        <p className="mt-1.5 text-[13px] leading-snug text-mute">
          Apps you ask for (orders, clients, a budget) show here with their numbers.
        </p>
        <button className="k-btn mt-2.5 !h-8 !text-[12.5px]" onClick={() => useShell.getState().askDrawer("Make me an app that ", false)}>
          Make an app
        </button>
      </section>
    ) : null;
  const shown = apps.slice(0, 6);
  return (
    <section aria-label="Your apps" data-testid="built-for-you">
      <h2 className="flex items-baseline px-1 pb-2 text-[11px] font-semibold tracking-[0.06em] text-faint uppercase">
        Your apps
        <span className="ml-1.5 font-normal">{apps.length}</span>
      </h2>
      <div className={`grid gap-2 ${columns === 2 ? "grid-cols-2 max-sm:grid-cols-1" : "grid-cols-1"}`}>
        {shown.map((a, i) => (
          <AppCard key={a.name} app={a} s={summaries[a.name]} index={i} />
        ))}
      </div>
      {apps.length > shown.length && (
        <p className="px-1 pt-2 text-[12px] text-faint">{apps.length - shown.length} more in the Dock under All apps.</p>
      )}
    </section>
  );
}
