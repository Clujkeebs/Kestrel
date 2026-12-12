/**
 * Boot health check. Every boot counts as an attempt until the desktop has
 * mounted and stayed up briefly; three failed attempts in a row start the next
 * boot in Safe Mode (window layout reset, desktop widgets off). Layout-only
 * state — nothing here can lose docs, realms or keys.
 */
const KEY = "kestrel.boot";
const HEALTHY_AFTER_MS = 1500;
const MAX_FAILED = 3;

interface BootState {
  attempts: number;
}

function read(): BootState {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "null") as Partial<BootState> | null;
    return { attempts: Number.isFinite(v?.attempts) ? Math.max(0, Math.min(99, Number(v!.attempts))) : 0 };
  } catch {
    return { attempts: 0 };
  }
}

function write(s: BootState) {
  try {
    localStorage.setItem(KEY, JSON.stringify(s));
  } catch {
    /* storage blocked: boot normally */
  }
}

let safe = false;

/** Call once, before the first render. Returns true when this boot is in Safe Mode. */
export function beginBoot(): boolean {
  const s = read();
  const attempts = s.attempts + 1;
  safe = attempts >= MAX_FAILED;
  write({ attempts });
  if (safe) {
    try {
      for (const k of ["kestrel.windows", "kestrel.windows.phone", "kestrel.windows.tablet"]) localStorage.removeItem(k);
    } catch {
      /* ignore */
    }
  }
  return safe;
}

/** Called by the Desktop once it has mounted: if it's still alive shortly after, the boot was healthy. */
export function markHealthy() {
  window.setTimeout(() => write({ attempts: 0 }), HEALTHY_AFTER_MS);
}

export const inSafeMode = () => safe;

export function leaveSafeMode() {
  write({ attempts: 0 });
  window.location.reload();
}
