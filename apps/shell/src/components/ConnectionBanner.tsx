import { useEffect, useState } from "react";
import { inServer } from "../lib/host";

/**
 * Kestrel on a server restarts for about a minute when it's updated. Say so, plainly, while it's
 * away; when it's back after a long gap, offer a reload so the new version's screens load.
 */
export function ConnectionBanner() {
  const [offline, setOffline] = useState(false);
  const [updated, setUpdated] = useState(false);
  useEffect(() => {
    if (!inServer()) return;
    const on = (e: Event) => {
      const d = (e as CustomEvent<{ offline: boolean; away?: number }>).detail;
      setOffline(d.offline);
      if (!d.offline && (d.away ?? 0) > 15_000) setUpdated(true);
    };
    window.addEventListener("kestrel:connection", on);
    return () => window.removeEventListener("kestrel:connection", on);
  }, []);
  if (!offline && !updated) return null;
  return (
    <div
      role="status"
      data-testid="connection-banner"
      className="k-glass-strong k-shadow-pop fixed top-10 left-1/2 z-[90] flex -translate-x-1/2 items-center gap-3 rounded-full px-4 py-1.5 text-[12.5px] text-ink"
    >
      {offline ? (
        <>
          <span className="size-1.5 animate-pulse rounded-full bg-accent" />
          Kestrel is updating or the connection dropped. Reconnecting…
        </>
      ) : (
        <>
          Kestrel was updated.
          <button className="k-btn k-btn-accent !h-6 !text-[11.5px]" onClick={() => window.location.reload()}>
            Reload
          </button>
          <button className="text-[11.5px] text-faint hover:text-ink" onClick={() => setUpdated(false)}>
            Later
          </button>
        </>
      )}
    </div>
  );
}
