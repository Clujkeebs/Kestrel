import { useEffect, useRef, useState, type ReactNode } from "react";
import { KestrelGlyph } from "./KestrelGlyph";
import { markHealthy } from "../lib/bootGuard";
import { loadMe, serverInfo, signIn, type ServerInfo } from "../lib/server";

/**
 * Kestrel on a server: sign in (or create your account) before the OS loads. Each account
 * is its own Kestrel — its own realms, widgets, apps, files, memory and keys.
 */
export function ServerGate({ children }: { children: ReactNode }) {
  const [state, setState] = useState<"loading" | "out" | "in">("loading");

  useEffect(() => {
    void loadMe()
      .then((me) => setState(me ? "in" : "out"))
      .catch(() => setState("out"));
    const out = () => setState("out");
    window.addEventListener("kestrel:signed-out", out);
    return () => window.removeEventListener("kestrel:signed-out", out);
  }, []);

  if (state === "loading") return <div className="h-full w-full bg-wall" />;
  // The OS boots fresh after signing in, so every store loads this account's data.
  if (state === "out") return <SignIn onDone={() => window.location.reload()} />;
  return <>{children}</>;
}

function SignIn({ onDone }: { onDone: () => void }) {
  const [info, setInfo] = useState<ServerInfo | null>(null);
  // Arriving from the homepage's "Start free" (?start): open on "Create account".
  const fromStart = typeof window !== "undefined" && new URLSearchParams(window.location.search).has("start");
  const [create, setCreate] = useState(fromStart);
  const [user, setUser] = useState("");
  const [pass, setPass] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const userRef = useRef<HTMLInputElement>(null);
  // Once the person picks "Create" or "Sign in", a slow server answer must not flip it back.
  const chose = useRef(fromStart);

  // A sign-in screen that's up is a healthy boot (Safe Mode only counts crashes).
  useEffect(markHealthy, []);
  useEffect(() => {
    void serverInfo()
      .then((i) => {
        setInfo(i);
        if (!chose.current) setCreate(i.firstAccount);
      })
      .catch(() => setError("Can't reach this Kestrel server."));
    userRef.current?.focus();
  }, []);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    const err = await signIn(user, pass, create).catch(() => "Can't reach this Kestrel server.");
    setBusy(false);
    if (err) {
      setError(err);
      setPass("");
      return;
    }
    onDone();
  };

  const canCreate = info?.signup ?? true;
  return (
    <div className="relative grid h-full w-full place-items-center overflow-hidden bg-wall px-4" data-testid="server-signin">
      <div
        aria-hidden
        className="pointer-events-none absolute top-1/2 left-1/2 size-[620px] -translate-x-1/2 -translate-y-1/2 rounded-full opacity-40 blur-[120px]"
        style={{ background: "radial-gradient(circle, var(--k-accent) 0%, transparent 65%)" }}
      />
      <form onSubmit={submit} className="k-glass-strong k-shadow-pop relative w-full max-w-[380px] rounded-[18px] p-7">
        <div className="mb-6 flex items-center gap-3">
          <KestrelGlyph size={30} className="text-accent" />
          <div>
            <div className="text-[17px] font-semibold tracking-[-0.015em] text-ink">
              {create ? "Create your Kestrel" : "Sign in to Kestrel"}
            </div>
            <div className="text-[12px] text-mute">
              {create
                ? info?.firstAccount
                  ? "You're first here, so this server is yours."
                  : "Your own OS: your spaces, apps and agents."
                : "Your computer that works on its own: your list, your apps, agents that keep going while you're away."}
            </div>
          </div>
        </div>
        <label className="k-label mb-1.5 block" htmlFor="k-user">
          Email or username
        </label>
        <input
          id="k-user"
          ref={userRef}
          className="k-input mb-3"
          value={user}
          onChange={(e) => setUser(e.target.value)}
          autoComplete="username"
          autoCapitalize="none"
          autoCorrect="off"
          spellCheck={false}
          inputMode="email"
        />
        <label className="k-label mb-1.5 block" htmlFor="k-pass">
          Password
        </label>
        <input
          id="k-pass"
          type="password"
          className="k-input"
          value={pass}
          onChange={(e) => setPass(e.target.value)}
          autoComplete={create ? "new-password" : "current-password"}
          autoCapitalize="none"
          autoCorrect="off"
          spellCheck={false}
        />
        {create && <p className="mt-1.5 text-[11.5px] text-faint">At least 8 characters. Any characters work.</p>}
        {error && (
          <p role="alert" className="mt-3 text-[12px] text-danger">
            {error}
          </p>
        )}
        <button type="submit" className="k-btn k-btn-accent mt-5 !h-9 w-full justify-center" disabled={busy || !user.trim() || !pass}>
          {busy ? "One moment…" : create ? "Create account" : "Sign in"}
        </button>
        {create && info?.site && (
          <p className="mt-2.5 text-center text-[11px] leading-snug text-faint" data-testid="signup-terms">
            By creating an account you agree to the{" "}
            <a href={`${info.site}/terms.html`} target="_blank" rel="noopener" className="text-mute underline-offset-2 hover:underline">
              Terms
            </a>{" "}
            and{" "}
            <a href={`${info.site}/privacy.html`} target="_blank" rel="noopener" className="text-mute underline-offset-2 hover:underline">
              Privacy
            </a>
            .
          </p>
        )}
        {(canCreate || create) && (
          <p className="mt-4 text-center text-[12px] text-mute">
            {create ? "Already have an account? " : "New here? "}
            <button
              type="button"
              className="text-accent hover:underline"
              onClick={() => {
                chose.current = true;
                setCreate(!create);
                setError(null);
              }}
            >
              {create ? "Sign in" : "Create an account"}
            </button>
          </p>
        )}
      </form>
    </div>
  );
}
