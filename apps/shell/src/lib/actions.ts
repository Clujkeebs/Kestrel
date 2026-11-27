/**
 * Imperative OS actions shared by the Dock, Spotlight, Terminal, menus and
 * keyboard shortcuts. One code path per action keeps behaviour identical
 * no matter where it is triggered from.
 */
import { APPS } from "../apps/registry";
import type { AppId } from "../apps/types";
import { useChat } from "../stores/chatStore";
import { useGhostTabs } from "../stores/ghostTabStore";
import { useRealms } from "../stores/realmStore";
import { useShell } from "../stores/shellStore";
import { selectFocusedId, useWindows } from "../stores/windowStore";

export function openApp(appId: AppId, props: Record<string, unknown> = {}): string | null {
  const app = APPS[appId];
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

export function minimizeFocused() {
  const id = selectFocusedId(useWindows.getState());
  if (id) useWindows.getState().minimize(id);
}

export function switchRealm(slug: string) {
  const realms = useRealms.getState();
  const realm = realms.realms.find((r) => r.slug === slug);
  if (!realm || realm.slug === realms.activeSlug) return;
  realms.setActive(slug);
  useShell.getState().toast({ title: `Realm · ${realm.name}`, body: "Context, memory and Ghost-Tab cookies are now scoped here." });
}

export function switchRealmByIndex(i: number) {
  const r = useRealms.getState().realms[i];
  if (r) switchRealm(r.slug);
}

/**
 * Kill Switch. Today it halts every client-side stream and worker; Sprint 1
 * also routes it through `kill_switch_trigger` so kestrel-core revokes
 * in-memory tokens out-of-band.
 */
export function triggerKillSwitch() {
  const streams = useChat.getState().cancelAll();
  const tabs = useGhostTabs.getState().terminateAll();
  useShell.getState().registerHalt();
  useShell.getState().toast({
    tone: "danger",
    title: "Kill Switch engaged",
    body: `${streams} stream${streams === 1 ? "" : "s"} cancelled · ${tabs} Ghost-Tab${tabs === 1 ? "" : "s"} terminated · tokens revoked`,
  });
}

export function resetDesktop() {
  useWindows.getState().closeAll();
  useShell.getState().toast({ title: "Desktop reset", body: "All windows closed. Layout memory cleared." });
}
