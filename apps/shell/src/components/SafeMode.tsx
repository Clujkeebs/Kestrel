import { KestrelGlyph } from "./KestrelGlyph";

/** Layout-only stores. Clearing them can never lose docs, realms or keys. */
const LAYOUT_KEYS = ["kestrel.windows", "kestrel.windows.phone", "kestrel.windows.tablet"];

/**
 * Last line of defence: if the desktop itself fails to render, show a calm
 * recovery screen instead of a blank window. Deliberately dependency-free.
 */
export function SafeMode({ error }: { error: Error }) {
  const reload = () => window.location.reload();
  const resetLayout = () => {
    try {
      LAYOUT_KEYS.forEach((k) => localStorage.removeItem(k));
    } catch {
      /* storage blocked — reload anyway */
    }
    reload();
  };
  return (
    <div className="grid h-screen w-screen place-items-center bg-wall px-6 text-center">
      <div className="max-w-[460px]">
        <KestrelGlyph size={44} className="mx-auto text-accent" />
        <h1 className="mt-6 text-[20px] font-semibold tracking-[-0.02em] text-ink">Kestrel recovered from a crash</h1>
        <p className="mt-2 text-[13px] leading-relaxed text-mute">
          Something in the desktop failed to start. Your docs, realms and keys are untouched. Reload, or reset the window layout if it keeps
          happening.
        </p>
        <code className="mt-4 block truncate rounded-[8px] bg-black/40 px-3 py-2 font-mono text-[11.5px] text-faint">{error.message}</code>
        <div className="mt-5 flex justify-center gap-2">
          <button className="k-btn k-btn-accent" onClick={reload}>
            Reload
          </button>
          <button className="k-btn" onClick={resetLayout}>
            Reset window layout
          </button>
        </div>
      </div>
    </div>
  );
}
