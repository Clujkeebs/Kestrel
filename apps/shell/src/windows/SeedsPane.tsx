import { useRef, useState } from "react";
import { Download, ShieldCheck, Upload } from "lucide-react";
import type { SeedExportResult, SeedPlan } from "@kestrel/protocols";
import { hasHost, seeds } from "../lib/host";
import { useForge } from "../stores/forgeStore";
import { useMutations } from "../stores/mutationStore";
import { useRealms } from "../stores/realmStore";
import { useSettings } from "../stores/settingsStore";
import { useTeam } from "../stores/teamStore";
import { STARTERS } from "../lib/starters";

const err = (e: unknown) => (e instanceof Error ? e.message : String(e));

function PlanList({ title, items }: { title: string; items: string[] }) {
  if (!items.length) return null;
  return (
    <div className="mb-2">
      <div className="k-label mb-1">{title}</div>
      <div className="flex flex-wrap gap-1.5">
        {items.map((i) => (
          <span key={i} className="rounded-[6px] bg-white/[0.05] px-2 py-0.5 font-mono text-[11px] text-ink/85">
            {i}
          </span>
        ))}
      </div>
    </div>
  );
}

/** Export / import `.seed` files — a whole Kestrel setup in one shareable file. */
export function SeedsPane() {
  const accent = useSettings((s) => s.accent);
  const setAccent = useSettings((s) => s.setAccent);
  const [name, setName] = useState("My Kestrel");
  const [author, setAuthor] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [exported, setExported] = useState<SeedExportResult | null>(null);
  const [pending, setPending] = useState<{ raw: string; plan: SeedPlan } | null>(null);
  const [imported, setImported] = useState<SeedPlan | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const desktop = hasHost();

  const doExport = async () => {
    setBusy(true);
    setError(null);
    try {
      setExported(await seeds.exportSeed(name, author, "", accent));
    } catch (e) {
      setError(err(e));
    } finally {
      setBusy(false);
    }
  };

  const previewStarter = async (raw: string) => {
    setError(null);
    setImported(null);
    try {
      setPending({ raw, plan: await seeds.preview(raw) });
    } catch (e) {
      setError(err(e));
    }
  };

  const pick = async (file: File | undefined) => {
    if (!file) return;
    setError(null);
    setImported(null);
    try {
      const raw = await file.text();
      setPending({ raw, plan: await seeds.preview(raw) });
    } catch (e) {
      setError(err(e));
    }
    if (fileRef.current) fileRef.current.value = "";
  };

  const doImport = async () => {
    if (!pending) return;
    setBusy(true);
    try {
      const plan = await seeds.importSeed(pending.raw);
      if (plan.accent) setAccent(plan.accent);
      await useRealms.getState().syncFromCore();
      await useMutations.getState().load();
      await useForge.getState().load();
      await useTeam.getState().load();
      setImported(plan);
      setPending(null);
    } catch (e) {
      setError(err(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <header className="mb-5">
        <h2 className="text-[17px] font-semibold tracking-[-0.015em] text-ink">Export &amp; import</h2>
        <p className="mt-1 max-w-[520px] text-[12.5px] leading-relaxed text-mute">
          A setup file is your whole setup in one file — spaces and their rules, widgets, built apps, web routines, your agent team, rule
          cards and accent. Share it, or start a new machine from it.
        </p>
      </header>

      <div className="mb-5 flex items-start gap-2.5 rounded-[10px] bg-black/20 px-3.5 py-3 text-[12px] leading-relaxed text-mute shadow-[inset_0_0_0_1px_rgb(255_255_255/0.05)]">
        <ShieldCheck className="mt-0.5 size-4 shrink-0 text-accent" strokeWidth={1.75} />
        <span>
          Never included: chats, memory, app data, API keys, cookies. Kestrel takes out keys, emails and phone numbers, and turns typed
          values in recipes into inputs. Imports never overwrite anything and never arrive on Autopilot.
        </span>
      </div>

      {!desktop && <p className="mb-5 text-[12.5px] text-mute">Setup files need the desktop app.</p>}

      <div className="k-label mb-2">Starter setups</div>
      <div className="mb-6 grid max-w-[560px] gap-2">
        {STARTERS.map(({ seed, who, what }) => (
          <div
            key={seed.name}
            className="flex items-center gap-3 rounded-[12px] bg-white/[0.03] p-3.5 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]"
          >
            <div className="min-w-0 flex-1">
              <div className="text-[13.5px] font-medium text-ink">{seed.name}</div>
              <div className="text-[11.5px] text-faint">For {who}</div>
              <p className="mt-1 text-[12px] text-mute">{what}</p>
            </div>
            <button
              className="k-btn k-btn-accent shrink-0"
              disabled={!desktop || busy}
              onClick={() => void previewStarter(JSON.stringify(seed))}
            >
              Preview
            </button>
          </div>
        ))}
      </div>

      <div className="k-label mb-2">Export</div>
      <div className="mb-3 flex max-w-[520px] gap-2">
        <input
          className="k-input flex-1"
          aria-label="Seed name"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="Seed name"
        />
        <input
          className="k-input flex-1"
          aria-label="Author"
          value={author}
          onChange={(e) => setAuthor(e.target.value)}
          placeholder="Author (optional)"
        />
        <button className="k-btn shrink-0" disabled={!desktop || busy || !name.trim()} onClick={doExport}>
          <Download className="size-3.5" strokeWidth={1.75} /> Export
        </button>
      </div>
      {exported && (
        <p className="mb-5 text-[12px] text-mute" data-testid="seed-exported">
          Saved <span className="font-mono text-ink/90">{exported.path}</span> — {exported.realms} realms, {exported.widgets} widgets,{" "}
          {exported.recipes} recipes. Scrubbed {exported.report.secrets} secrets, {exported.report.emails} emails, {exported.report.phones}{" "}
          phone numbers, {exported.report.typedValues} typed values.
        </p>
      )}

      <div className="k-label mt-6 mb-2">Import</div>
      <input
        ref={fileRef}
        type="file"
        accept=".seed,application/json"
        className="hidden"
        aria-label="Seed file"
        onChange={(e) => void pick(e.target.files?.[0])}
      />
      <button className="k-btn" disabled={!desktop || busy} onClick={() => fileRef.current?.click()}>
        <Upload className="size-3.5" strokeWidth={1.75} /> Choose a setup file…
      </button>

      {pending && (
        <div
          className="mt-4 max-w-[560px] rounded-[10px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]"
          data-testid="seed-preview"
        >
          <div className="mb-1 text-[13.5px] font-medium text-ink">{pending.plan.name || "Untitled seed"}</div>
          {pending.plan.author && <div className="mb-2 text-[11.5px] text-faint">by {pending.plan.author}</div>}
          <PlanList title="New spaces" items={pending.plan.realms} />
          <PlanList title="Widgets" items={pending.plan.widgets} />
          <PlanList title="Web routines" items={pending.plan.recipes} />
          <PlanList title="Apps" items={pending.plan.apps ?? []} />
          <PlanList title="Agents" items={pending.plan.team ?? []} />
          <PlanList title="Rule cards (you approve each one)" items={pending.plan.rules ?? []} />
          <PlanList title="Routines (paused: switch each on in Routines)" items={pending.plan.routines ?? []} />
          {pending.plan.skipped.length > 0 && (
            <div className="mb-2">
              <div className="k-label mb-1">Will be skipped</div>
              <ul className="list-disc pl-4 text-[11.5px] text-mute">
                {pending.plan.skipped.map((s) => (
                  <li key={s}>{s}</li>
                ))}
              </ul>
            </div>
          )}
          <div className="mt-3 flex gap-2">
            <button className="k-btn k-btn-accent" disabled={busy} onClick={doImport}>
              Add to Kestrel
            </button>
            <button className="k-btn" onClick={() => setPending(null)}>
              Cancel
            </button>
          </div>
        </div>
      )}

      {imported && (
        <p className="mt-4 text-[12px] text-mute" data-testid="seed-imported">
          Added{" "}
          {[
            [imported.realms.length, "space", "spaces"],
            [(imported.team ?? []).length, "agent", "agents"],
            [(imported.apps ?? []).length, "app", "apps"],
            [imported.widgets.length, "widget", "widgets"],
            [imported.recipes.length, "web routine", "web routines"],
          ]
            .filter(([n]) => (n as number) > 0)
            .map(([n, one, many]) => `${n} ${n === 1 ? one : many}`)
            .join(", ") || "nothing new"}
          {imported.realms.length ? ` (new spaces: ${imported.realms.join(", ")})` : ""}.
          {(imported.routines ?? []).length
            ? ` ${(imported.routines ?? []).length} routines arrived paused: turn on the ones you want in Routines (each space has its own).`
            : ""}
          {(imported.rules ?? []).length
            ? ` ${(imported.rules ?? []).length} rule cards are waiting for your approval in Settings → Rules.`
            : ""}
        </p>
      )}
      {error && <p className="mt-4 text-[12px] text-[#ff8a7a]">{error}</p>}
    </>
  );
}
