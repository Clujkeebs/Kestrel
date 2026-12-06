import { useCallback, useEffect, useMemo, useState } from "react";
import { Circle, Ghost, Globe, KeyRound, LoaderCircle, Play, ShieldAlert, ShieldCheck, Sparkles, Square, Trash2 } from "lucide-react";
import type { GhostRecipe, GhostStep } from "@kestrel/protocols";
import { describeStep, RecipeReview } from "./RecipeReview";
import type { AppProps } from "../apps/types";
import { ghost, hasHost, inServer } from "../lib/host";
import { RemoteBrowser } from "./RemoteBrowser";
import { relativeTime } from "../lib/time";
import { useGhostTabs } from "../stores/ghostTabStore";
import { useActiveRealm } from "../stores/realmStore";
import { useShell } from "../stores/shellStore";

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** background tab Studio: saved web routines, live Peek, results. */
export function GhostTabStudio(_props: AppProps) {
  if (!hasHost()) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 bg-[var(--k-side)] px-10 text-center">
        <Ghost className="size-8 text-mute" strokeWidth={1.5} />
        <div className="text-[14px] font-semibold text-ink">Background tabs run in the desktop app</div>
        <p className="max-w-[380px] text-[12px] leading-relaxed text-mute">
          They drive the Chrome, Edge or Chromium installed on your computer in the background — a browser tab can't do that.
        </p>
      </div>
    );
  }
  return <Studio />;
}

