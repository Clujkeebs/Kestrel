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
  useShell.getState().toast({ title: `Realm · ${realm.name}`, body: "Context, memory and background tab cookies are now scoped here." });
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

export function resetDesktop() {
  useWindows.getState().closeAll();
  useShell.getState().toast({ title: "Desktop reset", body: "All windows closed. Layout memory cleared." });
}
