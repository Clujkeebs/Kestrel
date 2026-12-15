/**
 * Kestrel on a server: the signed-in account. Sessions are an HttpOnly cookie set by the
 * server; this module never sees or stores a token. Every call sends `X-Kestrel: 1`
 * (the server's CSRF guard).
 */

export interface ServerMe {
  /** Unique per account (a new one if the account is recreated). */
  id?: string;
  username: string;
  /** The server's owner (its first account) also gets the terminal and MCP servers. */
  owner: boolean;
  /** This account has a browser on the server (the owner's, or a shared one). */
  browser?: boolean;
}

export interface ServerInfo {
  version: string;
  signup: boolean;
  firstAccount: boolean;
  /** The homepage (terms and privacy), when this server has one. */
  site?: string | null;
}

let me: ServerMe | null = null;

/**
 * On a shared server the Terminal is the owner's only, and the Browser shows where the server
 * runs one for this account, so nobody sees a dead end (dock, Spotlight, menus).
 */
export function appAllowed(id: string): boolean {
  // `me` is only ever set when signed in to a server.
  if (!me || me.owner) return true;
  if (id === "terminal") return false;
  if (id === "browser") return me.browser !== false;
  return true;
}

/** The signed-in account (after `loadMe`), or null. */
export const serverMe = (): ServerMe | null => me;

