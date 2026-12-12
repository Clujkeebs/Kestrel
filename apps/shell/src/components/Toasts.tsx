import { X } from "lucide-react";
import { useShell } from "../stores/shellStore";

export function Toasts() {
  const toasts = useShell((s) => s.toasts);
  const drawer = useShell((s) => s.drawerOpen);
  return (
    <div
      className="pointer-events-none absolute top-[40px] z-[9900] flex w-[340px] flex-col gap-2 transition-[right] duration-300 ease-out-quint"
      style={{ right: drawer ? 420 : 12 }}
      aria-live="polite"
    >
      {toasts.map((t) => (
        <div
          key={t.id}
          role="status"
          className="k-glass-strong k-shadow-pop pointer-events-auto relative flex animate-k-pop gap-3 overflow-hidden rounded-[12px] py-3 pr-3 pl-4"
        >
          <span
            className={`absolute top-3 bottom-3 left-0 w-[2px] rounded-full ${
              t.tone === "danger" ? "bg-danger" : t.tone === "accent" ? "bg-accent" : "bg-white/25"
            }`}
          />
          <div className="min-w-0 flex-1">
            <div className={`text-[12.5px] font-semibold ${t.tone === "danger" ? "text-danger" : "text-ink"}`}>{t.title}</div>
            {t.body && <div className="mt-0.5 text-[12px] leading-snug text-mute">{t.body}</div>}
          </div>
          {t.action && (
            <button
              onClick={() => {
                t.action!.run();
                useShell.getState().dismissToast(t.id);
              }}
              className="k-btn shrink-0 self-center !h-7 !text-[12px] [@media(pointer:coarse)]:!h-10"
            >
              {t.action.label}
            </button>
          )}
          <button
            aria-label="Dismiss"
            onClick={() => useShell.getState().dismissToast(t.id)}
            className="grid size-5 shrink-0 place-items-center rounded-[5px] text-faint hover:bg-white/[0.08] hover:text-ink"
          >
            <X className="size-3" />
          </button>
        </div>
      ))}
    </div>
  );
}
