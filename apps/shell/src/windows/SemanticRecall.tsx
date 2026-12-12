import { useCallback, useEffect, useState } from "react";
import { Sparkles } from "lucide-react";
import type { EmbedProvider, SemanticStatus } from "@kestrel/protocols";
import { semantic } from "../lib/host";

const OPTIONS: { id: EmbedProvider; label: string; note: string }[] = [
  { id: "off", label: "Off", note: "Finds memories by their words. Nothing is sent anywhere." },
  {
    id: "ollama",
    label: "Ollama · local",
    note: "nomic-embed-text on this machine. $0 and private — run `ollama pull nomic-embed-text` once.",
  },
  { id: "openai", label: "OpenAI", note: "text-embedding-3-small with your key. Memory text is sent to OpenAI to be embedded." },
  { id: "google", label: "Google", note: "gemini-embedding-001 with your key. Memory text is sent to Google to be embedded." },
];

/** Opt-in semantic recall: embeddings fused with BM25, so "minimum price" finds "never list below $20". */
export function SemanticRecall({ realmId, version }: { realmId: string; version: number }) {
  const [status, setStatus] = useState<SemanticStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setStatus(await semantic.status(realmId));
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, [realmId]);

  useEffect(() => {
    void load();
  }, [load, version]);

  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const current = status?.provider ?? "off";
  const opt = OPTIONS.find((o) => o.id === current) ?? OPTIONS[0]!;
  return (
    <div className="mt-6">
      <div className="k-label mb-2 flex items-center gap-1.5">
        <Sparkles className="size-3 text-accent" strokeWidth={2} /> Find memories by meaning
      </div>
      <div className="mb-2 flex flex-wrap items-center gap-2">
        <select
          aria-label="Semantic recall provider"
          className="k-input !w-[180px]"
          value={current}
          disabled={busy}
          onChange={(e) => void run(() => semantic.set(e.target.value as EmbedProvider))}
        >
          {OPTIONS.map((o) => (
            <option key={o.id} value={o.id} className="bg-surface">
              {o.label}
            </option>
          ))}
        </select>
        {current !== "off" && status && (
          <>
            <span className="text-[12px] text-mute" data-testid="semantic-indexed">
              {status.indexed} of {status.total} memories indexed
            </span>
            {status.indexed < status.total && (
              <button className="k-btn !h-7 !text-[11.5px]" disabled={busy} onClick={() => void run(() => semantic.index(realmId))}>
                Index now
              </button>
            )}
          </>
        )}
      </div>
      <p className="max-w-[540px] text-[11.5px] leading-relaxed text-faint">
        {opt.note} New memories are indexed automatically as you chat; if the embedder is slow or offline, Kestrel quietly falls back to
        keyword recall.
      </p>
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </div>
  );
}
