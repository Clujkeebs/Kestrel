import { useEffect } from "react";
import { closeFocused, cycleWindows, minimizeFocused, openApp, snapFocused, switchRealmByIndex } from "./actions";
import { isMac } from "./host";
import { useShell } from "../stores/shellStore";

/** Global OS keyboard map. Windows handle their own local keys. */
export function useShortcuts() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = isMac ? e.metaKey : e.ctrlKey;
      const shell = useShell.getState();
      const k = e.key.toLowerCase();
      // Inside a real terminal (non-mac) only Ctrl+Shift+letter is ours; plain Ctrl belongs to the shell.
      const inShell = !isMac && (e.target as HTMLElement | null)?.closest?.(".xterm") != null;
      if (inShell && mod && !e.shiftKey) return;

      if ((mod && k === "k") || (e.ctrlKey && e.code === "Space")) {
        e.preventDefault();
        shell.toggleSpotlight();
      } else if ((e.ctrlKey || e.altKey) && (e.code === "Backquote" || e.key === "`")) {
        // Switch windows (Alt+Tab itself belongs to the computer the browser runs on).
        e.preventDefault();
        cycleWindows(e.shiftKey);
      } else if (e.ctrlKey && e.altKey && ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(e.key)) {
        e.preventDefault();
        snapFocused(
          e.key === "ArrowLeft" ? "snap-left" : e.key === "ArrowRight" ? "snap-right" : e.key === "ArrowUp" ? "maximized" : "normal",
        );
      } else if (mod && (e.key === "/" || e.code === "Slash")) {
        e.preventDefault();
        shell.setShortcuts(!shell.shortcutsOpen);
      } else if (mod && k === "j") {
        e.preventDefault();
        shell.toggleDrawer();
      } else if (mod && (k === "," || e.code === "Comma")) {
        e.preventDefault();
        openApp("vault", { section: "appearance" });
      } else if (e.key === "F3" || (e.ctrlKey && !e.altKey && e.key === "ArrowUp")) {
        e.preventDefault();
        shell.setExpose(!shell.exposeOpen);
      } else if (mod && /^[1-9]$/.test(e.key)) {
        e.preventDefault();
        switchRealmByIndex(Number(e.key) - 1);
      } else if (mod && k === "w") {
        e.preventDefault();
        closeFocused();
      } else if (mod && k === "m") {
        e.preventDefault();
        minimizeFocused();
      } else if (e.key === "Escape") {
        if (shell.shortcutsOpen) shell.setShortcuts(false);
        else if (shell.menu) shell.closeMenu();
        else if (shell.spotlightOpen) shell.setSpotlight(false);
        else if (shell.exposeOpen) shell.setExpose(false);
        else if (shell.drawerOpen) shell.setDrawer(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}
