import { useId } from "react";

/**
 * Topographic "altitude" contours, the same deterministic generator as the shell wallpaper
 * (apps/shell/src/components/WallpaperCanvas.tsx). Pure function of its inputs, so it renders
 * identically on the server (prerender) and the client.
 */
function contourPaths(cx: number, cy: number, rings: number, step: number, seed: number, squash = 1.38) {
  const out: { d: string; major: boolean }[] = [];
  for (let k = 0; k < rings; k++) {
    const base = 40 + k * step;
    // Point density follows ring size (~1 vertex per 40 units of circumference), integer coords:
    // keeps the prerendered HTML small with no visible faceting.
    const N = Math.max(32, Math.min(120, Math.round((base * 2 * Math.PI * 1.2) / 40)));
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
      const x = cx + Math.cos(t) * r * squash;
      const y = cy + Math.sin(t) * r;
      d += `${i ? "L" : "M"}${Math.round(x)} ${Math.round(y)}`;
    }
    out.push({ d: d + "Z", major: k % 5 === 4 });
  }
  return out;
}

export type ContourField = { cx: number; cy: number; rings: number; step: number; seed: number };

export function Contours({
  fields,
  width = 1600,
  height = 1000,
  focus = { x: "70%", y: "38%" },
  strength = 1,
  className = "",
}: {
  fields: ContourField[];
  width?: number;
  height?: number;
  focus?: { x: string; y: string };
  strength?: number;
  className?: string;
}) {
  const id = useId().replace(/[^a-zA-Z0-9_-]/g, "");
  const paths = fields.flatMap((f) => contourPaths(f.cx, f.cy, f.rings, f.step, f.seed));
  return (
    <svg
      className={`pointer-events-none absolute inset-0 size-full ${className}`}
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="xMidYMid slice"
      aria-hidden="true"
      focusable="false"
    >
      <defs>
        <radialGradient id={`f${id}`} cx={focus.x} cy={focus.y} r="70%">
          <stop offset="0%" stopColor="white" stopOpacity="1" />
          <stop offset="100%" stopColor="white" stopOpacity="0" />
        </radialGradient>
        <mask id={`m${id}`}>
          <rect width={width} height={height} fill={`url(#f${id})`} />
        </mask>
      </defs>
      <g fill="none" mask={`url(#m${id})`}>
        {paths.map((p, i) => (
          <path
            key={i}
            d={p.d}
            stroke="white"
            strokeOpacity={(p.major ? 0.085 : 0.042) * strength}
            strokeWidth={p.major ? 1.1 : 0.8}
            vectorEffect="non-scaling-stroke"
          />
        ))}
      </g>
    </svg>
  );
}
