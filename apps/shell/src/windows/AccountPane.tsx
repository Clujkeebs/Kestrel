import { useEffect, useState } from "react";
import { deleteAccount, serverMe, signOut } from "../lib/server";
import { disablePush, enablePush, pushState, testPush, type PushState } from "../lib/notifications";

const PUSH_TEXT: Record<PushState, string> = {
  unsupported: "This browser can't receive notifications.",
  "needs-install": "On iPhone and iPad, add Kestrel to your Home Screen first (Share → Add to Home Screen), then open it from there.",
  off: "Get a notification when a routine finishes, an agent needs your OK, or a reply is ready while Kestrel is closed.",
  blocked: "Notifications are blocked for Kestrel in this device's settings. Allow them there, then come back.",
  on: "On for this device. Kestrel notifies you when work finishes or needs you while it's closed.",
};

function Notifications() {
  const [state, setState] = useState<PushState | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const refresh = () => void pushState().then(setState);
  useEffect(refresh, []);
  const run = async (fn: () => Promise<unknown>, done?: string) => {
    setBusy(true);
    setNote(null);
    try {
      await fn();
      if (done) setNote(done);
    } catch (e) {
      setNote(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
      refresh();
    }
  };
  return (
    <div className="mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]" data-testid="push-pane">
      <div className="text-[13px] font-medium text-ink">Notifications on this device</div>
      <p className="mt-1 text-[12px] text-mute">{state ? PUSH_TEXT[state] : "Checking…"}</p>
      <div className="mt-3 flex flex-wrap gap-2">
        {state === "off" && (
          <button
            className="k-btn k-btn-accent"
            disabled={busy}
            onClick={() => void run(enablePush, "Notifications are on for this device.")}
          >
            Turn on notifications
          </button>
        )}
        {state === "on" && (
          <>
            <button
              className="k-btn"
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  if (!(await testPush())) throw new Error("The test didn't reach this device. Try turning notifications off and on.");
                }, "Sent. It should appear in a few seconds.")
              }
            >
              Send a test
            </button>
            <button className="k-btn" disabled={busy} onClick={() => void run(disablePush)}>
              Turn off
            </button>
          </>
        )}
      </div>
      {note && <p className="mt-2 text-[12px] text-mute">{note}</p>}
    </div>
  );
}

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

      <Notifications />

      <div className="mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]">
        <div className="text-[13px] font-medium text-ink">Use this account on a computer</div>
        <p className="mt-1 text-[12px] text-mute">
          Install the Kestrel desktop app, open Settings → Sync → Kestrel Cloud, and sign in with this same username and password. Your
          realms, chats, memory, widgets, apps, recipes and routines move over and stay in step both ways, end-to-end encrypted. Nothing to
          set up again.
        </p>
        <div className="mt-2 font-mono text-[11.5px] text-faint">Address: {window.location.host}</div>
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
