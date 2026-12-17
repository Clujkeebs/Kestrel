import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Check } from "lucide-react";
import { openApp, resetDesktop, switchRealm } from "../lib/actions";
import { ACCENT_PRESETS } from "../lib/color";
import { inServer, MOD } from "../lib/host";
import { serverMe, signOut } from "../lib/server";
import { useRealms } from "../stores/realmStore";
import { useRoi } from "../stores/roiStore";
import { useSettings } from "../stores/settingsStore";
import { useShell } from "../stores/shellStore";
import { useDocs } from "../stores/docsStore";
import { useWindows } from "../stores/windowStore";

function Item({ children, hint, onSelect, danger }: { children: ReactNode; hint?: string; onSelect: () => void; danger?: boolean }) {
  return (
    <button
      role="menuitem"
      onClick={() => {
        useShell.getState().closeMenu();
        onSelect();
      }}
      className={`flex h-[26px] w-full items-center [@media(pointer:coarse)]:h-[40px] [@media(pointer:coarse)]:text-[14px] justify-between gap-6 rounded-[6px] px-2.5 text-left text-[12.5px] transition-colors ${
        danger ? "text-danger hover:bg-danger/15" : "text-ink/90 hover:bg-accent hover:text-accent-ink"
      } group/item`}
    >
      <span className="flex items-center gap-2">{children}</span>
      {/* Key shortcuts mean nothing on a touch screen. */}
      {hint && !TOUCH && <span className="text-[11px] text-faint group-hover/item:text-accent-ink/70">{hint}</span>}
    </button>
  );
}

const TOUCH = typeof window !== "undefined" && window.matchMedia?.("(pointer: coarse)").matches;

const Sep = () => <div className="mx-2 my-1 k-hairline" />;

function KernelMenu() {
  return (
    <>
      <Item onSelect={() => openApp("vault", { section: "about" })}>About Kestrel OS</Item>
      <Sep />
      <Item hint={`${MOD},`} onSelect={() => openApp("vault", { section: "appearance" })}>
        Settings…
      </Item>
      <Item hint={`${MOD}K`} onSelect={() => useShell.getState().setSpotlight(true)}>
        Spotlight
      </Item>
      <Item hint="F3" onSelect={() => useShell.getState().setExpose(true)}>
        All Windows
      </Item>
      {/* Repair tools for a desktop; a phone or tablet has no use for them. */}
      {!TOUCH && (
        <>
          <Sep />
          <Item onSelect={resetDesktop}>Reset Desktop</Item>
          <Item onSelect={() => window.location.reload()}>Reload Shell</Item>
        </>
      )}
      {inServer() && (
        <>
          <Sep />
          <Item onSelect={() => openApp("vault", { section: "account" })}>Account · {serverMe()?.username ?? ""}</Item>
          <Item onSelect={() => void signOut()}>Sign Out</Item>
        </>
      )}
    </>
  );
}

function RealmMenu() {
  const { realms, activeSlug } = useRealms();
  return (
    <>
      <div className="k-label px-2.5 pt-1 pb-1.5">Spaces</div>
      {realms.map((r, i) => (
        <Item key={r.slug} hint={`${MOD}${i + 1}`} onSelect={() => switchRealm(r.slug)}>
          <span className="grid w-3 place-items-center">{r.slug === activeSlug && <Check className="size-3" strokeWidth={2.5} />}</span>
          <span className="size-[7px] rounded-full" style={{ background: r.accentColor }} />
          {r.name}
        </Item>
      ))}
      <Sep />
      <Item onSelect={() => openApp("vault", { section: "realms" })}>
        <span className="w-3" />
        Manage spaces…
      </Item>
    </>
  );
}