async function api<T>(path: string, body?: unknown): Promise<{ status: number; body: T & { error?: string } }> {
  const res = await fetch(path, {
    method: body === undefined ? "GET" : "POST",
    credentials: "same-origin",
    headers: { "X-Kestrel": "1", ...(body === undefined ? {} : { "Content-Type": "application/json" }) },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: res.status, body: (await res.json().catch(() => ({}))) as T & { error?: string } };
}

export async function loadMe(): Promise<ServerMe | null> {
  const r = await api<ServerMe>("/v1/me");
  me = r.status === 200 ? { username: r.body.username, owner: !!r.body.owner } : null;
  return me;
}

export async function serverInfo(): Promise<ServerInfo> {
  return (await api<ServerInfo>("/v1/server")).body;
}

/** Set when the last sign-in needs the 6-digit code from an authenticator app. */
export let needsCode = false;

/** Sign in, or create the account. Returns an error message, or null on success. With
 * two-step sign-in on, the first try (no code) answers with `needsCode` set. */
export async function signIn(username: string, password: string, create: boolean, code?: string): Promise<string | null> {
  const r = await api<{ ok?: boolean; needCode?: boolean }>(create ? "/v1/signup" : "/v1/login", {
    username: username.trim(),
    password,
    ...(code ? { code } : {}),
  });
  needsCode = !!r.body.needCode;
  if (r.status !== 200) return r.body.error ?? "Couldn't sign in.";
  await loadMe();
  // Live events (Terminal output, chat, approvals) reconnect with the new session.
  window.dispatchEvent(new Event("kestrel:signed-in"));
  return null;
}

export async function signOut(): Promise<void> {
  await api("/v1/logout", {});
  me = null;
  window.location.reload();
}

/** Delete this account and everything in it. Returns an error message, or null. */
export async function deleteAccount(password: string): Promise<string | null> {
  const r = await api<{ ok?: boolean }>("/v1/account/delete", { password });
  if (r.status !== 200) return r.body.error ?? "Couldn't delete the account.";
  me = null;
  return null;
}

/** "Download all my data": the whole account as one zip, saved through the browser. */
export async function downloadMyData(): Promise<string | null> {
  const res = await fetch("/v1/account/export", { method: "POST", credentials: "same-origin", headers: { "X-Kestrel": "1" } });
  if (!res.ok) {
    const b = (await res.json().catch(() => ({}))) as { error?: string };
    return b.error ?? "Couldn't make the export.";
  }
  const url = URL.createObjectURL(await res.blob());
  const a = document.createElement("a");
  a.href = url;
  a.download = `kestrel-data-${new Date().toISOString().slice(0, 10)}.zip`;
  document.body.append(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 60_000);
  return null;
}

/** Send feedback (Settings → About) to the people who run this Kestrel. */
export async function sendFeedback(text: string): Promise<string | null> {
  const r = await api<{ ok?: boolean }>("/v1/feedback", { text });
  return r.status === 200 ? null : (r.body.error ?? "Couldn't send it.");
}

export interface Feedback {
  at: number;
  from: string;
  text: string;
}

/** What people sent (owner only). */
export async function listFeedback(): Promise<Feedback[]> {
  const r = await api<{ feedback?: Feedback[] }>("/v1/feedback");
  return r.status === 200 ? (r.body.feedback ?? []) : [];
}

/** A new recovery code for this account (shown once; the last one stops working). */
export async function newRecoveryCode(): Promise<string | null> {
  const r = await api<{ code?: string }>("/v1/account/recovery", {});
  return r.status === 200 ? (r.body.code ?? null) : null;
}

/** Forgot the password: the recovery code sets a new one and signs in. Error text, or null. */
export async function recoverAccount(username: string, code: string, password: string): Promise<string | null> {
  const r = await api<{ ok?: boolean }>("/v1/recover", { username: username.trim(), code, password });
  if (r.status !== 200) return r.body.error ?? "Couldn't reset the password.";
  await loadMe();
  return null;
}

/** One place this account is signed in. */
export interface SignedIn {
  id: string;
  device: string;
  created: number;
  seen: number;
  current: boolean;
}

export async function listSessions(): Promise<SignedIn[]> {
  const r = await api<{ sessions?: SignedIn[] }>("/v1/account/sessions");
  return r.body.sessions ?? [];
}

/** Sign out one device, or every other one (no id). */
export async function endSessions(id?: string): Promise<number> {
  const r = await api<{ ended?: number }>("/v1/account/sessions", id ? { id } : {});
  return r.body.ended ?? 0;
}

export async function twoStepOn(): Promise<boolean> {
  const r = await api<{ twoStep?: boolean }>("/v1/me");
  return !!r.body.twoStep;
}

/** Start two-step sign-in: the secret for the authenticator app. */
export async function twoStepStart(password: string): Promise<{ secret: string; uri: string } | string> {
  const r = await api<{ secret?: string; uri?: string }>("/v1/account/2fa/start", { password });
  return r.status === 200 && r.body.secret && r.body.uri
    ? { secret: r.body.secret, uri: r.body.uri }
    : (r.body.error ?? "Couldn't start it.");
}

export async function twoStepConfirm(code: string): Promise<string | null> {
  const r = await api<{ ok?: boolean }>("/v1/account/2fa/confirm", { code });
  return r.status === 200 ? null : (r.body.error ?? "That code didn't work.");
}

export async function twoStepOff(password: string): Promise<string | null> {
  const r = await api<{ ok?: boolean }>("/v1/account/2fa/off", { password });
  return r.status === 200 ? null : (r.body.error ?? "Couldn't turn it off.");
}

// ── Passkeys (Face ID, Touch ID, Windows Hello, a security key) ─────────────────────────
// The browser holds the private key; the server keeps only the public half and checks
// every signature in Rust (crates/kestrel-runner/src/passkey.rs).

const toB64u = (buf: ArrayBuffer): string => {
  let s = "";
  for (const b of new Uint8Array(buf)) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
};
const fromB64u = (s: string): ArrayBuffer => {
  const bin = atob(s.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((s.length + 3) % 4));
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out.buffer;
};

/** This browser can make and use passkeys here (needs https or localhost). */
export const passkeysSupported = (): boolean =>
  typeof window !== "undefined" && window.isSecureContext && typeof window.PublicKeyCredential === "function";

/** A plain name for the passkey made on this device ("iPhone", "Mac"…). */
export function deviceName(ua = typeof navigator === "undefined" ? "" : navigator.userAgent): string {
  if (/iPhone/.test(ua)) return "iPhone";
  if (/iPad/.test(ua)) return "iPad";
  if (/Android/.test(ua)) return "Android phone";
  if (/Macintosh|Mac OS X/.test(ua)) return "Mac";
  if (/Windows/.test(ua)) return "Windows PC";
  if (/CrOS/.test(ua)) return "Chromebook";
  if (/Linux/.test(ua)) return "Linux computer";
  return "Passkey";
}

const cancelled = (e: unknown) => e instanceof DOMException && (e.name === "NotAllowedError" || e.name === "AbortError");

/** Sign in with a passkey. Null on success, "" if they cancelled, else an error message. */
export async function passkeySignIn(): Promise<string | null> {
  const s = await api<{ challenge?: string; rpId?: string }>("/v1/passkey/start", {});
  if (s.status !== 200 || !s.body.challenge) return s.body.error ?? "Can't reach this Kestrel server.";
  let cred: PublicKeyCredential | null;
  try {
    cred = (await navigator.credentials.get({
      publicKey: { challenge: fromB64u(s.body.challenge), rpId: s.body.rpId, userVerification: "required", timeout: 120_000 },
    })) as PublicKeyCredential | null;
  } catch (e) {
    return cancelled(e) ? "" : "This device couldn't use a passkey here.";
  }
  if (!cred) return "";
  const r = cred.response as AuthenticatorAssertionResponse;
  const res = await api<{ ok?: boolean }>("/v1/passkey/login", {
    id: cred.id,
    clientDataJSON: toB64u(r.clientDataJSON),
    authenticatorData: toB64u(r.authenticatorData),
    signature: toB64u(r.signature),
  });
  if (res.status !== 200) return res.body.error ?? "That passkey didn't work.";
  await loadMe();
  window.dispatchEvent(new Event("kestrel:signed-in"));
  return null;
}

export interface Passkey {
  id: string;
  name: string;
  created: number;
  used: number | null;
}

export async function listPasskeys(): Promise<Passkey[]> {
  const r = await api<{ passkeys?: Passkey[] }>("/v1/account/passkeys");
  return r.body.passkeys ?? [];
}

/** Add a passkey on this device (takes the password again). Null on success, "" if cancelled. */
export async function addPasskey(password: string, name: string): Promise<string | null> {
  const s = await api<{ challenge?: string; rpId?: string; userId?: string; userName?: string; exclude?: string[] }>(
    "/v1/account/passkeys/start",
    { password },
  );
  if (s.status !== 200 || !s.body.challenge || !s.body.userId) return s.body.error ?? "Couldn't start.";
  let cred: PublicKeyCredential | null;
  try {
    cred = (await navigator.credentials.create({
      publicKey: {
        challenge: fromB64u(s.body.challenge),
        rp: { id: s.body.rpId, name: "Kestrel" },
        user: { id: fromB64u(s.body.userId), name: s.body.userName ?? "", displayName: s.body.userName ?? "" },
        pubKeyCredParams: [-7, -8, -257].map((alg) => ({ type: "public-key" as const, alg })),
        authenticatorSelection: { residentKey: "required", userVerification: "required" },
        excludeCredentials: (s.body.exclude ?? []).map((id) => ({ type: "public-key" as const, id: fromB64u(id) })),
        attestation: "none",
        timeout: 120_000,
      },
    })) as PublicKeyCredential | null;
  } catch (e) {
    if (e instanceof DOMException && e.name === "InvalidStateError") return "This device already has a passkey for your account.";
    return cancelled(e) ? "" : "This device couldn't make a passkey.";
  }
  if (!cred) return "";
  const r = cred.response as AuthenticatorAttestationResponse;
  const pk = r.getPublicKey?.();
  const ad = r.getAuthenticatorData?.();
  if (!pk || !ad) return "This browser is too old for passkeys. Update it, then try again.";
  const res = await api<{ ok?: boolean }>("/v1/account/passkeys/finish", {
    id: cred.id,
    clientDataJSON: toB64u(r.clientDataJSON),
    authenticatorData: toB64u(ad),
    publicKey: toB64u(pk),
    alg: r.getPublicKeyAlgorithm(),
    name,
  });
  return res.status === 200 ? null : (res.body.error ?? "Couldn't save the passkey.");
}

export async function removePasskey(id: string): Promise<string | null> {
  const r = await api<{ ok?: boolean }>("/v1/account/passkeys/remove", { id });
  return r.status === 200 ? null : (r.body.error ?? "Couldn't remove it.");
}

/** What the security checkup needs from the server. */
export async function securityStatus(): Promise<{ twoStep: boolean; recovery: boolean; passkeys: number }> {
  const r = await api<{ twoStep?: boolean; recovery?: boolean; passkeys?: number }>("/v1/me");
  return { twoStep: !!r.body.twoStep, recovery: !!r.body.recovery, passkeys: r.body.passkeys ?? 0 };
}

/** Settings cards fire this after changing sign-in security, so the checkup redraws. */
export const securityChanged = () => window.dispatchEvent(new Event("kestrel:security-changed"));