function Studio() {
  const realm = useActiveRealm();
  const [recipes, setRecipes] = useState<GhostRecipe[]>([]);
  const [browser, setBrowser] = useState<string | null | undefined>(undefined);
  const [selected, setSelected] = useState<string | null>(null);
  const [inputs, setInputs] = useState<Record<string, string>>({});
  const [url, setUrl] = useState("");
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const all = useGhostTabs((s) => s.all);
  const [review, setReview] = useState<GhostStep[] | null>(null);
  const rec = all[`rec_${realm.id}`];
  const recording = rec?.status === "running";
  const recSteps: GhostStep[] = (() => {
    try {
      return rec?.detail ? (JSON.parse(rec.detail) as GhostStep[]) : [];
    } catch {
      return [];
    }
  })();
  const normalizedUrl = () => (/^https?:\/\//.test(url) ? url : `https://${url}`);
  const openWindow = async (record: boolean) => {
    if (!url.trim()) return setError("Type the site's address first.");
    setError(null);
    try {
      await ghost.openWindow(realm.id, normalizedUrl(), record);
    } catch (e) {
      setError(msg(e));
    }
  };
  const finish = async () => {
    try {
      const steps = await ghost.closeWindow(realm.id);
      if (rec?.label === "Recording") setReview(steps);
    } catch (e) {
      setError(msg(e));
    }
  };

  const load = useCallback(async () => {
    try {
      const [rs, st] = await Promise.all([ghost.recipes(realm.id), ghost.status()]);
      setRecipes(rs);
      setBrowser(st.browser);
    } catch (e) {
      setError(msg(e));
    }
  }, [realm.id]);

  useEffect(() => {
    void load();
  }, [load]);

  // Latest session in this realm drives the Peek viewport.
  const peek = useMemo(
    () =>
      Object.values(all)
        .filter((s) => s.realmId === realm.id)
        .sort((a, b) => b.updatedAt - a.updatedAt)[0],
    [all, realm.id],
  );

  const recipe = recipes.find((r) => r.name === selected) ?? null;
  const params = Object.keys(recipe?.inputSchema?.properties ?? {});

  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    setResult(null);
    try {
      const out = await fn();
      setResult(JSON.stringify(out, null, 2));
    } catch (e) {
      setError(msg(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex h-full bg-[var(--k-side)]">
      <aside className="flex w-[230px] shrink-0 flex-col border-r border-white/[0.06] bg-black/20">
        <div className="k-label px-3 pt-3 pb-2">Recipes · {realm.name}</div>
        <div className="min-h-0 flex-1 space-y-px overflow-y-auto px-1.5 pb-2">
          {recipes.map((r) => (
            <button
              key={r.id}
              onClick={() => {
                setSelected(r.name);
                setInputs({});
                setResult(null);
              }}
              className={`w-full rounded-[8px] px-2.5 py-2 text-left transition-colors ${selected === r.name ? "bg-white/[0.07]" : "hover:bg-white/[0.035]"}`}
            >
              <div className="flex items-center gap-1.5">
                {r.risk === "read" ? (
                  <ShieldCheck className="size-3 shrink-0 text-ok" />
                ) : (
                  <ShieldAlert className="size-3 shrink-0 text-accent" />
                )}
                <span className="truncate font-mono text-[12px] text-ink">{r.name}</span>
              </div>
              <div className="mt-0.5 truncate text-[11px] text-faint">
                {r.domain} · v{r.version} · {relativeTime(r.updatedAt)}
              </div>
            </button>
          ))}
          {recipes.length === 0 && (
            <div className="px-2.5 py-4 text-[11.5px] leading-relaxed text-faint">
              No recipes yet. Ask Kestrel: “make a web routine that checks a page I care about”.
              <button
                className="k-btn mt-3 !h-7 !text-[11px]"
                onClick={() =>
                  useShell
                    .getState()
                    .askDrawer("Make a web routine that searches the web for {{query}} and extracts the top result titles and links.")
                }
              >
                <Sparkles className="size-3" /> Ask Kestrel
              </button>
            </div>
          )}
        </div>
      </aside>

      <section className="flex min-w-0 flex-1 flex-col">
        {browser !== null && (
          <form
            className="flex h-11 shrink-0 items-center gap-2 border-b border-white/[0.06] px-3"
            onSubmit={(e) => {
              e.preventDefault();
              if (url.trim()) void run(() => ghost.browse(realm.id, /^https?:\/\//.test(url) ? url : `https://${url}`));
            }}
          >
            <Globe className="size-4 shrink-0 text-faint" />
            <input
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              placeholder="Quick look — open any public page in a background tab"
              aria-label="Background tab URL"
              autoFocus
              spellCheck={false}
              className={`k-input !h-[28px] min-w-0 flex-1 !text-[12px] ${url ? "font-mono" : ""}`}
            />
            <button type="submit" disabled={busy || !url.trim() || !browser || recording} className="k-btn !h-7">
              Open
            </button>
            <button
              type="button"
              title="Open a window to sign in — background runs reuse the sign-in"
              disabled={!browser || recording}
              onClick={() => void openWindow(false)}
              className="k-btn !h-7"
            >
              <KeyRound className="size-3.5" /> Sign in
            </button>
            <button
              type="button"
              title="Do the task once in a visible window; Kestrel turns it into a recipe"
              disabled={!browser || recording}
              onClick={() => void openWindow(true)}
              className="k-btn !h-7"
            >
              <Circle className="size-3 fill-danger text-danger" /> Record
            </button>
          </form>
        )}
        {recording && (
          <div className="m-3 mb-0 flex items-center gap-3 rounded-[10px] bg-accent/[0.09] px-3.5 py-2.5 text-[12px] text-ink shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--k-accent)_30%,transparent)]">
            <span className="relative flex size-2">
              <span className="absolute inline-flex size-full animate-k-ping rounded-full bg-danger" />
              <span className="relative inline-flex size-2 rounded-full bg-danger" />
            </span>
            <div className="min-w-0 flex-1">
              {rec?.label === "Recording" ? (
                <>
                  <span className="font-medium">Recording {inServer() ? "below" : "in the browser window"}</span> — do the task once.
                  {inServer() ? "" : " Alt+click anything to extract it."}
                  <span className="ml-1 text-mute">({recSteps.length} steps)</span>
                </>
              ) : (
                <>
                  <span className="font-medium">Sign-in window open{inServer() ? " below" : ""}</span> — log in, then click Done. Background
                  background tabs in {realm.name} will use that session.
                </>
              )}
            </div>
            <button className="k-btn k-btn-accent !h-7" onClick={() => void finish()}>
              Done
            </button>
          </div>
        )}

        {browser === null && (
          <div className="m-3 rounded-[10px] bg-accent/[0.08] px-3.5 py-2.5 text-[12px] text-ink/85">
            {inServer() ? (
              <>
                <p>
                  Background tabs run on the server's own browser, which only its owner can use. Kestrel's agents still look things up for
                  you with web search, and give you links to open here.
                </p>
                <OpenHere />
              </>
            ) : (
              <>
                background tabs need Chrome, Edge, Chromium or Brave. Install one (or set <span className="font-mono">KESTREL_BROWSER</span>
                ) and reopen this window.
              </>
            )}
          </div>
        )}

        <div className="flex min-h-0 flex-1">
          {/* Peek — or, on a server, the remote browser while a sign-in/recording window is open */}
          {recording && inServer() ? (
            <div className="flex min-w-0 flex-1 flex-col p-3">
              <RemoteBrowser realmId={realm.id} />
            </div>
          ) : (
            <div className="flex min-w-0 flex-1 flex-col p-3">
              <div className="mb-2 flex items-center gap-2 text-[11.5px]">
                <span className="k-label">Peek</span>
                {peek && (
                  <>
                    {peek.status === "running" ? <LoaderCircle className="size-3.5 animate-spin text-accent" /> : null}
                    <span className="truncate text-mute">{peek.title || peek.url || peek.label}</span>
                    {peek.total > 0 && (
                      <span className="shrink-0 font-mono text-faint tabular-nums">
                        {peek.step}/{peek.total}
                      </span>
                    )}
                    {peek.status === "running" && (
                      <button
                        aria-label="Stop background tab"
                        className="k-btn ml-auto !h-6 !px-2 !text-[11px]"
                        onClick={() => void ghost.stop(peek.id)}
                      >
                        <Square className="size-3" fill="currentColor" /> Stop
                      </button>
                    )}
                  </>
                )}
              </div>
              <div className="relative grid min-h-0 flex-1 place-items-center overflow-hidden rounded-[10px] bg-black/40 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]">
                {peek?.frame ? (
                  <img
                    alt="Live background tab viewport"
                    src={`data:image/jpeg;base64,${peek.frame}`}
                    className="max-h-full max-w-full object-contain"
                  />
                ) : (
                  <div className="text-center text-[12px] text-faint">
                    <Ghost className="mx-auto mb-2 size-6" strokeWidth={1.5} />
                    background tabs appear here live while they run.
                  </div>
                )}
                {peek?.status === "error" && (
                  <div className="absolute inset-x-3 bottom-3 rounded-[8px] bg-danger/15 px-3 py-2 text-[11.5px] text-ink">
                    {peek.detail}
                  </div>
                )}
              </div>
            </div>
          )}

          {/* Recipe runner + results */}
          <aside className="flex w-[300px] shrink-0 flex-col border-l border-white/[0.06] p-3">
            {review ? (
              <RecipeReview
                initial={review}
                onCancel={() => setReview(null)}
                onSave={async (name, description, inputs, steps) => {
                  await ghost.save(realm.id, name, description, inputs, steps);
                  setReview(null);
                  setSelected(name);
                  await load();
                }}
              />
            ) : recording && rec?.label === "Recording" ? (
              <div className="min-h-0 flex-1 space-y-1 overflow-y-auto">
                <div className="k-label mb-1">Recorded so far</div>
                {recSteps.map((s, i) => (
                  <div key={i} className="font-mono text-[11px] break-all text-ink/80">
                    {i + 1}. {describeStep(s)}
                  </div>
                ))}
              </div>
            ) : recipe ? (
              <>
                <div className="font-mono text-[13px] text-ink">{recipe.name}</div>
                <div className="mt-0.5 text-[11.5px] leading-snug text-mute">{recipe.description || recipe.domain}</div>
                <div className="mt-1 text-[11px] text-faint">
                  {recipe.steps.length} steps · {recipe.risk === "read" ? "read-only" : "clicks/types — agents ask before running it"}
                </div>
                <form
                  className="mt-3 space-y-2"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void run(() => ghost.run(realm.id, recipe.name, inputs));
                  }}
                >
                  {params.map((p) => (
                    <label key={p} className="block">
                      <span className="k-label">{p}</span>
                      <input
                        value={inputs[p] ?? ""}
                        onChange={(e) => setInputs((s) => ({ ...s, [p]: e.target.value }))}
                        aria-label={`Input ${p}`}
                        className="k-input mt-1 !h-[28px]"
                      />
                    </label>
                  ))}
                  <div className="flex gap-1.5 pt-1">
                    <button type="submit" disabled={busy || !browser} className="k-btn k-btn-accent !h-7 flex-1">
                      {busy ? <LoaderCircle className="size-3.5 animate-spin" /> : <Play className="size-3.5" />} Run
                    </button>
                    <button
                      type="button"
                      aria-label="Delete recipe"
                      className="k-btn !h-7 !px-2"
                      onClick={async () => {
                        await ghost.remove(realm.id, recipe.name);
                        setSelected(null);
                        void load();
                      }}
                    >
                      <Trash2 className="size-3.5" />
                    </button>
                  </div>
                </form>
              </>
            ) : (
              <div className="text-[11.5px] leading-relaxed text-faint">Pick a recipe to run it, or open a page above.</div>
            )}
            {error && <div className="mt-3 rounded-[8px] bg-danger/10 px-2.5 py-2 text-[11.5px] text-danger">{error}</div>}
            {result && (
              <pre className="mt-3 min-h-0 flex-1 overflow-auto rounded-[8px] bg-black/35 p-2.5 font-mono text-[10.5px] leading-[1.5] whitespace-pre-wrap text-ink/85 select-text">
                {result.length > 20000 ? result.slice(0, 20000) + "\n…" : result}
              </pre>
            )}
          </aside>
        </div>
      </section>
    </div>
  );
}

/** On a shared server without its browser: open a site on this device instead. */
function OpenHere() {
  const [site, setSite] = useState("");
  const go = () => {
    const t = site.trim();
    if (t) window.open(/^https?:\/\//.test(t) ? t : `https://${t}`, "_blank", "noopener");
  };
  return (
    <div className="mt-2 flex gap-2">
      <input
        value={site}
        onChange={(e) => setSite(e.target.value)}
        onKeyDown={(e) => e.key === "Enter" && go()}
        placeholder="A site, e.g. target.com"
        aria-label="Site to open on this device"
        className="k-input !h-8 min-w-0 flex-1"
      />
      <button className="k-btn !h-8 shrink-0" disabled={!site.trim()} onClick={go}>
        Open on this device
      </button>
    </div>
  );
}
