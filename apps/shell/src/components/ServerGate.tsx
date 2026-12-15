import { useEffect, useRef, useState, type ReactNode } from "react";
import { KeyRound } from "lucide-react";
import { KestrelGlyph } from "./KestrelGlyph";
import { markHealthy } from "../lib/bootGuard";
import {
  loadMe,
  needsCode,
  newRecoveryCode,
  passkeySignIn,
  passkeysSupported,
  recoverAccount,
  serverInfo,
  signIn,
  type ServerInfo,
} from "../lib/server";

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
  const [otp, setOtp] = useState<string | null>(null);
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
    const err = await signIn(user, pass, create, otp ?? undefined).catch(() => "Can't reach this Kestrel server.");
    if (err) {
      setBusy(false);
      // Password right, code next: keep the password and ask for the code (no error on the first ask).
      if (needsCode) {
        if (otp !== null) setError(err);
        setOtp("");
        return;
      }
      setError(err);
      setPass("");
      setOtp(null);
      return;
    }
    // A new account gets its recovery code first: the only way back in without email.
    if (create) {
      const c = await newRecoveryCode().catch(() => null);
      setBusy(false);
      if (c) return setCode(c);
    }
    onDone();
  };
  const [code, setCode] = useState<string | null>(null);
  const [forgot, setForgot] = useState(false);
  if (code) return <RecoveryCode code={code} onDone={onDone} />;
  if (forgot) return <Forgot onDone={onDone} onBack={() => setForgot(false)} />;

  const canCreate = info?.signup ?? true;
  return (
    <div className="relative grid h-full w-full place-items-center overflow-hidden bg-wall px-4" data-testid="server-signin">
      <div
        aria-hidden
        className="pointer-events-none absolute top-1/2 left-1/2 size-[620px] -translate-x-1/2 -translate-y-1/2 rounded-full opacity-40 blur-[120px]"
        style={{ background: "radial-gradient(circle, var(--k-accent) 0%, transparent 65%)" }}
      />
      <form onSubmit={submit} className="k-glass-strong k-shadow-pop relative w-full max-w-[380px] rounded-[18px] p-7">
        <div className="mb-6 flex items-start gap-3">
          <KestrelGlyph size={30} className="-mt-[3px] shrink-0 text-accent" />
          <div>
            <div className="text-[17px] font-semibold tracking-[-0.015em] text-ink">
              {create ? "Create your Kestrel account" : "Sign in to Kestrel"}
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
        {otp !== null && (
          <>
            <label className="k-label mt-3 mb-1.5 block" htmlFor="k-otp">
              Code from your authenticator app
            </label>
            <input
              id="k-otp"
              autoFocus
              className="k-input font-mono tracking-[0.2em]"
              value={otp}
              onChange={(e) => setOtp(e.target.value.replace(/[^\d ]/g, "").slice(0, 7))}
              inputMode="numeric"
              autoComplete="one-time-code"
              placeholder="123 456"
            />
            <p className="mt-1.5 text-[11.5px] text-faint">Lost the phone? Use Forgot your password with your recovery code.</p>
          </>
        )}
        {error && (
          <p role="alert" className="mt-3 text-[12px] text-danger">
            {error}
          </p>
        )}
        <button
          type="submit"
          className="k-btn k-btn-accent mt-5 !h-9 w-full justify-center"
          disabled={busy || !user.trim() || !pass || (otp !== null && otp.replace(/\D/g, "").length !== 6)}
        >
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
        {!create && passkeysSupported() && (
          <button
            type="button"
            className="k-btn mt-2 !h-9 w-full justify-center"
            disabled={busy}
            onClick={() => {
              setBusy(true);
              setError(null);
              void passkeySignIn()
                .catch(() => "Can't reach this Kestrel server.")
                .then((err) => {
                  setBusy(false);
                  if (err === null) onDone();
                  else if (err) setError(err);
                });
            }}
          >
            <KeyRound className="size-4" />
            Sign in with a passkey
          </button>
        )}
        {!create && (
          <p className="mt-3 text-center text-[12px]">
            <button type="button" className="text-mute hover:text-ink hover:underline" onClick={() => setForgot(true)}>
              Forgot your password?
            </button>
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
        {info?.site && (
          <p className="mt-2 text-center text-[12px]">
            <a href={info.site} className="text-faint underline-offset-2 hover:text-ink hover:underline" data-testid="what-is-kestrel">
              New to Kestrel? See what it does
            </a>
          </p>
        )}
      </form>
    </div>
  );
}

function Card({ children }: { children: ReactNode }) {
  return (
    <div className="relative grid h-full w-full place-items-center overflow-hidden bg-wall px-4">
      <div className="k-glass-strong k-shadow-pop relative w-full max-w-[400px] rounded-[18px] p-7">{children}</div>
    </div>
  );
}

/** Shown once after sign-up: the code that resets a forgotten password. */
function RecoveryCode({ code, onDone }: { code: string; onDone: () => void }) {
  const [copied, setCopied] = useState(false);
  return (
    <Card>
      <div data-testid="recovery-code">
        <div className="text-[17px] font-semibold tracking-[-0.015em] text-ink">Save your recovery code</div>
        <p className="mt-2 text-[12.5px] leading-relaxed text-mute">
          If you forget your password, this code sets a new one. It's shown only now: keep it somewhere safe, like your password manager or
          Notes. You can make a new one any time in Settings → Account.
        </p>
        <div className="mt-4 rounded-[10px] bg-black/30 px-3 py-3 text-center font-mono text-[17px] tracking-[0.08em] text-ink select-all">
          {code}
        </div>
        <div className="mt-4 flex gap-2">
          <button
            type="button"
            className="k-btn flex-1 justify-center"
            onClick={() =>
              void navigator.clipboard
                ?.writeText(code)
                .then(() => setCopied(true))
                .catch(() => {})
            }
          >
            {copied ? "Copied" : "Copy"}
          </button>
          <button type="button" className="k-btn k-btn-accent flex-1 justify-center" onClick={onDone}>
            I saved it
          </button>
        </div>
      </div>
    </Card>
  );
}

/** Forgot the password: username + recovery code + a new password. */
function Forgot({ onDone, onBack }: { onDone: () => void; onBack: () => void }) {
  const [user, setUser] = useState("");
  const [code, setCode] = useState("");
  const [pass, setPass] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  return (
    <Card>
      <form
        data-testid="forgot"
        onSubmit={(e) => {
          e.preventDefault();
          setBusy(true);
          setError(null);
          void recoverAccount(user, code, pass)
            .then((err) => (err ? setError(err) : onDone()))
            .finally(() => setBusy(false));
        }}
      >
        <div className="text-[17px] font-semibold tracking-[-0.015em] text-ink">Reset your password</div>
        <p className="mt-2 text-[12.5px] leading-relaxed text-mute">
          Use the recovery code you saved when you made the account. It works once; you'll get a new one in Settings → Account.
        </p>
        <input
          className="k-input mt-4 w-full"
          aria-label="Username"
          placeholder="Username or email"
          value={user}
          onChange={(e) => setUser(e.target.value)}
          autoComplete="username"
        />
        <input
          className="k-input mt-2 w-full font-mono"
          aria-label="Recovery code"
          placeholder="ABCDE-FGHJK-MNPQR-STUVW"
          value={code}
          onChange={(e) => setCode(e.target.value)}
          autoCapitalize="characters"
        />
        <input
          className="k-input mt-2 w-full"
          type="password"
          aria-label="New password"
          placeholder="New password (8 or more characters)"
          value={pass}
          onChange={(e) => setPass(e.target.value)}
          autoComplete="new-password"
        />
        {error && (
          <p role="alert" className="mt-3 text-[12px] text-danger">
            {error}
          </p>
        )}
        <button
          type="submit"
          className="k-btn k-btn-accent mt-5 !h-9 w-full justify-center"
          disabled={busy || !user.trim() || !code.trim() || pass.length < 8}
        >
          {busy ? "One moment…" : "Set new password"}
        </button>
        <p className="mt-4 text-center text-[12px]">
          <button type="button" className="text-mute hover:text-ink hover:underline" onClick={onBack}>
            Back to sign in
          </button>
        </p>
      </form>
    </Card>
  );
}
