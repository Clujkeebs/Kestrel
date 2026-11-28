import { useEffect, useState } from "react";
import { Cloud, FolderSync, Lock, RefreshCw } from "lucide-react";
import type { CloudStatus, SyncInfo, SyncOutcome } from "@kestrel/protocols";
import { cloud, inTauri, onSync, sync } from "../lib/host";
import { relativeTime } from "../lib/time";
import { useMutations } from "../stores/mutationStore";
import { useRealms } from "../stores/realmStore";

const err = (e: unknown) => (e instanceof Error ? e.message : String(e));

function summary(o: SyncOutcome): string {
  const m = o.merged;
  const parts = [
    m.realms && `${m.realms} realm${m.realms === 1 ? "" : "s"}`,
    m.messages && `${m.messages} message${m.messages === 1 ? "" : "s"}`,
    m.memory && `${m.memory} memor${m.memory === 1 ? "y" : "ies"}`,
    m.widgets && `${m.widgets} widget${m.widgets === 1 ? "" : "s"}`,
    m.recipes && `${m.recipes} recipe${m.recipes === 1 ? "" : "s"}`,
    m.apps && `${m.apps} app${m.apps === 1 ? "" : "s"}`,
    m.deleted && `${m.deleted} deletion${m.deleted === 1 ? "" : "s"}`,
  ].filter(Boolean);
  return parts.length ? `Brought in ${parts.join(", ")}.` : "Everything was already up to date.";
}

/**
 * Kestrel Cloud: use the same account you made on your Kestrel server (from an iPad,
 * a phone, anywhere) on this computer. Rust signs in, keeps the session and the
 * account's sync passphrase in the keychain, and trades encrypted snapshots every 5 min.
 */
