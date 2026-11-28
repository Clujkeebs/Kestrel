import { useEffect, useState } from "react";
import { Check, Cpu, KeyRound, ShieldCheck, Sparkles } from "lucide-react";
import type { AppProps } from "../apps/types";
import type { Autonomy, ProviderId } from "@kestrel/protocols";
import { KestrelGlyph } from "../components/KestrelGlyph";
import { AUTONOMY } from "../lib/autonomy";
import { hasHost, inServer, inTauri } from "../lib/host";
import { useRealms } from "../stores/realmStore";
import { useSettings } from "../stores/settingsStore";
import { useShell } from "../stores/shellStore";
import { useVault } from "../stores/vaultStore";
import { useWindows } from "../stores/windowStore";

export const ONBOARDED_KEY = "kestrel.onboarded";

export function markOnboarded() {
  try {
    localStorage.setItem(ONBOARDED_KEY, "1");
  } catch {
    /* storage blocked: the assistant simply shows again */
  }
}

export function needsOnboarding(): boolean {
  try {
    return localStorage.getItem(ONBOARDED_KEY) !== "1";
  } catch {
    return false;
  }
}

const CLOUD: { id: ProviderId; name: string; placeholder: string; where: string }[] = [
  { id: "kilo", name: "Kilo Gateway (free models)", placeholder: "Your Kilo API key", where: "kilo.ai (free account)" },
  { id: "anthropic", name: "Anthropic (Claude)", placeholder: "sk-ant-…", where: "console.anthropic.com" },
  { id: "openai", name: "OpenAI", placeholder: "sk-…", where: "platform.openai.com" },
  { id: "google", name: "Google (Gemini)", placeholder: "AIza…", where: "aistudio.google.com" },
  { id: "xai", name: "xAI (Grok)", placeholder: "xai-…", where: "console.x.ai" },
];

const TRY = [
  "What's in my Downloads folder? Group it by type.",
  "Remember what I want you to know about me.",
  "/mutate a widget that shows today's date and my next routine",
];

function Steps({ step }: { step: number }) {
  return (
    <div className="flex gap-1.5">
      {[0, 1, 2].map((i) => (
        <span key={i} className={`h-1 w-8 rounded-full ${i <= step ? "bg-accent" : "bg-white/[0.1]"}`} />
      ))}
    </div>
  );
}

