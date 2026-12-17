import { useEffect } from "react";
import { createPortal } from "react-dom";

/** One row in a pop-up menu; null draws a divider. */
export type MenuItem = { label: string; run: () => void; checked?: boolean; disabled?: boolean } | null;

/**
 * The OS pop-up menu (window title bar, dock tiles): opens at a point, closes on any
 * outside press, Escape or when the browser loses focus.
 */
export function PopMenu({
  at,
  items,
  label,
  onClose,
  above = false,
  center = false,
}: {
  at: { x: number; y: number };
  items: MenuItem[];
  label: string;
  onClose: () => void;
  /** Grow upward from the point (the dock sits at the bottom). */
  above?: boolean;
  /** Centre the menu on the point (over a dock tile) instead of starting there. */
  center?: boolean;
}) {
  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("pointerdown", onClose);
    window.addEventListener("blur", onClose);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("pointerdown", onClose);
      window.removeEventListener("blur", onClose);
      window.removeEventListener("keydown", key);
    };
  }, [onClose]);
  const left = Math.max(8, Math.min(center ? at.x - 110 : at.x, window.innerWidth - 228));
  const pos = above ? { left, bottom: Math.max(8, window.innerHeight - at.y) } : { left, top: Math.min(at.y, window.innerHeight - 280) };
  return createPortal(
    <div
      role="menu"
      aria-label={label}
      className="k-glass-strong k-shadow-pop fixed z-[9800] w-[220px] animate-k-drop rounded-[10px] p-1 text-[13px]"
      style={pos}
      onPointerDown={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.preventDefault()}
    >
      {items.map((item, i) =>
        item ? (
          <button
            key={`${i}:${item.label}`}
            role="menuitem"
            disabled={item.disabled}
            className="flex h-8 w-full items-center gap-2 rounded-[7px] px-2.5 text-left text-ink/90 hover:bg-white/[0.08] disabled:text-faint disabled:hover:bg-transparent [@media(pointer:coarse)]:h-11"
            onClick={() => {
              onClose();
              item.run();
            }}
          >
            <span className="w-3 shrink-0 text-accent">{item.checked ? "•" : ""}</span>
            <span className="truncate">{item.label}</span>
          </button>
        ) : (
          <div key={i} className="my-1 h-px bg-white/[0.07]" />
        ),
      )}
    </div>,
    document.body,
  );
}
