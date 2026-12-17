import { useEffect, useRef, useState, type MouseEvent } from "react";
import { ChevronDown, KeyRound, Undo2 } from "lucide-react";
import { APPS } from "../apps/registry";
import { openApp, triggerKillSwitch } from "../lib/actions";
import { MOD } from "../lib/host";
import { useActiveRealm } from "../stores/realmStore";
import { useRoi } from "../stores/roiStore";
import { useGhostTabs } from "../stores/ghostTabStore";
import { useSettings } from "../stores/settingsStore";
import { useShell } from "../stores/shellStore";
import { useVault } from "../stores/vaultStore";
import { canRevert, useMutations } from "../stores/mutationStore";
import { selectFocusedId, useWindows } from "../stores/windowStore";
import { KestrelGlyph } from "./KestrelGlyph";
import { spaced } from "../lib/plainName";

function anchor(e: MouseEvent<HTMLElement>, align: "left" | "right" | "center" = "left") {
  const r = e.currentTarget.getBoundingClientRect();
  return { x: align === "left" ? r.left : align === "right" ? r.right : r.left + r.width / 2, y: r.bottom + 6 };
}

function Clock() {
  const { clock24, showSeconds } = useSettings();
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let t: number;
    const tick = () => {
      setNow(new Date());
      t = window.setTimeout(tick, 1000 - (Date.now() % 1000) + 5);
    };
    t = window.setTimeout(tick, 1000 - (Date.now() % 1000) + 5);
    return () => window.clearTimeout(t);
  }, []);
  const date = now.toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric" });
  const time = now.toLocaleTimeString(undefined, {
    hour: clock24 ? "2-digit" : "numeric",
    minute: "2-digit",
    second: showSeconds ? "2-digit" : undefined,
    hour12: !clock24,
  });
  return (
    <span className="flex items-center gap-2.5 tabular-nums">
      <span className="text-mute">{date}</span>
      <span className="text-ink">{time}</span>
    </span>
  );
}

function GhostTabDot() {
  const n = useGhostTabs((s) => s.sessions.length);
  return (
    <span
      className="relative flex size-[7px]"
      title={n ? `${n} background tab${n === 1 ? "" : "s"} running` : "No background tabs running"}
    >
      {n > 0 && <span className="absolute inline-flex size-full animate-k-ping rounded-full bg-accent" />}
      <span
        className={`relative inline-flex size-[7px] rounded-full ${n ? "bg-accent" : "shadow-[inset_0_0_0_1.5px_rgb(var(--k-hi)/0.28)]"}`}
      />
    </span>
  );
}

export function KillSwitchButton() {
  const [charge, setCharge] = useState(0);
  const timer = useRef<number | null>(null);
  const start = useRef(0);
  const HOLD = 650;
  const haltCount = useShell((s) => s.haltCount);
  const [flash, setFlash] = useState(false);

  useEffect(() => {
    if (!haltCount) return;
    setFlash(true);
    const t = window.setTimeout(() => setFlash(false), 900);
    return () => window.clearTimeout(t);
  }, [haltCount]);

  const cancel = () => {
    if (timer.current) cancelAnimationFrame(timer.current);
    timer.current = null;
    setCharge(0);
  };
  const begin = () => {
    start.current = performance.now();
    const step = () => {
      const p = Math.min(1, (performance.now() - start.current) / HOLD);
      setCharge(p);
      if (p >= 1) {
        timer.current = null;
        setCharge(0);
        triggerKillSwitch();
      } else timer.current = requestAnimationFrame(step);
    };
    timer.current = requestAnimationFrame(step);
  };

  const C = 2 * Math.PI * 7;
  return (
    <>
      <button
        aria-label="Stop everything — hold to stop every agent"
        title="Stop everything — hold to stop every agent"
        onPointerDown={(e) => {
          if (e.button === 0) begin();
        }}
        onPointerUp={cancel}
        onPointerLeave={cancel}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            triggerKillSwitch();
          }
        }}
        className={`group relative grid h-[22px] w-[26px] [@media(pointer:coarse)]:w-[38px] before:absolute before:inset-x-0 before:-inset-y-[4px] before:content-[''] place-items-center rounded-[6px] transition-colors ${
          charge > 0 ? "bg-danger/20" : "hover:bg-danger/15"
        }`}
      >
        <svg viewBox="0 0 18 18" className="size-[16px] -rotate-90">
          <circle
            cx="9"
            cy="9"
            r="7"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.5"
            className="text-white/20 group-hover:text-danger/40"
          />
          <circle
            cx="9"
            cy="9"
            r="7"
            fill="none"
            stroke="var(--color-danger)"
            strokeWidth="1.75"
            strokeLinecap="round"
            strokeDasharray={C}
            strokeDashoffset={C * (1 - charge)}
          />
        </svg>
        <span
          className={`absolute size-[6px] rounded-[1.5px] transition-colors ${charge > 0 ? "bg-danger" : "bg-mute group-hover:bg-danger"}`}
        />
      </button>
      {flash && (
        <div
          className="pointer-events-none fixed inset-0 z-[9990]"
          style={{
            animation: "k-halt-flash 900ms ease-out both",
            boxShadow: "inset 0 0 0 2px rgb(255 69 58 / 0.7), inset 0 0 160px rgb(255 69 58 / 0.25)",
          }}
        />
      )}
    </>
  );
}

