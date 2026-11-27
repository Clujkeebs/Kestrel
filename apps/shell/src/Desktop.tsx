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
import { WindowManager } from "./components/WindowManager";
import { openApp } from "./lib/actions";
import { inkFor } from "./lib/color";
import { fetchBootInfo } from "./lib/host";
import { useShortcuts } from "./lib/useShortcuts";
import { useActiveRealm } from "./stores/realmStore";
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
  useThemeVars();
  useShortcuts();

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
      <WidgetLayer />
      <WindowManager />
      <MenuBar />
      <Dock />
      <AiDrawer />
      <Toasts />
      <SpotlightPalette />
      <Popovers />
      <BootVeil />
    </main>
  );
}