/** First-run Setup Assistant: a model, a safety dial, a first real task. */
export function SetupAssistant({ windowId }: AppProps) {
  const [step, setStep] = useState(0);
  const vault = useVault();
  const { aiProvider, setAiModel } = useSettings();
  const [provider, setProvider] = useState<ProviderId>("kilo");
  const [key, setKey] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [autonomy, setAutonomy] = useState<Autonomy>("ask_risky");
  const desktop = hasHost();
  const ollama = vault.models.ollama;
  const cloudReady = (vault.status ?? []).some((s) => s.hasKey && s.provider !== "ollama");
  const localReady = !!ollama?.list?.length;

  useEffect(() => {
    if (inTauri()) void vault.loadModels("ollama", true);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const saveKey = async () => {
    setSaving(true);
    setError(null);
    try {
      await vault.setKey(provider, key.trim());
      setKey("");
      setAiModel(provider, useSettings.getState().aiModels[provider] ?? "");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  const useLocal = () => {
    const m = ollama?.list?.find((x) => !x.includes("embed"));
    if (m) setAiModel("ollama", m);
    setStep(1);
  };

  const finish = (prompt?: string) => {
    for (const r of useRealms.getState().realms) useRealms.getState().updateRealm(r.slug, { autonomy });
    markOnboarded();
    useWindows.getState().close(windowId);
    if (prompt) useShell.getState().askDrawer(prompt, true);
  };

  return (
    <div className="flex h-full flex-col bg-surface px-8 pt-7 pb-6" data-testid="setup-assistant">
      <div className="mb-5 flex items-center gap-3">
        <KestrelGlyph size={28} className="text-accent" />
        <div className="flex-1">
          <div className="text-[16px] font-semibold tracking-[-0.015em] text-ink">Welcome to Kestrel</div>
          <div className="text-[12px] text-mute">Three quick steps, then it's yours.</div>
        </div>
        <Steps step={step} />
      </div>

      {step === 0 && (
        <div className="min-h-0 flex-1 overflow-y-auto">
          <h3 className="mb-1 text-[14px] font-medium text-ink">1 · Bring a brain</h3>
          <p className="mb-4 text-[12px] text-mute">
            Kestrel works with the model you choose.{" "}
            {inServer()
              ? "Keys are encrypted on your Kestrel server and only sent to that provider — the interface never sees them again."
              : "Keys go straight into your OS keychain — the interface never sees them again."}
          </p>
          {desktop && (
            <div className="mb-3 flex items-center gap-3 rounded-[12px] bg-accent/[0.08] p-4 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--k-accent)_25%,transparent)]">
              <Sparkles className="size-5 shrink-0 text-accent" strokeWidth={1.75} />
              <div className="flex-1">
                <div className="text-[13px] font-medium text-ink">Start free right now</div>
                <div className="text-[12px] text-mute">Kilo's free models need no key and no account. Add your own key any time.</div>
              </div>
              <button
                className="k-btn k-btn-accent"
                data-testid="start-free"
                onClick={() => {
                  setAiModel("kilo", "kilo-auto/free");
                  setStep(1);
                }}
              >
                Start free
              </button>
            </div>
          )}
          {!desktop && (
            <p className="mb-3 text-[12px] text-faint">
              In the browser preview keys can't be stored — install the desktop app to connect a model.
            </p>
          )}
          <div className={`grid gap-3 ${inServer() ? "grid-cols-1" : "grid-cols-2"}`}>
            <div className="rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]">
              <div className="mb-2 flex items-center gap-2 text-[13px] text-ink">
                <KeyRound className="size-4 text-accent" strokeWidth={1.75} /> Or use your own key
              </div>
              <select
                aria-label="Provider"
                className="k-input mb-2"
                value={provider}
                onChange={(e) => setProvider(e.target.value as ProviderId)}
              >
                {CLOUD.map((c) => (
                  <option key={c.id} value={c.id} className="bg-surface">
                    {c.name}
                  </option>
                ))}
              </select>
              <input
                className="k-input mb-2 font-mono"
                type="password"
                aria-label="API key"
                autoComplete="off"
                placeholder={CLOUD.find((c) => c.id === provider)?.placeholder}
                value={key}
                onChange={(e) => setKey(e.target.value)}
              />
              <div className="flex items-center gap-2">
                <button className="k-btn k-btn-accent" disabled={!desktop || !key.trim() || saving} onClick={() => void saveKey()}>
                  {saving ? "Checking…" : "Save key"}
                </button>
                {cloudReady && (
                  <span className="flex items-center gap-1 text-[11.5px] text-ok">
                    <Check className="size-3.5" /> connected
                  </span>
                )}
              </div>
              <p className="mt-2 text-[11px] text-faint">Get one at {CLOUD.find((c) => c.id === provider)?.where}.</p>
              {error && <p className="mt-1 text-[11.5px] text-danger">{error}</p>}
            </div>
            <div hidden={inServer()} className="rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]">
              <div className="mb-2 flex items-center gap-2 text-[13px] text-ink">
                <Cpu className="size-4 text-accent" strokeWidth={1.75} /> A free local model
              </div>
              {localReady ? (
                <>
                  <p className="mb-3 text-[12px] text-mute">
                    Ollama is running with {ollama!.list!.length} model{ollama!.list!.length === 1 ? "" : "s"}. Private, offline, $0.
                  </p>
                  <button className="k-btn k-btn-accent" onClick={useLocal}>
                    Use {ollama!.list!.find((x) => !x.includes("embed")) ?? ollama!.list![0]}
                  </button>
                </>
              ) : (
                <p className="text-[12px] leading-relaxed text-mute">
                  Install <span className="text-ink">Ollama</span> from ollama.com, then run{" "}
                  <span className="font-mono text-ink/90">ollama pull llama3.2</span>. Kestrel finds it automatically.
                </p>
              )}
            </div>
          </div>
          <div className="mt-5 flex justify-between">
            <button className="text-[12px] text-faint hover:text-mute" onClick={() => setStep(1)}>
              Skip for now
            </button>
            <button className="k-btn" onClick={() => setStep(1)}>
              Continue
            </button>
          </div>
        </div>
      )}

      {step === 1 && (
        <div className="min-h-0 flex-1">
          <h3 className="mb-1 text-[14px] font-medium text-ink">2 · How much may it do on its own?</h3>
          <p className="mb-4 text-[12px] text-mute">
            This is the autonomy dial — enforced in Rust, not in a prompt. You can set it per realm later. Catastrophic commands are always
            blocked.
          </p>
          <div role="radiogroup" aria-label="Autonomy" className="grid gap-2">
            {AUTONOMY.map((o) => (
              <button
                key={o.id}
                role="radio"
                aria-checked={autonomy === o.id}
                onClick={() => setAutonomy(o.id)}
                className={`flex items-start gap-3 rounded-[10px] px-3.5 py-3 text-left transition-colors ${
                  autonomy === o.id ? "bg-white/[0.07] shadow-[inset_0_0_0_1px_rgb(255_255_255/0.14)]" : "hover:bg-white/[0.035]"
                }`}
              >
                <ShieldCheck className={`mt-0.5 size-4 shrink-0 ${autonomy === o.id ? "text-accent" : "text-faint"}`} strokeWidth={1.75} />
                <span>
                  <span className="block text-[13px] text-ink">
                    {o.label}
                    {o.id === "ask_risky" && <span className="ml-1.5 text-[11px] text-accent">recommended</span>}
                  </span>
                  <span className="block text-[11.5px] text-mute">{o.blurb}</span>
                </span>
              </button>
            ))}
          </div>
          <div className="mt-5 flex justify-between">
            <button className="text-[12px] text-faint hover:text-mute" onClick={() => setStep(0)}>
              Back
            </button>
            <button className="k-btn" onClick={() => setStep(2)}>
              Continue
            </button>
          </div>
        </div>
      )}

      {step === 2 && (
        <div className="min-h-0 flex-1">
          <h3 className="mb-1 text-[14px] font-medium text-ink">3 · Give it something real</h3>
          <p className="mb-4 text-[12px] text-mute">
            {cloudReady || localReady || aiProvider === "ollama"
              ? "Pick one to start, or just finish and press Ctrl/⌘ J any time."
              : "Connect a model in Vault & Settings → Providers whenever you're ready — everything else works already."}
          </p>
          <div className="grid gap-2">
            {TRY.map((t) => (
              <button
                key={t}
                className="flex items-center gap-2.5 rounded-[10px] bg-white/[0.03] px-3.5 py-2.5 text-left text-[12.5px] text-ink/90 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.06)] hover:bg-white/[0.06]"
                onClick={() => finish(t)}
              >
                <Sparkles className="size-3.5 shrink-0 text-accent" /> {t}
              </button>
            ))}
          </div>
          <div className="mt-5 flex justify-end">
            <button className="k-btn k-btn-accent" onClick={() => finish()}>
              Finish
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
