/**
 * Imperative OS actions shared by the Dock, Spotlight, Terminal, menus and
 * keyboard shortcuts. One code path per action keeps behaviour identical
 * no matter where it is triggered from.
 */
import { APPS } from "../apps/registry";
import type { AppId } from "../apps/types";
import { hasHost, initiative } from "./host";
import { appAllowed, endSessions } from "./server";
import { useChat } from "../stores/chatStore";
import { useGhostTabs } from "../stores/ghostTabStore";
import { useRealms } from "../stores/realmStore";
import { useShell } from "../stores/shellStore";
import { selectFocusedId, useWindows } from "../stores/windowStore";

export function openApp(appId: AppId, props: Record<string, unknown> = {}): string | null {
  const app = APPS[appId];
  // Apps this account can't use on a shared server (the owner's Browser and Terminal).
  if (!appAllowed(appId)) return null;
  if (app.launch) {
    app.launch();
    return null;
  }
  useShell.getState().setExpose(false);
  return useWindows.getState().open(appId, {
    title: (props.title as string | undefined) ?? app.name,
    size: app.size,
    singleton: app.singleton,
    props,
  });
}

export function closeFocused() {
  const id = selectFocusedId(useWindows.getState());
  if (id) useWindows.getState().close(id);
}

/** Ctrl+` / Alt+`: bring the next window forward (most recently used order), like Alt+Tab. */
export function cycleWindows(back = false) {
  const st = useWindows.getState();
  const list = Object.values(st.windows)
    .filter((w) => !w.closing)
    .sort((a, b) => b.z - a.z);
  if (list.length < 2) return;
  // Forward: the window right behind the front one; back: the one at the very back.
  const next = back ? list[list.length - 1]! : list[1]!;
  st.focus(next.id);
}

/** Ctrl+Alt+←/→/↑/↓: snap the front window to a half, maximize it, or put it back. */
export function snapFocused(to: "snap-left" | "snap-right" | "maximized" | "normal") {
  const st = useWindows.getState();
  const id = selectFocusedId(st);
  if (id) st.setMode(id, to);
}

export function minimizeFocused() {
  const id = selectFocusedId(useWindows.getState());
  if (id) useWindows.getState().minimize(id);
}

export function switchRealm(slug: string) {
  const realms = useRealms.getState();
  const realm = realms.realms.find((r) => r.slug === slug);
  if (!realm || realm.slug === realms.activeSlug) return;
  realms.setActive(slug);
  useShell.getState().toast({ title: realm.name, body: "This space has its own chats, memory, apps and routines." });
}

export function switchRealmByIndex(i: number) {
  const r = useRealms.getState().realms[i];
  if (r) switchRealm(r.slug);
}

/**
 * Kill Switch. Routes through `kill_switch_trigger` so kestrel-core cancels
 * every in-flight model stream deterministically, then closes local state.
 */
export async function triggerKillSwitch() {
  useShell.getState().registerHalt();
  const tabs = useGhostTabs.getState().terminateAll();
  const streams = await useChat.getState().cancelAll();
  useShell.getState().toast({
    tone: "danger",
    title: "Stopped everything",
    body: `${streams} ${streams === 1 ? "reply" : "replies"} stopped · ${tabs} background ${tabs === 1 ? "tab" : "tabs"} closed`,
  });
}

/**
 * Lock down: for "I think someone got in". Stops every agent reply and background tab
 * (same path as the Kill Switch), pauses work on its own, then signs out every other
 * device on this account.
 * This device stays signed in so they can change the password next.
 */
export async function lockDown(): Promise<{ stopped: number; signedOut: number | null }> {
  useShell.getState().registerHalt();
  const tabs = useGhostTabs.getState().terminateAll();
  const streams = await useChat.getState().cancelAll();
  // Nothing runs on its own until they turn it back on (Home → On its own).
  let paused = false;
  if (hasHost()) {
    try {
      await initiative.set(false);
      paused = true;
    } catch {
      paused = false;
    }
  }
  let signedOut: number | null = null;
  try {
    signedOut = await endSessions();
  } catch {
    signedOut = null;
  }
  useShell.getState().toast({
    tone: "danger",
    title: "Locked down",
    body:
      signedOut === null
        ? "Everything stopped. Other devices couldn't be signed out — try again from Signed-in devices."
        : `Everything stopped${paused ? " · work on its own paused" : ""} · ${signedOut} other ${signedOut === 1 ? "device" : "devices"} signed out. Change your password next.`,
  });
  return { stopped: streams + tabs, signedOut };
}

export function resetDesktop() {
  useWindows.getState().closeAll();
  useShell.getState().toast({ title: "Desktop reset", body: "All windows closed. Layout memory cleared." });
}
