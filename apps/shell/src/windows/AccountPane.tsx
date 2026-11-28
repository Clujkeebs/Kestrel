import { useState } from "react";
import { deleteAccount, serverMe, signOut } from "../lib/server";

/** Kestrel on a server: who's signed in, sign out, or delete the account and everything in it. */
export function AccountPane() {
  const me = serverMe();
  const [confirming, setConfirming] = useState(false);
  const [pass, setPass] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const remove = async () => {
    setBusy(true);
    setError(null);
    const err = await deleteAccount(pass);
    setBusy(false);
    setPass("");
    if (err) return setError(err);
    window.location.reload();
  };

  return (
    <div data-testid="account-pane">
      <h2 className="text-[18px] font-semibold tracking-[-0.015em] text-ink">Account</h2>
      <p className="mt-1 mb-6 text-[12.5px] text-mute">
        This Kestrel runs on a server. Your realms, widgets, apps, files, memory and keys belong to this account only.
      </p>
      <div className="rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]">
        <div className="k-label mb-1">Signed in as</div>
        <div className="text-[14px] text-ink">{me?.username ?? "—"}</div>
        <p className="mt-2 text-[12px] text-mute">
          {me?.owner
            ? "You own this server, so you also get the Terminal, the agent's shell tool and MCP servers."
            : "The Terminal and MCP servers are only for the server's owner: they run programs on the server itself."}
        </p>
        <button className="k-btn mt-4" onClick={() => void signOut()}>
          Sign out
        </button>
      </div>

      <div className="mt-6 rounded-[12px] bg-danger/[0.06] p-4 shadow-[inset_0_0_0_1px_rgb(255_69_58/0.18)]">
        <div className="text-[13px] font-medium text-ink">Delete account</div>
        <p className="mt-1 text-[12px] text-mute">Removes this account and everything in it from the server. This can't be undone.</p>
        {!confirming ? (
          <button className="k-btn mt-3 !text-danger" onClick={() => setConfirming(true)}>
            Delete account…
          </button>
        ) : (
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <input
              type="password"
              className="k-input max-w-[240px]"
              placeholder="Your password"
              aria-label="Password to confirm"
              value={pass}
              onChange={(e) => setPass(e.target.value)}
              autoComplete="current-password"
            />
            <button className="k-btn !text-danger" disabled={busy || !pass} onClick={() => void remove()}>
              {busy ? "Deleting…" : "Delete forever"}
            </button>
            <button className="k-btn" onClick={() => setConfirming(false)}>
              Cancel
            </button>
          </div>
        )}
        {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
      </div>
    </div>
  );
}
