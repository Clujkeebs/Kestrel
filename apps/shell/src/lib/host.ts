/**
 * Host bridge. The shell runs in two hosts:
 *   - Tauri v2 (production): IPC to kestrel-core over `invoke`.
 *   - Browser preview (`pnpm dev`): no Rust; we degrade honestly.
 *
 * Every IPC call goes through here so the protocol contract in
 * @kestrel/protocols stays the only vocabulary the UI speaks.
 */
import { invoke, isTauri } from "@tauri-apps/api/core";
import { Commands, type BootInfo } from "@kestrel/protocols";

export const inTauri = (): boolean => {
  try {
    return isTauri();
  } catch {
    return false;
  }
};

const pageBootedAt = Date.now();

export async function fetchBootInfo(): Promise<BootInfo & { host: "tauri" | "browser" }> {
  if (inTauri()) {
    const info = await invoke<BootInfo>(Commands.bootInfo);
    return { ...info, host: "tauri" };
  }
  const ua = navigator.userAgent;
  const os = /Mac/.test(ua) ? "macos" : /Win/.test(ua) ? "windows" : /Linux/.test(ua) ? "linux" : "unknown";
  return {
    host: "browser",
    coreVersion: "offline",
    os,
    arch: "web",
    family: "web",
    bootedAtMs: pageBootedAt,
    uptimeMs: Date.now() - pageBootedAt,
  };
}

export const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
/** Platform-correct modifier glyph for shortcut hints. */
export const MOD = isMac ? "⌘" : "Ctrl+";
