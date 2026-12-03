import { useState } from "react";
import { Trash2 } from "lucide-react";
import type { GhostStep } from "@kestrel/protocols";

export function describeStep(s: GhostStep): string {
  switch (s.action) {
    case "goto":
      return `Open ${s.url}`;
    case "click":
      return `Click ${s.selector}`;
    case "type":
      return `Type “${s.text}” into ${s.selector}`;
    case "press":
      return `Press ${s.key}`;
    case "wait":
      return s.selector ? `Wait for ${s.selector}` : `Wait ${s.ms ?? 0} ms`;
    case "extract":
      return `Extract ${s.name} from ${s.selector}${s.all ? " (all)" : ""}`;
  }
}

/** Review a recorded routine: drop noise, turn typed values into inputs, name it, save. */
export function RecipeReview({
  initial,
  onSave,
  onCancel,
}: {
  initial: GhostStep[];
  onSave: (name: string, description: string, inputs: string[], steps: GhostStep[]) => Promise<void>;
  onCancel: () => void;
}) {
  const [steps, setSteps] = useState(initial);
  const [params, setParams] = useState<Record<number, string>>({});
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [error, setError] = useState<string | null>(null);

  const finalSteps = (): [GhostStep[], string[]] => {
    const inputs: string[] = [];
    const out = steps.map((s, i) => {
      const p = params[i]?.trim();
      if (s.action === "type" && p) {
        inputs.push(p);
        return { ...s, text: `{{${p}}}` };
      }
      return s;
    });
    return [out, inputs];
  };

  return (
    <form
      className="flex min-h-0 flex-1 flex-col"
      onSubmit={async (e) => {
        e.preventDefault();
        const [out, inputs] = finalSteps();
        try {
          await onSave(name.trim(), description.trim(), inputs, out);
        } catch (err) {
          setError(err instanceof Error ? err.message : String(err));
        }
      }}
    >
      <div className="font-medium text-[13px] text-ink">Review recording</div>
      <div className="mt-0.5 text-[11px] text-faint">Remove anything you don't want. Typed values can become inputs.</div>
      <div className="mt-2 min-h-0 flex-1 space-y-1 overflow-y-auto">
        {steps.map((s, i) => (
          <div key={i} className="rounded-[8px] bg-black/25 px-2.5 py-1.5 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.05)]">
            <div className="flex items-start gap-2">
              <span className="mt-px font-mono text-[10px] text-faint tabular-nums">{i + 1}</span>
              <span className="min-w-0 flex-1 font-mono text-[11px] break-all text-ink/85">{describeStep(s)}</span>
              {i > 0 && (
                <button
                  type="button"
                  aria-label={`Remove step ${i + 1}`}
                  onClick={() => setSteps((x) => x.filter((_, j) => j !== i))}
                  className="text-faint hover:text-danger"
                >
                  <Trash2 className="size-3" />
                </button>
              )}
            </div>
            {s.action === "type" && (
              <input
                value={params[i] ?? ""}
                onChange={(e) => setParams((p) => ({ ...p, [i]: e.target.value.replace(/[^a-z0-9_]/gi, "_").toLowerCase() }))}
                placeholder="make this an input, e.g. query"
                aria-label={`Input name for step ${i + 1}`}
                className="k-input mt-1 !h-[24px] font-mono !text-[11px]"
              />
            )}
          </div>
        ))}
      </div>
      <input
        value={name}
        onChange={(e) => setName(e.target.value.replace(/[^a-z0-9_]/gi, "_").toLowerCase())}
        placeholder="recipe_name"
        aria-label="Recipe name"
        className="k-input mt-2 !h-[28px] font-mono"
      />
      <input
        value={description}
        onChange={(e) => setDescription(e.target.value)}
        placeholder="What it does (helps Kestrel pick it)"
        aria-label="Recipe description"
        className="k-input mt-1.5 !h-[28px]"
      />
      {error && <div className="mt-2 rounded-[8px] bg-danger/10 px-2.5 py-1.5 text-[11px] text-danger">{error}</div>}
      <div className="mt-2 flex gap-1.5">
        <button type="submit" disabled={!name || steps.length < 1} className="k-btn k-btn-accent !h-7 flex-1">
          Save recipe
        </button>
        <button type="button" onClick={onCancel} className="k-btn !h-7">
          Discard
        </button>
      </div>
    </form>
  );
}
