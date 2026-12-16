import { useEffect, useRef, useState } from "react";
import { AiDrawer } from "./components/AiDrawer";
import { Dock } from "./components/Dock";
import { KestrelGlyph } from "./components/KestrelGlyph";
import { MenuBar } from "./components/MenuBar";
import { Popovers } from "./components/Popovers";
import { SpotlightPalette } from "./components/SpotlightPalette";
import { Toasts } from "./components/Toasts";
import { WallpaperCanvas } from "./components/WallpaperCanvas";
import { WidgetLayer } from "./components/WidgetLayer";
import { ShortcutsSheet } from "./components/ShortcutsSheet";
import { TodayPanel } from "./components/TodayPanel";
import { inSafeMode, leaveSafeMode, markHealthy } from "./lib/bootGuard";
import { markOnboardingDone, Onboarding, onboardingDone } from "./components/Onboarding";
import { onboarding as onboardingApi } from "./lib/host";
import { WindowManager } from "./components/WindowManager";
import { inkFor } from "./lib/color";
import {
  fetchBootInfo,
  onAppearance,
  onRules,
  onTeam,
  onRealms,
  onApps,
  onApproval,
  onGhost,
  onSync,
  onToken,
  sendTimezone,
  onUpdate,
  onTool,
  onWidgetsChanged,
} from "./lib/host";
import { useGhostTabs } from "./stores/ghostTabStore";
import { useMutations } from "./stores/mutationStore";
import { openForged, useForge } from "./stores/forgeStore";
import { useChat } from "./stores/chatStore";
import { useDocs } from "./stores/docsStore";
import { useAppearance } from "./stores/appearanceStore";
import { useTeam } from "./stores/teamStore";
import { useVault } from "./stores/vaultStore";
import { openApp } from "./lib/actions";
import { useShortcuts } from "./lib/useShortcuts";
import { useActiveRealm, useRealms } from "./stores/realmStore";
import { useSettings } from "./stores/settingsStore";
import { useShell } from "./stores/shellStore";
import { useWindows } from "./stores/windowStore";
import { preloadApps } from "./apps/registry";
import { ConnectionBanner } from "./components/ConnectionBanner";

/** Push the live accent + realm color into CSS custom properties. */
function useThemeVars() {
  const accent = useSettings((s) => s.accent);
  const reduce = useSettings((s) => s.reduceMotion);
  const realm = useActiveRealm();
  useEffect(() => {
    const root = document.documentElement;
    root.style.setProperty("--k-accent", accent);
    root.style.setProperty("--k-accent-ink", inkFor(accent));
  }, [accent]);
  useEffect(() => {
    // A space still on the default color has none of its own: it follows the theme's accent.
    const own = realm.accentColor && realm.accentColor.toUpperCase() !== "#FF5500";
    document.documentElement.style.setProperty("--k-realm", own ? realm.accentColor : "var(--k-accent)");
  }, [realm.accentColor]);
  useEffect(() => {
    document.documentElement.dataset.reduceMotion = String(reduce);
  }, [reduce]);
}

function BootVeil() {
  // Gone once it has faded: an invisible full-screen layer (with a blur inside) above
  // everything still costs every frame for the rest of the session.
  const [done, setDone] = useState(false);
  useEffect(() => {
    const t = window.setTimeout(() => setDone(true), 2000);
    return () => window.clearTimeout(t);
  }, []);
  if (done) return null;
  return (
    <div
      aria-hidden
      className="pointer-events-none absolute inset-0 z-[10000] grid place-items-center bg-wall"
      style={{ animation: "k-boot-veil 900ms ease-out both" }}
      onAnimationEnd={(e) => {
        if (e.target === e.currentTarget) setDone(true);
      }}
    >
      <div style={{ animation: "k-boot-glyph 820ms var(--ease-out-quint) both" }} className="relative">
        <div className="absolute inset-0 rounded-full bg-accent/30 blur-2xl" />
        <KestrelGlyph size={56} className="relative text-accent" />
      </div>
    </div>
  );
}

