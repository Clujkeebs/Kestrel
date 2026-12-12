import { useEffect, useRef, useState } from "react";
import { Check, RotateCcw, Sparkles } from "lucide-react";
import type { Appearance } from "@kestrel/protocols";
import { hasHost } from "../lib/host";
import { relativeTime } from "../lib/time";
import { PALETTES, useAppearance } from "../stores/appearanceStore";
import { useShell } from "../stores/shellStore";

const SWATCH: Record<(typeof PALETTES)[number], [string, string]> = {
  obsidian: ["#070709", "#18181d"],
  graphite: ["#0e0f11", "#1e2125"],
  midnight: ["#060a12", "#141d2d"],
  forest: ["#060b08", "#152019"],
  ember: ["#0c0807", "#1f1715"],
  slate: ["#0b0c10", "#1c1f27"],
  paper: ["#ece6dc", "#faf7f1"],
  daylight: ["#e4e6ea", "#ffffff"],
};

function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: [T, string][];
  onChange: (v: T) => void;
  label: string;
}) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className="flex rounded-[9px] bg-black/25 p-0.5 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]"
    >
      {options.map(([v, name]) => (
        <button
          key={v}
          role="radio"
          aria-checked={value === v}
          onClick={() => onChange(v)}
          className={`h-7 rounded-[7px] px-2.5 text-[12px] transition-colors ${value === v ? "bg-white/[0.1] text-ink" : "text-mute hover:text-ink"}`}
        >
          {name}
        </button>
      ))}
    </div>
  );
}

/** A slider that previews instantly and saves once you let go. */
function Slider({
  value,
  min,
  max,
  step,
  label,
  onCommit,
}: {
  value: number;
  min: number;
  max: number;
  step: number;
  label: string;
  onCommit: (v: number) => void;
}) {
  const [v, setV] = useState(value);
  const t = useRef(0);
  useEffect(() => setV(value), [value]);
  return (
    <input
      type="range"
      min={min}
      max={max}
      step={step}
      value={v}
      aria-label={label}
      onChange={(e) => {
        const n = Number(e.target.value);
        setV(n);
        window.clearTimeout(t.current);
        t.current = window.setTimeout(() => onCommit(n), 350);
      }}
      className="w-[170px] accent-[var(--k-accent)]"
    />
  );
}

