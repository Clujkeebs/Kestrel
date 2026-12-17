import type { FromFrame } from "../widget-host/protocol";

type KeyMsg = Extract<FromFrame, { type: "key" }>;

/**
 * A focused sandbox frame swallows keystrokes, so it forwards OS shortcuts
 * (modifier combos, F3) to us. Re-dispatch them to the one global shortcut
 * handler — but only while that frame really has focus, so a background
 * widget can't fake shortcuts.
 */
export function forwardFrameKey(frame: HTMLIFrameElement | null, m: KeyMsg) {
  if (!frame || document.activeElement !== frame) return;
  if (typeof m.key !== "string" || m.key.length > 16 || typeof m.code !== "string" || m.code.length > 24) return;
  if (!(m.ctrl || m.meta || m.key === "F3")) return;
  window.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: m.key,
      code: m.code,
      ctrlKey: !!m.ctrl,
      metaKey: !!m.meta,
      shiftKey: !!m.shift,
      altKey: !!m.alt,
      bubbles: true,
      cancelable: true,
    }),
  );
}