/** Undo the last widget change: asks right there first, so a stray click doesn't lose a widget. */
function RevertButton() {
  const show = useMutations(canRevert);
  const last = useMutations((s) => s.history.find((m) => m.status === "applied"));
  const [asking, setAsking] = useState(false);
  useEffect(() => {
    if (!asking) return;
    const t = window.setTimeout(() => setAsking(false), 6000);
    return () => window.clearTimeout(t);
  }, [asking]);
  // It sits in the menu bar for a while after a widget change, not for good: Settings →
  // Widget history keeps every change after that.
  const [, tick] = useState(0);
  const left = last ? last.createdAt + 2 * 60_000 - Date.now() : 0;
  useEffect(() => {
    if (left <= 0) return;
    const t = window.setTimeout(() => tick((n) => n + 1), left + 50);
    return () => window.clearTimeout(t);
  }, [left]);
  if (!show || !last || left <= 0) return null;
  const what = `${last.action === "removed" ? "removing" : last.action === "created" ? "adding" : "changing"} ${spaced(last.widget)}`;
  if (asking)
    return (
      <span className="flex h-[22px] animate-k-fade items-center gap-1 text-[11px]" data-testid="revert-confirm">
        <span className="max-w-[220px] truncate text-mute">Undo {what}?</span>
        <button
          className="rounded-[6px] bg-accent px-1.5 py-px font-medium text-accent-ink"
          onClick={async () => {
            setAsking(false);
            const name = await useMutations.getState().revertLast();
            if (name)
              useShell.getState().toast({
                title: `Undid ${what}`,
                body: "Every widget change stays in Settings → Widget history, with what each one changed.",
              });
          }}
        >
          Undo
        </button>
        <button className="rounded-[6px] px-1.5 py-px text-mute hover:bg-white/[0.07] hover:text-ink" onClick={() => setAsking(false)}>
          Cancel
        </button>
      </span>
    );
  return (
    <button
      aria-label="Undo the last widget change"
      title={`Undo the last widget change (${last.action} ${spaced(last.widget)})`}
      onClick={() => setAsking(true)}
      className="flex h-[22px] items-center gap-1 rounded-[6px] px-1.5 text-[11px] text-mute transition-colors hover:bg-white/[0.07] hover:text-ink"
    >
      <Undo2 className="size-[13px]" strokeWidth={1.75} />
      <span className="hidden xl:inline">Undo widget</span>
    </button>
  );
}