function KestrelCloud() {
  const [st, setSt] = useState<CloudStatus | null>(null);
  const [url, setUrl] = useState("");
  const [user, setUser] = useState("");
  const [pass, setPass] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const load = () =>
    void cloud
      .status()
      .then(setSt)
      .catch(() => setSt({ connected: false }));
  useEffect(load, []);
  const run = async (fn: () => Promise<SyncOutcome | void>) => {
    setBusy(true);
    setError(null);
    setNote(null);
    try {
      const out = await fn();
      if (out) {
        setNote(summary(out));
        void useRealms.getState().syncFromCore();
        void useMutations.getState().load();
      }
      setPass("");
      load();
    } catch (e) {
      setError(err(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div
      className="mb-7 max-w-[560px] rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]"
      data-testid="kestrel-cloud"
    >
      <div className="mb-1 flex items-center gap-2 text-[13px] font-medium text-ink">
        <Cloud className="size-4 text-accent" strokeWidth={1.75} /> Kestrel Cloud
      </div>
      {st?.connected ? (
        <>
          <p className="text-[12px] text-mute">
            Signed in as <span className="text-ink">{st.username}</span> on{" "}
            <span className="font-mono text-ink/90">{st.url?.replace(/^https?:\/\//, "")}</span>. Your realms, chats, memory, widgets, apps,
            recipes and routines follow you between here and the cloud, every 5 minutes.
          </p>
          <div className="mt-3 flex gap-2">
            <button className="k-btn k-btn-accent" disabled={busy} onClick={() => void run(() => cloud.now())}>
              <RefreshCw className={`size-3.5 ${busy ? "animate-spin" : ""}`} /> Sync now
            </button>
            <button className="k-btn" disabled={busy} onClick={() => void run(() => cloud.disconnect())}>
              Disconnect
            </button>
          </div>
        </>
      ) : (
        <>
          <p className="mb-3 text-[12px] text-mute">
            Started Kestrel on an iPad or phone? Sign in with the same account and everything you set up there moves to this computer — and
            keeps moving both ways.
          </p>
          <div className="grid gap-2">
            <input
              className="k-input font-mono"
              aria-label="Kestrel Cloud address"
              placeholder="your-kestrel.up.railway.app"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              autoCapitalize="none"
              spellCheck={false}
            />
            <input
              className="k-input"
              aria-label="Cloud username"
              placeholder="Username or email"
              value={user}
              onChange={(e) => setUser(e.target.value)}
              autoCapitalize="none"
              spellCheck={false}
            />
            <input
              className="k-input"
              type="password"
              aria-label="Cloud password"
              placeholder="Password"
              value={pass}
              onChange={(e) => setPass(e.target.value)}
            />
          </div>
          <button
            className="k-btn k-btn-accent mt-3"
            disabled={!inTauri() || busy || !url.trim() || !user.trim() || !pass}
            onClick={() => void run(() => cloud.connect(url.trim(), user.trim(), pass))}
          >
            {busy ? "Connecting…" : "Connect and sync"}
          </button>
        </>
      )}
      {note && <p className="mt-2 text-[12px] text-ink">{note}</p>}
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </div>
  );
}

/** Sprint 5 — end-to-end encrypted sync through any folder you already sync. */
export function SyncPane() {
  const [info, setInfo] = useState<SyncInfo | null>(null);
  const [folder, setFolder] = useState("");
  const [pass, setPass] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [last, setLast] = useState<SyncOutcome | null>(null);
  const desktop = inTauri();

  const refresh = async () => {
    try {
      const i = await sync.status();
      setInfo(i);
      setFolder((f) => f || i.folder || "");
    } catch (e) {
      setError(err(e));
    }
  };

  useEffect(() => {
    if (!desktop) return;
    void refresh();
    let off: (() => void) | undefined;
    void onSync((o) => {
      setLast(o);
      void refresh();
      void useRealms.getState().syncFromCore();
      void useMutations.getState().load();
    }).then((u) => (off = u));
    return () => off?.();
  }, [desktop]);

  const act = async (fn: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
      await refresh();
    } catch (e) {
      setError(err(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <header className="mb-5">
        <h2 className="text-[17px] font-semibold tracking-[-0.015em] text-ink">Sync</h2>
        <p className="mt-1 max-w-[540px] text-[12.5px] leading-relaxed text-mute">
          Keep every Kestrel you own in step — realms, chats, memory, widgets and Ghost-Tab recipes. Pick any folder you already sync
          (iCloud Drive, Dropbox, Syncthing, a USB stick). Each device writes one encrypted file there; no Kestrel server ever sees your
          data.
        </p>
      </header>
      <div className="mb-5 flex items-start gap-2.5 rounded-[10px] bg-black/20 px-3.5 py-3 text-[12px] leading-relaxed text-mute shadow-[inset_0_0_0_1px_rgb(255_255_255/0.05)]">
        <Lock className="mt-0.5 size-4 shrink-0 text-accent" strokeWidth={1.75} />
        <span>
          Encrypted in kestrel-core with <span className="font-mono text-ink/90">age</span> (scrypt passphrase) before it leaves this
          machine. The passphrase lives in your OS keychain. API keys and Ghost-Tab logins never sync. Lose the passphrase and the files
          can't be opened — by anyone, including us.
        </span>
      </div>
      {!desktop && (
        <p className="mb-5 text-[12.5px] text-mute">Sync runs in the desktop app — it encrypts kestrel-core's realm database.</p>
      )}

      <KestrelCloud />
      <div className="k-label mb-3">Or sync through a folder</div>

      <div className="k-label mb-2">1 · Sync folder</div>
      <div className="mb-5 flex max-w-[560px] gap-2">
        <input
          className="k-input flex-1 font-mono"
          aria-label="Sync folder"
          placeholder="~/Dropbox/Kestrel"
          value={folder}
          onChange={(e) => setFolder(e.target.value)}
        />
        <button
          className="k-btn shrink-0"
          disabled={!desktop || busy || !folder.trim()}
          onClick={() => void act(() => sync.setFolder(folder.trim()))}
        >
          <FolderSync className="size-3.5" strokeWidth={1.75} /> Use folder
        </button>
      </div>

      <div className="k-label mb-2">
        2 · Passphrase {info?.hasPassphrase && <span className="ml-1 text-accent normal-case">· saved in keychain</span>}
      </div>
      <div className="mb-1.5 flex max-w-[560px] gap-2">
        <input
          className="k-input flex-1"
          type="password"
          aria-label="Sync passphrase"
          placeholder={info?.hasPassphrase ? "•••••••••••• (enter a new one to change it)" : "Same on every device — 4+ random words"}
          value={pass}
          onChange={(e) => setPass(e.target.value)}
          autoComplete="new-password"
        />
        <button
          className="k-btn shrink-0"
          disabled={!desktop || busy || !pass}
          onClick={() =>
            void act(async () => {
              await sync.setPassphrase(pass);
              setPass("");
            })
          }
        >
          Save
        </button>
        {info?.hasPassphrase && (
          <button className="k-btn shrink-0" disabled={busy} onClick={() => void act(() => sync.forgetPassphrase())}>
            Forget
          </button>
        )}
      </div>
      <p className="mb-5 text-[11.5px] text-faint">Use the same passphrase on each device. Kestrel never shows it again.</p>

      <div className="flex items-center gap-3">
        <button
          className="k-btn k-btn-accent"
          disabled={!desktop || busy || !info?.folder || !info.hasPassphrase}
          onClick={() => void act(async () => setLast(await sync.now()))}
        >
          <RefreshCw className={`size-3.5 ${busy ? "animate-spin" : ""}`} strokeWidth={1.75} /> Sync now
        </button>
        <span className="text-[12px] text-mute" data-testid="sync-status">
          {info?.lastSyncAt
            ? `Last synced ${relativeTime(info.lastSyncAt)} · then every 5 minutes`
            : info?.folder
              ? "Not synced yet"
              : "Pick a folder to start"}
        </span>
      </div>

      {last && (
        <p className="mt-3 text-[12px] text-ink/85" data-testid="sync-result">
          {summary(last)}
          {last.problems.length > 0 && <span className="block text-[#ff8a7a]">{last.problems.join(" · ")}</span>}
          {last.merged.rejected.length > 0 && (
            <span className="block text-mute">Refused (failed validation): {last.merged.rejected.join(", ")}</span>
          )}
        </p>
      )}

      {info && (
        <div className="mt-6">
          <div className="k-label mb-2">Devices</div>
          <ul className="space-y-1 text-[12.5px]">
            <li className="text-ink">
              {info.deviceName} <span className="text-faint">· this device</span>
            </li>
            {info.peers.map((p) => (
              <li key={p.deviceId} className="text-ink/85">
                {p.deviceName} <span className="text-faint">· last wrote {relativeTime(p.exportedAt)}</span>
              </li>
            ))}
            {info.peers.length === 0 && <li className="text-faint">No other devices seen in the folder yet.</li>}
          </ul>
        </div>
      )}
      {error && <p className="mt-4 text-[12px] text-[#ff8a7a]">{error}</p>}
    </>
  );
}