export function Desktop() {
  const dockShown = useAppearance((s) => s.appearance.dock !== "hidden");
  useEffect(markHealthy, []);
  // Apps load on first open; fetch them quietly once the desktop is up.
  useEffect(() => {
    const t = window.setTimeout(preloadApps, 1200);
    return () => window.clearTimeout(t);
  }, []);
  // First run: a conversation with the setup guide, full screen, before the desktop.
  const [onboarding, setOnboarding] = useState(() => !onboardingDone());
  // Read from the event handlers below, which are set up once.
  const onboardingRef = useRef(onboarding);
  onboardingRef.current = onboarding;
  // A new browser or iPad: ask the server whether this account is already set up.
  useEffect(() => {
    if (!onboarding) return;
    void onboardingApi.state().then((done) => {
      if (done) {
        markOnboardingDone();
        setOnboarding(false);
      }
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useThemeVars();
  useShortcuts();

  // Background failures surface as a toast instead of silently breaking things.
  useEffect(() => {
    let last = 0;
    const report = (msg: string) => {
      if (Date.now() - last < 3000) return; // never spam
      last = Date.now();
      useShell.getState().toast({ tone: "danger", title: "Something went wrong in the background", body: msg.slice(0, 160) });
    };
    const onErr = (e: ErrorEvent) => report(e.message || "Unknown error");
    const onRej = (e: PromiseRejectionEvent) => report(e.reason instanceof Error ? e.reason.message : String(e.reason));
    window.addEventListener("error", onErr);
    window.addEventListener("unhandledrejection", onRej);
    return () => {
      window.removeEventListener("error", onErr);
      window.removeEventListener("unhandledrejection", onRej);
    };
  }, []);

  // One global subscription routes every streamed token to its chat bubble.
  useEffect(() => {
    let off: (() => void) | undefined;
    let dead = false;
    const offs: (() => void)[] = [];
    const keep = (u: () => void) => (dead ? u() : offs.push(u));
    void onToken((e) => useChat.getState().handleToken(e)).then(keep);
    void sendTimezone();
    void onTool((e) => {
      useChat.getState().handleTool(e);
      // "Open Depop in the Browser": the agent's open_in_browser step brings the Browser up.
      const url = e.name === "open_in_browser" && e.status === "done" ? e.output?.split("\n")[0]?.trim() : "";
      if (url && /^https?:\/\//i.test(url)) openApp("browser", { goto: url, gotoAt: Date.now() });
    }).then(keep);
    void onApproval((e) => useChat.getState().handleApproval(e)).then(keep);
    void onWidgetsChanged(() => void useMutations.getState().load()).then(keep);
    void onGhost((e) => useGhostTabs.getState().handle(e)).then(keep);
    // An agent restyled the OS (set_appearance): load the validated look and apply it.
    void onAppearance(() => void useAppearance.getState().load()).then(keep);
    // The team: specialists the operator (or Kestrel) set up.
    void useTeam.getState().load();
    void onTeam(() => void useTeam.getState().load()).then(keep);
    void onRealms(() => void useRealms.getState().syncFromCore()).then(keep);
    // An agent drafted a rule card: it does nothing until the operator approves it.
    void onRules(() =>
      useShell
        .getState()
        .toast({ title: "A rule card is waiting for you", body: "Settings → Rules: approve or discard it", tone: "accent" }),
    ).then(keep);
    void useAppearance.getState().load();
    // Background sync (every 5 min) can bring in realms from other devices.
    void onSync((o) => {
      if (o.merged.realms || o.merged.deleted) void useRealms.getState().syncFromCore();
      if (o.merged.apps || o.merged.deleted) void useForge.getState().load();
    }).then(keep);
    void useMutations.getState().load();
    void useForge.getState().load();
    // The event stream dropped and came back, or setup just finished: load it all again.
    const resync = () => {
      void useMutations.getState().load();
      void useForge.getState().load();
      void useAppearance.getState().load();
      void useTeam.getState().load();
      void useRealms.getState().syncFromCore();
    };
    window.addEventListener("kestrel:resync", resync);
    offs.push(() => window.removeEventListener("kestrel:resync", resync));
    void onUpdate((u) =>
      useShell
        .getState()
        .toast({ title: `Kestrel ${u.latest} is available`, body: "Settings → About → Download & verify", tone: "accent" }),
    ).then(keep);
    // The agent just forged (or changed) an app: refresh, and open the newest one.
    void onApps(
      (e) =>
        void useForge
          .getState()
          .load()
          .then((apps) => {
            if (!e.open || !apps[0]) return;
            const id = openForged(apps[0].name);
            // Built during setup: keep it in the dock, one click away, so setup ends on an uncovered Today.
            if (onboardingRef.current && id) useWindows.getState().minimize(id);
          }),
    ).then(keep);
    off = () => offs.forEach((u) => u());
    void useVault.getState().refresh();
    return () => {
      dead = true;
      off?.();
    };
  }, []);

  // Realms + their transcripts come from kestrel-core's SQLite store.
  const activeRealm = useActiveRealm();
  useEffect(() => {
    void useRealms.getState().syncFromCore();
    void useDocs.getState().syncFromCore();
  }, []);
  useEffect(() => {
    void useChat.getState().loadHistory(activeRealm.slug, activeRealm.id);
  }, [activeRealm.slug, activeRealm.id]);

  useEffect(() => {
    void fetchBootInfo().then((b) => useShell.getState().setBootInfo(b));
    // First boot starts clean — no preset windows. The setup guide builds the desktop,
    // and from then on it remembers itself.
    const w = useWindows.getState();
    if (!w.seeded) w.markSeeded();
  }, []);

  // Rotating an iPad or resizing the window re-fits every window (full screen on touch).
  useEffect(() => {
    let t = 0;
    const on = () => {
      window.clearTimeout(t);
      t = window.setTimeout(() => useWindows.getState().fitToScreen(), 150);
    };
    window.addEventListener("resize", on);
    return () => {
      window.removeEventListener("resize", on);
      window.clearTimeout(t);
    };
  }, []);

  return (
    <main
      // overflow: clip, not hidden: a "hidden" box can still be scrolled when something near
      // the screen edge gets focus, which slid the whole desktop sideways.
      className="relative h-screen w-screen overflow-hidden [overflow:clip] select-none"
      onScroll={(e) => {
        e.currentTarget.scrollLeft = 0;
        e.currentTarget.scrollTop = 0;
      }}
      onContextMenu={(e) => {
        const t = e.target as HTMLElement;
        if (t.closest("input, textarea, [contenteditable=true]")) return;
        e.preventDefault();
        if (!t.closest("[role=dialog], header, nav, aside")) {
          useShell.getState().openMenu({ kind: "desktop", x: e.clientX, y: e.clientY });
        }
      }}
    >
      <WallpaperCanvas />
      <div className="pointer-events-none absolute inset-0 z-[1]">
        <TodayPanel />
      </div>
      {inSafeMode() ? <SafeModeBanner /> : <WidgetLayer />}
      <WindowManager />
      <MenuBar />
      <ConnectionBanner />
      {dockShown && <Dock />}
      <AiDrawer />
      <Toasts />
      <ShortcutsSheet />
      <SpotlightPalette />
      <Popovers />
      <BootVeil />
      {onboarding && <Onboarding onDone={() => setOnboarding(false)} />}
    </main>
  );
}

/** Shown instead of desktop widgets after repeated failed starts. */
function SafeModeBanner() {
  return (
    <div
      role="status"
      className="k-glass k-shadow-pop fixed top-[44px] left-1/2 z-[5] flex -translate-x-1/2 items-center gap-3 rounded-[12px] px-4 py-2.5 text-[12.5px]"
    >
      <span className="size-2 rounded-full bg-accent" />
      <span className="text-ink">Safe Mode</span>
      <span className="text-mute">Kestrel didn't start cleanly 3 times, so the window layout was reset and desktop widgets are off.</span>
      <button className="k-btn !h-7 !text-[11.5px]" onClick={leaveSafeMode}>
        Leave Safe Mode
      </button>
    </div>
  );
}
