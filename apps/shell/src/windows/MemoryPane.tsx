import { useCallback, useEffect, useState } from "react";
import { Bot, Pin, PinOff, Trash2, User } from "lucide-react";
import type { MemoryItem, MemoryKind } from "@kestrel/protocols";
import { hasHost, memory } from "../lib/host";
import { relativeTime } from "../lib/time";
import { useActiveRealm } from "../stores/realmStore";
import { SemanticRecall } from "./SemanticRecall";

const KINDS: MemoryKind[] = ["fact", "preference", "note"];

/** "What Kestrel knows" — every memory in the active realm, editable by the operator. */
export function MemoryPane() {
  const realm = useActiveRealm();
  const [items, setItems] = useState<MemoryItem[] | null>(null);
  const [draft, setDraft] = useState("");
  const [kind, setKind] = useState<MemoryKind>("fact");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!hasHost()) return;
    try {
      setItems(await memory.list(realm.id));
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, [realm.id]);

  useEffect(() => {
    void load();
  }, [load]);

  const act = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <>
      <header className="mb-5">
        <h2 className="text-[17px] font-semibold tracking-[-0.015em] text-ink">Memory · {realm.name}</h2>
        <p className="mt-1 max-w-[520px] text-[12.5px] leading-relaxed text-mute">
          What Kestrel knows in this space. Pinned memories go with every message; the rest are recalled when relevant. Memory never crosses
          into other spaces.
        </p>
      </header>
      {!hasHost() ? (
        <div className="rounded-[10px] bg-accent/[0.07] px-3.5 py-3 text-[12px] text-ink/85">
          Memory lives in kestrel-core's realm database — open the desktop app to see it.
        </div>
      ) : (
        <>
          <form
            className="mb-4 flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              const text = draft.trim();
              if (!text) return;
              setDraft("");
              void act(() => memory.add(realm.id, kind, text));
            }}
          >
            <select
              value={kind}
              onChange={(e) => setKind(e.target.value as MemoryKind)}
              aria-label="Memory kind"
              className="k-input !w-[120px] capitalize"
            >
              {KINDS.map((k) => (
                <option key={k} value={k} className="bg-surface">
                  {k}
                </option>
              ))}
            </select>
            <input
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              placeholder="Teach Kestrel something — e.g. “We never sell below $20”"
              aria-label="New memory"
              maxLength={2000}
              className="k-input flex-1"
            />
            <button type="submit" disabled={!draft.trim()} className="k-btn k-btn-accent shrink-0">
              Remember
            </button>
          </form>
          {error && <div className="mb-3 rounded-[10px] bg-danger/10 px-3.5 py-2.5 text-[12px] text-danger">{error}</div>}
          <div className="overflow-hidden rounded-[12px] bg-black/20 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]">
            {items?.length === 0 && (
              <div className="px-4 py-8 text-center text-[12px] text-faint">
                Nothing yet. Tell Kestrel something worth keeping in chat, or add it above.
              </div>
            )}
            {items?.map((m, i) => (
              <div key={m.id} className={`group flex items-start gap-3 px-4 py-3 ${i ? "border-t border-white/[0.05]" : ""}`}>
                <span title={m.source === "agent" ? "Saved by Kestrel" : "Added by you"} className="mt-0.5 text-faint">
                  {m.source === "agent" ? <Bot className="size-3.5" /> : <User className="size-3.5" />}
                </span>
                <div className="min-w-0 flex-1">
                  <div className="text-[12.5px] leading-relaxed text-ink select-text">{m.content}</div>
                  <div className="mt-0.5 text-[10.5px] text-faint">
                    {m.kind} · {relativeTime(m.updatedAt)}
                    {m.pinned && <span className="ml-1.5 text-accent">· pinned</span>}
                  </div>
                </div>
                <button
                  aria-label={m.pinned ? "Unpin memory" : "Pin memory"}
                  title={m.pinned ? "Unpin" : "Pin — send with every message"}
                  onClick={() => void act(() => memory.pin(realm.id, m.id, !m.pinned))}
                  className={`grid size-7 place-items-center rounded-[7px] transition-colors hover:bg-white/[0.07] ${m.pinned ? "text-accent" : "text-faint hover:text-ink"}`}
                >
                  {m.pinned ? <PinOff className="size-3.5" /> : <Pin className="size-3.5" />}
                </button>
                <button
                  aria-label="Forget memory"
                  title="Forget"
                  onClick={() => void act(() => memory.forget(realm.id, m.id))}
                  className="grid size-7 place-items-center rounded-[7px] text-faint transition-colors hover:bg-danger/10 hover:text-danger"
                >
                  <Trash2 className="size-3.5" />
                </button>
              </div>
            ))}
          </div>
          {/* Setting up the embedder is for people who want it: tucked under Advanced. */}
          <details className="mt-2 rounded-[12px] bg-white/[0.02] px-4 py-3 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]">
            <summary className="cursor-pointer list-none text-[12.5px] font-medium text-mute select-none hover:text-ink [@media(pointer:coarse)]:py-2">
              Advanced: find memories by meaning
            </summary>
            <div className="mt-3">
              <SemanticRecall realmId={realm.id} version={items?.length ?? 0} />
            </div>
          </details>
        </>
      )}
    </>
  );
}
