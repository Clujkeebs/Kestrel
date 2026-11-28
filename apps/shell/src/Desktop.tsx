import { useEffect } from "react";
import { AiDrawer } from "./components/AiDrawer";
import { Dock } from "./components/Dock";
import { KestrelGlyph } from "./components/KestrelGlyph";
import { MenuBar } from "./components/MenuBar";
import { Popovers } from "./components/Popovers";
import { SpotlightPalette } from "./components/SpotlightPalette";
import { Toasts } from "./components/Toasts";
import { WallpaperCanvas } from "./components/WallpaperCanvas";
import { WidgetLayer } from "./components/WidgetLayer";
import { inSafeMode, leaveSafeMode, markHealthy } from "./lib/bootGuard";
import { needsOnboarding } from "./windows/SetupAssistant";
import { WindowManager } from "./components/WindowManager";
import { openApp } from "./lib/actions";
import { inkFor } from "./lib/color";
import {
  fetchBootInfo,
  onAppearance,
  onRules,
  onTeam,
  onApps,
  onApproval,
  onGhost,
  onSync,
  onToken,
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
import { useShortcuts } from "./lib/useShortcuts";
import { useActiveRealm, useRealms } from "./stores/realmStore";
import { useSettings } from "./stores/settingsStore";
import { useShell } from "./stores/shellStore";
import { useWindows } from "./stores/windowStore";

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
    document.documentElement.style.setProperty("--k-realm", realm.accentColor);
  }, [realm.accentColor]);
  useEffect(() => {
    document.documentElement.dataset.reduceMotion = String(reduce);
  }, [reduce]);
}

function BootVeil() {
  return (
    <div
      aria-hidden
      className="pointer-events-none absolute inset-0 z-[10000] grid place-items-center bg-wall"
      style={{ animation: "k-boot-veil 900ms ease-out both" }}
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
  // First run: the Setup Assistant opens once, on top of everything.
  useEffect(() => {
    if (needsOnboarding()) window.setTimeout(() => openApp("setup"), 900);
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
    void onTool((e) => useChat.getState().handleTool(e)).then(keep);
    void onApproval((e) => useChat.getState().handleApproval(e)).then(keep);
    void onWidgetsChanged(() => void useMutations.getState().load()).then(keep);
    void onGhost((e) => useGhostTabs.getState().handle(e)).then(keep);
    // An agent restyled the OS (set_appearance): load the validated look and apply it.
    void onAppearance(() => void useAppearance.getState().load()).then(keep);
    // The team: specialists the operator (or Kestrel) set up.
    void useTeam.getState().load();
    void onTeam(() => void useTeam.getState().load()).then(keep);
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
    void onUpdate((u) =>
      useShell
        .getState()
        .toast({ title: `Kestrel ${u.latest} is available`, body: "Vault & Settings → About → Download & verify", tone: "accent" }),
    ).then(keep);
    // The agent just forged (or changed) an app: refresh, and open the newest one.
    void onApps(
      (e) =>
        void useForge
          .getState()
          .load()
          .then((apps) => {
            if (e.open && apps[0]) openForged(apps[0].name);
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
    // First boot: open a welcoming layout. Afterwards the desktop remembers itself.
    const w = useWindows.getState();
    if (!w.seeded) {
      w.markSeeded();
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const docs = openApp("docs");
      const term = openApp("terminal");
      const dw = Math.min(860, vw * 0.52);
      const tw = Math.min(680, vw * 0.42);
      if (docs) useWindows.getState().setRect(docs, { x: Math.max(16, vw / 2 - dw - 40), y: 74, w: dw, h: Math.min(580, vh - 200) });
      if (term)
        useWindows
          .getState()
          .setRect(term, { x: Math.min(vw - tw - 16, vw / 2 + 10), y: Math.max(140, vh * 0.34), w: tw, h: Math.min(440, vh - 320) });
    }
  }, []);

  return (
    <main
      className="relative h-screen w-screen overflow-hidden select-none"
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
      {inSafeMode() ? <SafeModeBanner /> : <WidgetLayer />}
      <WindowManager />
      <MenuBar />
      {dockShown && <Dock />}
      <AiDrawer />
      <Toasts />
      <SpotlightPalette />
      <Popovers />
      <BootVeil />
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