function Line({ title, sub, children }: { title: string; sub?: string; children: React.ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-4 py-3">
      <div className="min-w-0">
        <div className="text-[13px] text-ink">{title}</div>
        {sub && <div className="text-[11.5px] text-faint">{sub}</div>}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

/**
 * The OS's look, per account: palettes, type, shape, glass, wallpaper and layout.
 * Everything saves to kestrel-core (validated there) and can be undone.
 */
export function LookPane() {
  const { appearance: a, history, error, change, undo } = useAppearance();
  const [ask, setAsk] = useState("");
  const host = hasHost();
  const set = (patch: Partial<Appearance>, note: string) => void change(patch, note);

  return (
    <div data-testid="look-pane" className="mb-8">
      <form
        className="mb-5 flex items-center gap-2 rounded-[12px] bg-accent/[0.07] p-2 pl-3.5 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--k-accent)_22%,transparent)]"
        onSubmit={(e) => {
          e.preventDefault();
          if (!ask.trim()) return;
          useShell.getState().askDrawer(`Change how Kestrel looks: ${ask.trim()}`, true);
          setAsk("");
        }}
      >
        <Sparkles className="size-4 shrink-0 text-accent" strokeWidth={1.75} />
        <input
          className="min-w-0 flex-1 bg-transparent text-[13px] text-ink outline-none placeholder:text-faint"
          placeholder="Describe a look, like “calm forest green”"
          value={ask}
          onChange={(e) => setAsk(e.target.value)}
          aria-label="Describe a look for Kestrel"
        />
        <button type="submit" className="k-btn k-btn-accent !h-8" disabled={!ask.trim()}>
          Ask Kestrel
        </button>
      </form>

      {!host && (
        <p className="mb-3 text-[12px] text-faint">
          The look is saved by kestrel-core: open the Kestrel app or your Kestrel server to change it.
        </p>
      )}
      {error && <p className="mb-3 rounded-[8px] bg-danger/12 px-3 py-2 text-[12px] text-danger">{error}</p>}

      <div className="k-label mb-2.5">Palette</div>
      <div className="mb-4 flex flex-wrap gap-2">
        {PALETTES.map((p) => {
          const on = a.palette === p;
          return (
            <button
              key={p}
              disabled={!host}
              onClick={() => set({ palette: p }, `Palette: ${p}`)}
              className={`flex items-center gap-2 rounded-[10px] py-1.5 pr-3 pl-1.5 text-[12px] capitalize transition-colors ${
                on ? "bg-white/[0.08] text-ink shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.16)]" : "bg-black/20 text-mute hover:text-ink"
              }`}
            >
              <span
                className="relative grid size-6 place-items-center overflow-hidden rounded-[7px] shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.28)]"
                style={{ background: SWATCH[p][0] }}
              >
                <span className="absolute right-0 bottom-0 size-3 rounded-tl-[4px]" style={{ background: SWATCH[p][1] }} />
                {on && <Check className="relative size-3 text-ink" strokeWidth={3} />}
              </span>
              {p}
            </button>
          );
        })}
        {a.palette === "custom" && <span className="self-center text-[11.5px] text-faint">Custom colors (set by Kestrel)</span>}
      </div>

      <div className="divide-y divide-white/[0.05]">
        <Line title="Font" sub="Interface typeface">
          <Segmented
            label="Font"
            value={a.font}
            onChange={(font) => set({ font }, `Font: ${font}`)}
            options={[
              ["kestrel", "Kestrel"],
              ["system", "System"],
              ["rounded", "Rounded"],
              ["serif", "Serif"],
              ["mono", "Mono"],
            ]}
          />
        </Line>
        <Line title="Text size" sub={`${Math.round(a.fontScale * 100)}% inside windows`}>
          <Slider
            label="Text size"
            min={0.85}
            max={1.3}
            step={0.05}
            value={a.fontScale}
            onCommit={(fontScale) => set({ fontScale }, `Text size ${Math.round(fontScale * 100)}%`)}
          />
        </Line>
        <Line title="Density" sub="How much fits in a window">
          <Segmented
            label="Density"
            value={a.density}
            onChange={(density) => set({ density }, `Density: ${density}`)}
            options={[
              ["compact", "Compact"],
              ["comfortable", "Comfortable"],
              ["roomy", "Roomy"],
            ]}
          />
        </Line>
        <Line title="Window corners" sub={`${a.radius}px`}>
          <Slider
            label="Window corners"
            min={0}
            max={28}
            step={1}
            value={a.radius}
            onCommit={(radius) => set({ radius }, `Corners ${radius}px`)}
          />
        </Line>
        <Line title="Glass" sub="Solid ↔ see-through windows">
          <Slider
            label="Glass"
            min={0}
            max={1}
            step={0.05}
            value={a.glass}
            onCommit={(glass) => set({ glass }, `Glass ${Math.round(glass * 100)}%`)}
          />
        </Line>
        <Line title="Wallpaper">
          <Segmented
            label="Wallpaper"
            value={a.wallpaper}
            onChange={(wallpaper) => set({ wallpaper }, `Wallpaper: ${wallpaper}`)}
            options={[
              ["contours", "Contours"],
              ["glow", "Glow"],
              ["grid", "Grid"],
              ["solid", "Solid"],
            ]}
          />
        </Line>
        <Line title="AI chat" sub="Slide-over drawer, or always open at the side">
          <Segmented
            label="AI chat"
            value={a.chat}
            onChange={(chat) => set({ chat }, chat === "pinned" ? "Pinned the chat to the side" : "Chat back to a drawer")}
            options={[
              ["drawer", "Drawer"],
              ["pinned", "Pinned"],
            ]}
          />
        </Line>
        <Line title="Dock">
          <Segmented
            label="Dock"
            value={a.dock}
            onChange={(dock) => set({ dock }, dock === "hidden" ? "Hid the dock" : "Showed the dock")}
            options={[
              ["bottom", "Show"],
              ["hidden", "Hide"],
            ]}
          />
        </Line>
      </div>

      <div className="mt-4 flex items-center gap-3">
        <button className="k-btn" disabled={!host || history.length === 0} onClick={() => void undo()}>
          <RotateCcw className="size-3.5" /> Undo last change
        </button>
        {history[0] && (
          <span className="truncate text-[11.5px] text-faint">
            Last: {history[0].note} · {relativeTime(history[0].createdAt)}
          </span>
        )}
      </div>
    </div>
  );
}
