import { X } from "lucide-react";
import { isMac } from "../lib/host";
import { useShell } from "../stores/shellStore";

const MOD = isMac ? "⌘" : "Ctrl";

const GROUPS: { title: string; keys: [string, string][] }[] = [
  {
    title: "Everywhere",
    keys: [
      [`${MOD} K  ·  Ctrl Space`, "Search: apps, files, chats"],
      [`${MOD} J`, "Open or close the chat"],
      [`${MOD} /`, "These shortcuts"],
      [`${MOD} ,`, "Settings"],
      [`${MOD} 1–9`, "Switch space"],
      ["Esc", "Close what's on top"],
    ],
  },
  {
    title: "Windows",
    keys: [
      ["Ctrl `  ·  Alt `", "Next window (add Shift to go back)"],
      ["F3  ·  Ctrl ↑", "See all windows"],
      ["Ctrl Alt ←  /  →", "Snap to the left or right half"],
      ["Ctrl Alt ↑", "Fill the screen"],
      ["Ctrl Alt ↓", "Back to its own size"],
      [`${MOD} M`, "Minimize"],
      [`${MOD} W`, "Close"],
      ["Double-click title", "Fill the screen or restore"],
      ["Drag to an edge", "Snap; drag to the top to fill"],
    ],
  },
];

/** Ctrl+/: every keyboard shortcut on one sheet (also in Spotlight as "Keyboard shortcuts"). */
export function ShortcutsSheet() {
  const open = useShell((s) => s.shortcutsOpen);
  if (!open) return null;
  const close = () => useShell.getState().setShortcuts(false);
  return (
    <div className="absolute inset-0 z-[9600] grid animate-k-fade place-items-center bg-black/55" onClick={close}>
      <div
        role="dialog"
        aria-label="Keyboard shortcuts"
        className="k-glass-strong k-shadow-pop w-[min(560px,calc(100vw-32px))] rounded-[16px] p-6"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="mb-4 flex items-center justify-between">
          <h2 className="text-[17px] font-semibold tracking-[-0.01em] text-ink">Keyboard shortcuts</h2>
          <button
            aria-label="Close"
            onClick={close}
            className="grid size-8 place-items-center rounded-[8px] text-faint hover:bg-white/[0.07] hover:text-ink"
          >
            <X className="size-4" />
          </button>
        </div>
        <div className="grid gap-5 sm:grid-cols-2">
          {GROUPS.map((g) => (
            <div key={g.title}>
              <div className="k-label mb-2">{g.title}</div>
              <ul className="space-y-1.5">
                {g.keys.map(([k, what]) => (
                  <li key={k} className="flex items-baseline justify-between gap-3 text-[12.5px]">
                    <span className="text-mute">{what}</span>
                    <kbd className="shrink-0 rounded-[6px] bg-white/[0.07] px-1.5 py-0.5 font-sans text-[11.5px] text-ink shadow-[inset_0_-1px_0_rgb(255_255_255/0.06)]">
                      {k}
                    </kbd>
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
