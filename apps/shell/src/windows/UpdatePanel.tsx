import { useState } from "react";
import { Download, RefreshCw, ShieldCheck } from "lucide-react";
import type { UpdateInfo } from "@kestrel/protocols";
import { inServer, inTauri, updates } from "../lib/host";

const mb = (n: number | null) => (n ? `${(n / 1024 / 1024).toFixed(0)} MB` : "");

/** About → Software update. Checks GitHub Releases; installs only checksum-verified builds. */
export function UpdatePanel() {
  const [info, setInfo] = useState<UpdateInfo | null | undefined>(undefined);
  const [busy, setBusy] = useState<"check" | "install" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<string | null>(null);

  const run = async (kind: "check" | "install", fn: () => Promise<void>) => {
    setBusy(kind);
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(null);
    }
  };

  if (inServer()) {
    return <p className="text-[12px] text-faint">This Kestrel runs on a server, which its owner updates. Nothing to install here.</p>;
  }
  if (!inTauri()) {
    return <p className="text-[12px] text-faint">Updates are handled by the desktop app (or re-run kestrel.sh's installer).</p>;
  }

  return (
    <div className="text-left" data-testid="update-panel">
      <div className="flex items-center gap-2">
        <button className="k-btn" disabled={busy !== null} onClick={() => void run("check", async () => setInfo(await updates.check()))}>
          <RefreshCw className={`size-3.5 ${busy === "check" ? "animate-spin" : ""}`} strokeWidth={1.75} /> Check for updates
        </button>
        {info === null && <span className="text-[12px] text-mute">No release has been published yet.</span>}
        {info && !info.newer && <span className="text-[12px] text-mute">You're up to date ({info.current}).</span>}
      </div>
      {info?.newer && (
        <div className="mt-3 rounded-[10px] bg-white/[0.03] p-3.5 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]">
          <div className="text-[13px] text-ink">
            Kestrel {info.latest} is available <span className="text-faint">· you have {info.current}</span>
          </div>
          {info.notes && <p className="mt-1.5 line-clamp-4 text-[12px] whitespace-pre-line text-mute">{info.notes}</p>}
          <div className="mt-3 flex flex-wrap items-center gap-2">
            {info.assetName && info.sumsUrl ? (
              <button
                className="k-btn k-btn-accent"
                disabled={busy !== null}
                onClick={() => void run("install", async () => setDone(await updates.install()))}
              >
                <Download className="size-3.5" strokeWidth={1.75} />{" "}
                {busy === "install" ? "Downloading & verifying…" : `Download & verify ${mb(info.assetSize)}`}
              </button>
            ) : (
              <span className="text-[12px] text-mute">
                {info.assetName
                  ? "This release isn't verifiable yet (no SHA256SUMS) — try again shortly."
                  : "No installer for your platform in this release yet."}
              </span>
            )}
          </div>
          <p className="mt-2 flex items-center gap-1.5 text-[11px] text-faint">
            <ShieldCheck className="size-3 text-accent" /> Downloaded by kestrel-core and checked against the release's SHA256SUMS before
            it's opened.
          </p>
        </div>
      )}
      {done && (
        <p className="mt-3 text-[12px] text-ink/85" data-testid="update-done">
          Verified and opened <span className="font-mono">{done}</span>. Finish the install there, then reopen Kestrel — your realms and
          data stay put.
        </p>
      )}
      {error && <p className="mt-3 text-[12px] text-danger">{error}</p>}
    </div>
  );
}
