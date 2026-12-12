import { useCallback, useEffect, useState } from "react";
import { Plug } from "lucide-react";
import type { McpEntry } from "@kestrel/protocols";
import { hasHost, mcp } from "../lib/host";
import { openApp } from "../lib/actions";

/**
 * Connectors that stopped working, on Today: never "connected" when it isn't. A sign-in that
 * ran out gets a one-tap sign-in; anything else opens Settings → Connections.
 */
// "Not now" hides an unfinished sign-in for a week on this device (a reminder, not data).
const WEEK = 7 * 24 * 3600 * 1000;
const hiddenUntil = (name: string) => {
  try {
    return Number(localStorage.getItem(`k-conn-later:${name}`) ?? 0);
  } catch {
    return 0;
  }
};

/** "zapier" → "Zapier": connectors are stored by id, shown by name. */
const brand = (id: string) => id.charAt(0).toUpperCase() + id.slice(1);

export function ConnectorHealth() {
  const [broken, setBroken] = useState<McpEntry[]>([]);
  const load = useCallback(() => {
    void mcp
      .list()
      // Broken, or a sign-in that was started and never finished.
      .then((l) =>
        setBroken(
          l.filter(
            (m) =>
              m.config.enabled &&
              (m.state === "error" || (m.config.auth === "oauth" && m.state !== "ready")) &&
              hiddenUntil(m.config.name) < Date.now(),
          ),
        ),
      )
      .catch(() => {});
  }, []);
  useEffect(() => {
    if (!hasHost()) return;
    load();
    const t = window.setInterval(load, 120_000);
    window.addEventListener("focus", load);
    return () => {
      window.clearInterval(t);
      window.removeEventListener("focus", load);
    };
  }, [load]);
  if (broken.length === 0) return null;
  return (
    <div
      className="mb-2 rounded-[12px] bg-white/[0.035] px-3 py-2 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.08)]"
      data-testid="connector-health"
    >
      {broken.map((m) => {
        const signIn = m.error?.startsWith("needs sign-in") || m.config.auth === "oauth";
        return (
          <div key={m.config.name} className="flex items-center gap-2 py-0.5 text-[12.5px]">
            <Plug className={`size-3.5 shrink-0 ${signIn ? "text-mute" : "text-danger"}`} />
            <span className="min-w-0 flex-1 truncate text-ink">
              {signIn ? `${brand(m.config.name)}: finish signing in` : `${brand(m.config.name)} isn't working`}
            </span>
            <button
              className="h-6 shrink-0 rounded-[6px] bg-white/[0.07] px-2 text-[11.5px] text-ink hover:bg-white/[0.12]"
              onClick={() =>
                signIn
                  ? void mcp.signIn(m.config.name).then((url) => {
                      window.open(url, "_blank");
                      window.addEventListener("focus", load, { once: true });
                    })
                  : openApp("vault", { section: "connections" })
              }
            >
              {signIn ? "Sign in" : "Fix"}
            </button>
            <button
              className="h-6 shrink-0 rounded-[6px] px-2 text-[11.5px] text-faint hover:bg-white/[0.06] hover:text-ink"
              onClick={() => {
                try {
                  localStorage.setItem(`k-conn-later:${m.config.name}`, String(Date.now() + WEEK));
                } catch {
                  /* private mode: it just stays */
                }
                load();
              }}
            >
              Not now
            </button>
            <button
              className="h-6 shrink-0 rounded-[6px] px-2 text-[11.5px] text-faint hover:bg-white/[0.06] hover:text-ink"
              title={`Remove ${m.config.name}`}
              onClick={() => void mcp.remove(m.config.name).then(load)}
            >
              Remove
            </button>
          </div>
        );
      })}
    </div>
  );
}
