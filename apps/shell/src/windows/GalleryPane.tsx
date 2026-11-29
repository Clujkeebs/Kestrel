import { useCallback, useEffect, useState } from "react";
import { Download, LoaderCircle, Share2 } from "lucide-react";
import type { SeedPlan } from "@kestrel/protocols";
import { inServer, seeds } from "../lib/host";
import { STARTERS } from "../lib/starters";
import { serverMe } from "../lib/server";
import { useMutations } from "../stores/mutationStore";
import { useRealms } from "../stores/realmStore";

interface Setup {
  id: string;
  title: string;
  blurb: string;
  author: string;
  counts: Record<string, number>;
  installs: number;
  createdAt: number;
  mine: boolean;
  added: boolean;
}

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

async function api<T>(path: string, body?: unknown): Promise<T> {
  const res = await fetch(path, {
    method: body === undefined ? "GET" : "POST",
    credentials: "same-origin",
    headers: { "X-Kestrel": "1", ...(body === undefined ? {} : { "Content-Type": "application/json" }) },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json = (await res.json().catch(() => ({}))) as T & { error?: string };
  if (!res.ok) throw new Error(json.error ?? `Error ${res.status}`);
  return json;
}

const NOUN: Record<string, [string, string]> = {
  realms: ["space", "spaces"],
  widgets: ["widget", "widgets"],
  apps: ["app", "apps"],
  recipes: ["web routine", "web routines"],
  team: ["agent", "agents"],
  rules: ["rule", "rules"],
};
const countLine = (c: Record<string, number>) =>
  Object.entries(c)
    .map(([k, n]) => `${n} ${(NOUN[k] ?? [k, k])[n === 1 ? 0 : 1]}`)
    .join(" · ");

function planLines(p: SeedPlan): string[] {
  return [
    p.realms.length ? `Spaces: ${p.realms.join(", ")}` : "",
    p.widgets.length ? `Widgets: ${p.widgets.join(", ")}` : "",
    p.apps.length ? `Apps: ${p.apps.join(", ")}` : "",
    p.recipes.length ? `Web routines: ${p.recipes.join(", ")}` : "",
    p.team?.length ? `Agents: ${p.team.join(", ")}` : "",
    p.rules?.length ? `Rules (as drafts to approve): ${p.rules.join(", ")}` : "",
    p.skipped.length ? `Skipped: ${p.skipped.join("; ")}` : "",
  ].filter(Boolean);
}

/**
 * Setups people on this Kestrel server have shared. Installing only adds things — nothing
 * you have is changed — and rules arrive as drafts you approve. Shared setups never include
 * chats, memory, files, keys, passwords or logins.
 */
export function GalleryPane() {
  const [list, setList] = useState<Setup[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [plan, setPlan] = useState<SeedPlan | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [sharing, setSharing] = useState(false);
  const [title, setTitle] = useState("");
  const [blurb, setBlurb] = useState("");
  const [author, setAuthor] = useState(() => (serverMe()?.username ?? "").split("@")[0] ?? "");
  // Which Kestrel starters this account added (a convenience so the button says "Added").
  const starterKey = `kestrel.starters:${serverMe()?.username ?? ""}`;
  const [addedStarters, setAddedStarters] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(starterKey) ?? "[]") as string[];
    } catch {
      return [];
    }
  });
  const markStarter = (name: string) => {
    const next = [...addedStarters, name];
    setAddedStarters(next);
    try {
      localStorage.setItem(starterKey, JSON.stringify(next));
    } catch {
      /* storage blocked: the button just won't remember */
    }
  };

  const load = useCallback(async () => {
    try {
      setList((await api<{ setups: Setup[] }>("/v1/gallery")).setups);
    } catch (e) {
      setError(msg(e));
    }
  }, []);
  useEffect(() => void load(), [load]);

  const act = async (key: string, fn: () => Promise<void>) => {
    setBusy(key);
    setError(null);
    setNote(null);
    try {
      await fn();
    } catch (e) {
      setError(msg(e));
    } finally {
      setBusy(null);
    }
  };

  const preview = (id: string) =>
    act(id, async () => {
      if (open === id) return setOpen(null);
      setPlan((await api<{ plan: SeedPlan }>(`/v1/gallery/${id}/preview`, {})).plan);
      setOpen(id);
    });

  const install = (s: Setup) =>
    act(s.id, async () => {
      const p = (await api<{ plan: SeedPlan }>(`/v1/gallery/${s.id}/install`, {})).plan;
      await useRealms.getState().syncFromCore();
      await useMutations.getState().load();
      const n = p.realms.length + p.widgets.length + p.apps.length + p.recipes.length + (p.team?.length ?? 0) + (p.rules?.length ?? 0);
      setNote(
        n
          ? `Added ${s.title}: ${planLines(p)
              .filter((l) => !l.startsWith("Skipped"))
              .join(" · ")}`
          : "You already had everything in it.",
      );
      setOpen(null);
      await load();
    });

  const publish = () =>
    act("publish", async () => {
      await api("/v1/gallery/publish", { title, blurb, author });
      setSharing(false);
      setTitle("");
      setBlurb("");
      setNote("Shared. Everyone on this Kestrel can install it now.");
      await load();
    });

  if (!inServer()) {
    return (
      <div>
        <h2 className="text-[18px] font-semibold tracking-[-0.015em] text-ink">Gallery</h2>
        <p className="mt-1 text-[12.5px] text-mute">
          The gallery lives on Kestrel servers. On this computer, share setups as .seed files in Seeds.
        </p>
      </div>
    );
  }

  return (
    <div data-testid="gallery-pane">
      <h2 className="text-[18px] font-semibold tracking-[-0.015em] text-ink">Gallery</h2>
      <p className="mt-1 mb-5 max-w-[620px] text-[12.5px] text-mute">
        Setups people on this Kestrel have shared: spaces, widgets, apps, web routines, agents and rules. Adding one never changes what you
        have, and rules arrive as drafts for you to approve. Shared setups never include chats, memory, files, keys, passwords or logins.
      </p>

      {!sharing ? (
        <button className="k-btn k-btn-accent mb-5" onClick={() => setSharing(true)}>
          <Share2 className="size-3.5" /> Share my setup
        </button>
      ) : (
        <div className="mb-6 max-w-[520px] space-y-2 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]">
          <div className="text-[13px] font-medium text-ink">Share my setup</div>
          <p className="text-[12px] text-mute">
            Shares your spaces, widgets, apps, web routines, agents and rules. Emails, phone numbers and anything that looks like a key are
            removed first.
          </p>
          <input
            className="k-input w-full"
            aria-label="Setup name"
            placeholder="Name, e.g. Card reseller kit"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
          />
          <textarea
            className="k-input min-h-[70px] w-full py-2"
            aria-label="What it's for"
            placeholder="Who it's for and what it does"
            value={blurb}
            onChange={(e) => setBlurb(e.target.value)}
          />
          <input
            className="k-input w-full"
            aria-label="Show as author"
            placeholder="Name to show"
            value={author}
            onChange={(e) => setAuthor(e.target.value)}
          />
          <div className="flex gap-2 pt-1">
            <button
              className="k-btn k-btn-accent"
              disabled={busy === "publish" || !title.trim() || !author.trim()}
              onClick={() => void publish()}
            >
              {busy === "publish" ? "Sharing…" : "Share"}
            </button>
            <button className="k-btn" onClick={() => setSharing(false)}>
              Cancel
            </button>
          </div>
        </div>
      )}

      {note && <div className="mb-4 max-w-[620px] rounded-[8px] bg-accent/10 px-3 py-2 text-[12px] text-ink">{note}</div>}
      {error && <div className="mb-4 max-w-[620px] rounded-[8px] bg-danger/15 px-3 py-2 text-[12px] text-ink">{error}</div>}

      <div className="k-label mb-2">From Kestrel</div>
      <ul className="mb-6 max-w-[620px] space-y-2" aria-label="Starter setups">
        {STARTERS.map((st) => {
          const key = `starter:${st.seed.name}`;
          const raw = JSON.stringify(st.seed);
          return (
            <li key={key} className="rounded-[12px] bg-white/[0.03] p-3.5 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]">
              <div className="flex items-start gap-3">
                <div className="min-w-0 flex-1">
                  <div className="text-[13.5px] font-medium text-ink">{st.seed.name}</div>
                  <div className="text-[11.5px] text-faint">by Kestrel · for {st.who.toLowerCase()}</div>
                  <p className="mt-1 text-[12px] text-mute">{st.what}</p>
                </div>
                <div className="flex shrink-0 flex-col gap-1.5">
                  <button
                    className="k-btn !h-8"
                    disabled={!!busy}
                    onClick={() =>
                      void act(key, async () => {
                        if (open === key) return setOpen(null);
                        setPlan(await seeds.preview(raw));
                        setOpen(key);
                      })
                    }
                  >
                    {open === key ? "Hide" : "What's in it"}
                  </button>
                  {addedStarters.includes(st.seed.name) ? (
                    <span className="grid h-8 place-items-center px-2 text-[12px] text-faint">Added</span>
                  ) : (
                    <button
                      className="k-btn k-btn-accent !h-8"
                      disabled={!!busy}
                      aria-label={`Add ${st.seed.name}`}
                      onClick={() =>
                        void act(key, async () => {
                          const p = await seeds.importSeed(raw);
                          await useRealms.getState().syncFromCore();
                          await useMutations.getState().load();
                          markStarter(st.seed.name);
                          setOpen(null);
                          setNote(
                            `Added ${st.seed.name}: ${planLines(p)
                              .filter((l) => !l.startsWith("Skipped"))
                              .join(" · ")}`,
                          );
                        })
                      }
                    >
                      {busy === key ? <LoaderCircle className="size-3.5 animate-spin" /> : <Download className="size-3.5" />} Add
                    </button>
                  )}
                </div>
              </div>
              {open === key && plan && (
                <ul className="mt-2 space-y-0.5 border-t border-white/[0.06] pt-2 text-[12px] text-mute">
                  {planLines(plan).map((l) => (
                    <li key={l}>{l}</li>
                  ))}
                </ul>
              )}
            </li>
          );
        })}
      </ul>

      <div className="k-label mb-2">Shared by people on this Kestrel</div>
      {list === null ? (
        <LoaderCircle className="size-5 animate-spin text-faint" />
      ) : list.length === 0 ? (
        <p className="text-[12.5px] text-faint">Nothing shared by people here yet. Be the first: share your setup above.</p>
      ) : (
        <ul className="max-w-[620px] space-y-2" aria-label="Shared setups">
          {list.map((s) => (
            <li key={s.id} className="rounded-[12px] bg-white/[0.03] p-3.5 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]">
              <div className="flex items-start gap-3">
                <div className="min-w-0 flex-1">
                  <div className="text-[13.5px] font-medium text-ink">{s.title}</div>
                  <div className="text-[11.5px] text-faint">
                    by {s.author}
                    {s.mine ? " (you)" : ""} · {s.installs} {s.installs === 1 ? "install" : "installs"}
                  </div>
                  {s.blurb && <p className="mt-1 text-[12px] text-mute">{s.blurb}</p>}
                  <div className="mt-1 font-mono text-[11px] text-faint">{countLine(s.counts)}</div>
                </div>
                <div className="flex shrink-0 flex-col gap-1.5">
                  <button className="k-btn !h-8" disabled={!!busy} onClick={() => void preview(s.id)}>
                    {open === s.id ? "Hide" : "What's in it"}
                  </button>
                  {s.mine ? (
                    <button
                      className="k-btn !h-8"
                      disabled={!!busy}
                      onClick={() =>
                        void act(s.id, async () => {
                          await api(`/v1/gallery/${s.id}/remove`, {});
                          await load();
                        })
                      }
                    >
                      Remove
                    </button>
                  ) : s.added ? (
                    <span className="grid h-8 place-items-center px-2 text-[12px] text-faint">Added</span>
                  ) : (
                    <button
                      className="k-btn k-btn-accent !h-8"
                      disabled={!!busy}
                      onClick={() => void install(s)}
                      aria-label={`Add ${s.title}`}
                    >
                      {busy === s.id ? <LoaderCircle className="size-3.5 animate-spin" /> : <Download className="size-3.5" />} Add
                    </button>
                  )}
                </div>
              </div>
              {open === s.id && plan && (
                <ul className="mt-2 space-y-0.5 border-t border-white/[0.06] pt-2 text-[12px] text-mute">
                  {planLines(plan).map((l) => (
                    <li key={l}>{l}</li>
                  ))}
                </ul>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
