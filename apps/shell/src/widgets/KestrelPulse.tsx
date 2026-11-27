import { useEffect, useRef } from "react";
import { useAgentStats, useClock, useReducedMotion, useTokenRoi, WidgetCard, WidgetLabel } from "../widget-sdk";

const BOOT = Date.now();

/**
 * Live agent heartbeat. The trace idles flat with a resting beat; it will
 * spike with real agent activity once the gateway is streaming (Sprint 1).
 */
export function KestrelPulse() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const { agents, ghostTabs } = useAgentStats();
  const roi = useTokenRoi();
  const reduce = useReducedMotion();
  const now = useClock(1000);

  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const ctx = el.getContext("2d");
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const W = el.clientWidth;
    const H = el.clientHeight;
    el.width = W * dpr;
    el.height = H * dpr;
    ctx.scale(dpr, dpr);
    let accent = getComputedStyle(document.documentElement).getPropertyValue("--k-accent").trim() || "#FF5500";
    let frame = 0;
    let raf = 0;
    let idle = 0;
    const schedule = () => {
      if (reduce) return;
      if (document.hidden) idle = window.setTimeout(schedule, 500);
      else raf = requestAnimationFrame(draw);
    };
    const PERIOD = 2.4;
    const beat = (p: number) => {
      // p in [0,1) within a beat; sharp ECG-ish blip around p≈0.12
      const g = (c: number, w: number, a: number) => a * Math.exp(-((p - c) ** 2) / (2 * w * w));
      return g(0.08, 0.012, -0.18) + g(0.12, 0.009, 1) + g(0.16, 0.014, -0.35) + g(0.32, 0.04, 0.16);
    };
    const draw = (tms: number) => {
      if (frame++ % 30 === 0) accent = getComputedStyle(document.documentElement).getPropertyValue("--k-accent").trim() || accent;
      const t = tms / 1000;
      ctx.clearRect(0, 0, W, H);
      const mid = H * 0.58;
      const amp = H * 0.42;
      const grad = ctx.createLinearGradient(0, 0, W, 0);
      grad.addColorStop(0, "transparent");
      grad.addColorStop(0.55, accent);
      grad.addColorStop(1, accent);
      ctx.beginPath();
      for (let x = 0; x <= W; x += 1.5) {
        const sec = t - (W - x) / 70;
        const p = (((sec % PERIOD) + PERIOD) % PERIOD) / PERIOD;
        const y = mid - beat(p) * amp + Math.sin(sec * 7.3) * 0.6;
        x === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y);
      }
      ctx.strokeStyle = grad;
      ctx.lineWidth = 1.5;
      ctx.lineJoin = "round";
      ctx.shadowColor = accent;
      ctx.shadowBlur = 8;
      ctx.stroke();
      // Leading head dot
      const pHead = (((t % PERIOD) + PERIOD) % PERIOD) / PERIOD;
      ctx.beginPath();
      ctx.arc(W - 1.5, mid - beat(pHead) * amp, 2.2, 0, Math.PI * 2);
      ctx.fillStyle = accent;
      ctx.fill();
      schedule();
    };
    raf = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(raf);
      window.clearTimeout(idle);
    };
  }, [reduce]);

  const up = Math.floor((now.getTime() - BOOT) / 1000);
  const uptime = `${String(Math.floor(up / 3600)).padStart(2, "0")}:${String(Math.floor((up % 3600) / 60)).padStart(2, "0")}:${String(up % 60).padStart(2, "0")}`;

  return (
    <WidgetCard className="w-[272px] p-3.5">
      <div className="flex items-center justify-between">
        <WidgetLabel>Kestrel · Pulse</WidgetLabel>
        <span className="flex items-center gap-1.5 text-[10.5px] text-faint">
          <span className="size-[5px] animate-k-pulse rounded-full bg-accent" /> hovering
        </span>
      </div>
      <canvas ref={canvas} className="mt-2 h-[54px] w-full" />
      <div className="mt-2 grid grid-cols-3 gap-2 font-mono text-[11px] tabular-nums">
        <div>
          <div className="text-[15px] text-ink">{agents}</div>
          <div className="text-faint">agents</div>
        </div>
        <div>
          <div className="text-[15px] text-ink">{ghostTabs}</div>
          <div className="text-faint">ghost-tabs</div>
        </div>
        <div>
          <div className="text-[15px] text-ink">{roi.efficiencyMultiplier.toFixed(1)}×</div>
          <div className="text-faint">{uptime}</div>
        </div>
      </div>
    </WidgetCard>
  );
}