function RoiCard() {
  const roi = useRoi();
  return (
    <div className="w-[264px] p-2">
      <div className="k-label mb-2">Token ROI · this month</div>
      <div className="flex items-baseline gap-2">
        <span className="font-mono text-[26px] font-medium tracking-tight text-ink tabular-nums">${roi.savedUsdMonth.toFixed(2)}</span>
        <span className="text-[12px] text-mute">saved</span>
      </div>
      <div className="mt-3 grid grid-cols-2 gap-px overflow-hidden rounded-[8px] bg-white/[0.05]">
        {[
          ["Efficiency", `${roi.efficiencyMultiplier.toFixed(1)}×`],
          ["Cache hits", `${roi.cacheHitPct.toFixed(0)}%`],
        ].map(([k, v]) => (
          <div key={k} className="bg-[var(--k-pop)] px-2.5 py-2">
            <div className="text-[10.5px] text-faint">{k}</div>
            <div className="font-mono text-[13px] text-ink tabular-nums">{v}</div>
          </div>
        ))}
      </div>
      <p className="mt-3 text-[11.5px] leading-relaxed text-mute">
        {roi.live
          ? "Measured from real usage on every reply this month."
          : "Starts counting with your first model reply — every request's real usage, including prompt-cache hits, feeds this meter."}
      </p>
    </div>
  );
}

function DesktopMenu() {
  const accent = useSettings((s) => s.accent);
  const anyOpen = useWindows((s) => Object.values(s.windows).some((w) => !w.minimized && !w.closing));
  // On a shared server only the owner gets a terminal.
  const terminal = !(inServer() && serverMe() && !serverMe()?.owner);
  return (
    <>
      <Item hint={`${MOD}J`} onSelect={() => useShell.getState().setDrawer(true)}>
        Ask Kestrel
      </Item>
      <Item
        onSelect={() => {
          useDocs.getState().create();
          openApp("docs");
        }}
      >
        New Doc
      </Item>
      {terminal && <Item onSelect={() => openApp("terminal")}>New Terminal</Item>}
      <Sep />
      {anyOpen && <Item onSelect={() => useWindows.getState().showHome()}>Show Today</Item>}
      <Item hint="F3" onSelect={() => useShell.getState().setExpose(true)}>
        All Windows
      </Item>
      <Item hint={`${MOD}/`} onSelect={() => useShell.getState().setShortcuts(true)}>
        Keyboard Shortcuts
      </Item>
      <Sep />
      <div className="px-2.5 pt-1 pb-1.5">
        <div className="k-label mb-2">Accent</div>
        <div className="flex gap-2">
          {ACCENT_PRESETS.map((p) => (
            <button
              key={p.hex}
              title={p.name}
              onClick={() => useSettings.getState().setAccent(p.hex)}
              className="size-[18px] rounded-full transition-transform hover:scale-110"
              style={{
                background: p.hex,
                boxShadow: accent.toUpperCase() === p.hex ? `0 0 0 2px var(--color-surface), 0 0 0 3.5px ${p.hex}` : undefined,
              }}
            />
          ))}
        </div>
      </div>
      <Sep />
      <Item onSelect={() => openApp("vault", { section: "appearance" })}>Wallpaper & Appearance…</Item>
    </>
  );
}

export function Popovers() {
  const menu = useShell((s) => s.menu);
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);

  useLayoutEffect(() => {
    if (!menu || !ref.current) return setPos(null);
    const r = ref.current.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    let left = menu.kind === "roi" ? menu.x - r.width : menu.x;
    let top = menu.y;
    left = Math.min(Math.max(6, left), vw - r.width - 6);
    if (top + r.height > vh - 6) top = Math.max(36, menu.y - r.height - 12);
    setPos({ left, top });
  }, [menu]);

  if (!menu) return null;
  return (
    <div
      className="fixed inset-0 z-[9950]"
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) useShell.getState().closeMenu();
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        useShell.getState().closeMenu();
      }}
    >
      <div
        ref={ref}
        role="menu"
        className="k-glass-strong k-shadow-pop absolute min-w-[220px] animate-k-drop rounded-[10px] p-1"
        style={{ left: pos?.left ?? menu.x, top: pos?.top ?? menu.y, visibility: pos ? "visible" : "hidden" }}
      >
        {menu.kind === "kernel" && <KernelMenu />}
        {menu.kind === "realm" && <RealmMenu />}
        {menu.kind === "roi" && <RoiCard />}
        {menu.kind === "desktop" && <DesktopMenu />}
      </div>
    </div>
  );
}
