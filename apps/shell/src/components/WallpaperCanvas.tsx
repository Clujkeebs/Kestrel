import { memo, useMemo } from "react";
import { useSettings } from "../stores/settingsStore";
import { useAppearance } from "../stores/appearanceStore";

/** Topographic "altitude" contours — deterministic, generated once. */
function contourPaths(cx: number, cy: number, rings: number, step: number, seed: number) {
  const out: { d: string; major: boolean }[] = [];
  const N = 120;
  for (let k = 0; k < rings; k++) {
    const base = 40 + k * step;
    let d = "";
    for (let i = 0; i <= N; i++) {
      const t = (i / N) * Math.PI * 2;
      const wob =
        1 +
        0.085 * Math.sin(3 * t + k * 0.38 + seed) +
        0.05 * Math.sin(5 * t - k * 0.61 + seed * 2) +
        0.03 * Math.sin(2 * t + 1.3 + k * 0.12) +
        0.018 * Math.sin(9 * t + k * 0.9);
      const r = base * wob;
      const x = cx + Math.cos(t) * r * 1.38;
      const y = cy + Math.sin(t) * r;
      d += `${i ? "L" : "M"}${x.toFixed(1)} ${y.toFixed(1)}`;
    }
    out.push({ d: d + "Z", major: k % 5 === 4 });
  }
  return out;
}

/**
 * Film grain as a small pre-drawn noise tile (drawn once). An SVG turbulence filter with a
 * blend mode re-composites the whole screen whenever anything above it changes.
 */
let grainUrl: string | null = null;
function grainTile(): string {
  if (grainUrl !== null) return grainUrl;
  grainUrl = "";
  try {
    const c = document.createElement("canvas");
    c.width = c.height = 160;
    const ctx = c.getContext("2d");
    if (ctx) {
      const img = ctx.createImageData(160, 160);
      for (let i = 0; i < img.data.length; i += 4) {
        const v = Math.random() * 255;
        img.data[i] = img.data[i + 1] = img.data[i + 2] = v;
        img.data[i + 3] = 255 * 0.55 * Math.random();
      }
      ctx.putImageData(img, 0, 0);
      grainUrl = `url(${c.toDataURL("image/png")})`;
    }
  } catch {
    /* no canvas: no grain */
  }
  return grainUrl;
}

function WallpaperCanvasImpl() {
  const settings = useSettings();
  // Appearance (per account) picks the style; per-device settings fine-tune it.
  const style = useAppearance((s) => s.appearance.wallpaper);
  const grain = settings.grain && style !== "solid";
  const contours = settings.contours && style === "contours";
  const glow = style === "solid" ? 0 : style === "glow" ? Math.max(settings.glow, 0.85) : settings.glow;
  const paths = useMemo(() => [...contourPaths(1180, 360, 22, 44, 0.7), ...contourPaths(260, 900, 9, 38, 2.1)], []);

  return (
    // Its own compositing layer, so windows and the dock moving above it never repaint it.
    <div className="absolute inset-0 overflow-hidden bg-wall [contain:strict] [transform:translateZ(0)]" aria-hidden>
      {/* Slate depth from the upper left */}
      <div
        className="absolute inset-0"
        style={{
          background:
            "radial-gradient(1400px 900px at 12% -8%, rgb(64 68 88 / 0.30), transparent 62%), radial-gradient(900px 700px at 100% 0%, rgb(40 42 56 / 0.22), transparent 60%)",
        }}
      />
      {/* Realm horizon glow — animates via the registered --k-realm property */}
      <div
        className="absolute inset-0"
        style={{
          opacity: glow,
          background:
            "radial-gradient(1100px 620px at 78% 112%, color-mix(in oklab, var(--k-realm) 22%, transparent), transparent 68%), radial-gradient(700px 420px at 18% 108%, color-mix(in oklab, var(--k-realm) 9%, transparent), transparent 70%)",
        }}
      />
      {contours && (
        <svg className="absolute inset-0 size-full" viewBox="0 0 1600 1000" preserveAspectRatio="xMidYMid slice">
          <defs>
            <radialGradient id="k-fade" cx="70%" cy="38%" r="75%">
              <stop offset="0%" stopColor="white" stopOpacity="1" />
              <stop offset="100%" stopColor="white" stopOpacity="0.15" />
            </radialGradient>
            <mask id="k-mask">
              <rect width="1600" height="1000" fill="url(#k-fade)" />
            </mask>
          </defs>
          <g fill="none" mask="url(#k-mask)">
            {paths.map((p, i) => (
              <path
                key={i}
                d={p.d}
                stroke="white"
                strokeOpacity={p.major ? 0.07 : 0.035}
                strokeWidth={p.major ? 1.1 : 0.8}
                vectorEffect="non-scaling-stroke"
              />
            ))}
          </g>
        </svg>
      )}
      {style === "grid" && (
        <div
          className="absolute inset-0"
          style={{
            backgroundImage:
              "linear-gradient(rgb(255 255 255 / 0.045) 1px, transparent 1px), linear-gradient(90deg, rgb(255 255 255 / 0.045) 1px, transparent 1px)",
            backgroundSize: "48px 48px",
            maskImage: "radial-gradient(120% 90% at 50% 30%, black 40%, transparent 85%)",
          }}
        />
      )}
      {/* Vignette */}
      <div
        className="absolute inset-0"
        style={{ background: "radial-gradient(130% 100% at 50% 40%, transparent 55%, rgb(0 0 0 / var(--k-vignette)))" }}
      />
      {grain && <div className="absolute inset-0 opacity-[0.035]" style={{ backgroundImage: grainTile() }} />}
    </div>
  );
}

export const WallpaperCanvas = memo(WallpaperCanvasImpl);
