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

/** Sign in, or create the account. Returns an error message, or null on success. */
export async function signIn(username: string, password: string, create: boolean): Promise<string | null> {
  const r = await api<{ ok?: boolean }>(create ? "/v1/signup" : "/v1/login", { username: username.trim(), password });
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