export function MenuBar() {
  // A string selector keeps zustand's reference stable. Forged apps show their own title.
  const focusedName = useWindows((s) => {
    const id = selectFocusedId(s);
    if (!id) return "Kestrel";
    const w = s.windows[id]!;
    return w.appId === "forged" ? w.title : APPS[w.appId].name;
  });
  const realm = useActiveRealm();
  const roi = useRoi();
  const keys = useVault((s) => s.status?.filter((p) => p.hasKey && p.provider !== "ollama").length ?? 0);
  const { openMenu, menu, toggleDrawer, drawerOpen } = useShell();
  const toggle = (kind: NonNullable<typeof menu>["kind"], pos: { x: number; y: number }) =>
    menu?.kind === kind ? useShell.getState().closeMenu() : openMenu({ kind, ...pos });

  return (
    <header
      aria-label="Menu bar"
      data-tauri-drag-region
      className="absolute inset-x-0 top-0 z-[9000] flex h-[30px] items-center justify-between border-b border-white/[0.07] bg-[var(--k-bar)] px-2 text-[12.5px]"
      style={{ animation: "k-slide-down 520ms var(--ease-out-quint) 380ms both" }}
    >
      {/* Left */}
      <div data-tauri-drag-region className="flex h-full items-center gap-0.5">
        <button
          aria-label="Kestrel menu"
          onClick={(e) => toggle("kernel", anchor(e))}
          className={`relative grid h-[22px] w-[30px] [@media(pointer:coarse)]:w-[38px] before:absolute before:inset-x-0 before:-inset-y-[4px] before:content-[''] place-items-center rounded-[6px] text-accent transition-colors hover:bg-white/[0.07] ${
            menu?.kind === "kernel" ? "bg-white/[0.09]" : ""
          }`}
        >
          <KestrelGlyph size={15} />
        </button>
        <span className="mr-2 ml-1 max-w-[120px] truncate font-semibold tracking-[-0.01em] text-ink max-sm:hidden">{focusedName}</span>
        <button
          onClick={(e) => toggle("realm", anchor(e))}
          className={`flex h-[20px] items-center gap-1.5 rounded-full pr-1.5 pl-2 text-[11.5px] font-medium text-ink/85 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.08)] transition-colors hover:bg-white/[0.08] ${
            menu?.kind === "realm" ? "bg-white/[0.1]" : "bg-white/[0.04]"
          }`}
        >
          <span className="size-[6px] rounded-full bg-realm shadow-[0_0_8px_var(--k-realm)]" />
          {realm.name}
          <ChevronDown className="size-3 text-faint" />
        </button>
      </div>

      {/* Center */}
      <div
        data-tauri-drag-region
        className="pointer-events-none absolute left-1/2 flex -translate-x-1/2 items-center gap-2.5 text-[12px] font-medium max-sm:hidden"
      >
        <GhostTabDot />
        <Clock />
      </div>

      {/* Right */}
      <div className="flex h-full items-center gap-1">
        {roi.savedUsdMonth >= 0.01 && (
          <button
            onClick={(e) => toggle("roi", anchor(e, "right"))}
            title="Token ROI — money saved by the Context Engine this month"
            className={`flex h-[20px] items-center gap-1.5 rounded-full px-2 font-mono text-[11px] tabular-nums shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.08)] transition-colors hover:bg-white/[0.08] ${
              menu?.kind === "roi" ? "bg-white/[0.1]" : "bg-white/[0.04]"
            }`}
          >
            <span className={roi.live ? "text-accent" : "text-ink/80"}>${roi.savedUsdMonth.toFixed(2)}</span>
            <span className="font-sans text-faint">saved</span>
            <span className="text-faint">·</span>
            <span className="text-mute">{roi.efficiencyMultiplier.toFixed(1)}×</span>
          </button>
        )}
        <button
          aria-label="AI models"
          title={keys ? `AI models — ${keys} connected` : "AI models — the free model"}
          onClick={() => openApp("vault", { section: "providers" })}
          className="relative grid h-[22px] w-[26px] [@media(pointer:coarse)]:w-[38px] before:absolute before:inset-x-0 before:-inset-y-[4px] before:content-[''] place-items-center rounded-[6px] text-mute transition-colors hover:bg-white/[0.07] hover:text-ink"
        >
          <KeyRound className="size-[14px]" strokeWidth={1.75} />
          <span
            className={`absolute right-[5px] bottom-[4px] size-[4px] rounded-full ring-[1.5px] ring-[#0A0A0C] ${keys ? "bg-ok" : "bg-ghost"}`}
          />
        </button>
        <button
          aria-label={`AI Drawer (${MOD}J)`}
          title={`AI Drawer  ${MOD}J`}
          onClick={toggleDrawer}
          className={`relative grid h-[22px] w-[26px] [@media(pointer:coarse)]:w-[38px] before:absolute before:inset-x-0 before:-inset-y-[4px] before:content-[''] place-items-center rounded-[6px] transition-colors hover:bg-white/[0.07] ${drawerOpen ? "bg-white/[0.1]" : ""}`}
        >
          <span className="relative grid size-[13px] place-items-center rounded-full shadow-[inset_0_0_0_1.5px_var(--k-accent)]">
            <span className={`size-[5px] rounded-full bg-accent ${drawerOpen ? "" : "animate-k-pulse"}`} />
          </span>
        </button>
        <RevertButton />
        <div className="mx-0.5 h-3.5 w-px bg-white/10" />
        <KillSwitchButton />
      </div>
    </header>
  );
}
