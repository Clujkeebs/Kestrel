import { ClaudeHistory, ConnectClaude, Telegram } from "./AccountPane";
import { useCallback, useEffect, useState } from "react";
import { CalendarDays, CreditCard, Mail, Plug, RefreshCw, Trash2 } from "lucide-react";
import type {
  CalendarFeed,
  CatalogEntry,
  CatalogIndirect,
  MailSendStatus,
  McpEntry,
  McpServerConfig,
  StripeStatus,
} from "@kestrel/protocols";
import { calendar, hasHost, inServer, mailSend, mcp, stripe } from "../lib/host";
import { serverMe } from "../lib/server";

const err = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Well-known open-source MCP servers, as quick starts. */
const PRESETS: { label: string; config: Omit<McpServerConfig, "enabled" | "trust">; note: string }[] = [
  {
    label: "Filesystem",
    config: { name: "filesystem", command: "npx", args: ["-y", "@modelcontextprotocol/server-filesystem", "~/Documents"], envKeys: [] },
    note: "Needs Node.js. Read/write inside the folder you list.",
  },
  {
    label: "Fetch",
    config: { name: "fetch", command: "uvx", args: ["mcp-server-fetch"], envKeys: [] },
    note: "Needs uv (Python). Fetches web pages as markdown.",
  },
  {
    label: "Git",
    config: { name: "git", command: "uvx", args: ["mcp-server-git"], envKeys: [] },
    note: "Needs uv (Python). Read and work with local git repos.",
  },
];

const DOT: Record<string, string> = { ready: "bg-ok", error: "bg-danger", off: "bg-white/20", connecting: "bg-accent" };

function Editor({ initial, onDone }: { initial: McpServerConfig; onDone: () => void }) {
  const [name, setName] = useState(initial.name);
  const [command, setCommand] = useState(initial.command);
  const [args, setArgs] = useState(initial.args.join("\n"));
  const [env, setEnv] = useState(initial.envKeys.map((k) => `${k}=`).join("\n"));
  const [trust, setTrust] = useState<McpServerConfig["trust"]>(initial.trust);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const save = async () => {
    setBusy(true);
    setError(null);
    const pairs = env
      .split("\n")
      .map((l) => l.trim())
      .filter(Boolean)
      .map(
        (l) =>
          [
            l.slice(0, l.indexOf("=") < 0 ? l.length : l.indexOf("=")).trim(),
            l.indexOf("=") < 0 ? "" : l.slice(l.indexOf("=") + 1),
          ] as const,
      );
    try {
      const st = await mcp.save(
        {
          name: name.trim(),
          command: command.trim(),
          args: args
            .split("\n")
            .map((a) => a.trim())
            .filter(Boolean),
          envKeys: pairs.map(([k]) => k),
          trust,
          enabled: true,
        },
        Object.fromEntries(pairs),
      );
      if (st.state === "error") setError(st.error ?? "Couldn't connect.");
      else onDone();
    } catch (e) {
      setError(err(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className="mb-4 max-w-[600px] rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]"
      data-testid="mcp-editor"
    >
      <div className="grid grid-cols-[100px_1fr] items-start gap-x-3 gap-y-2.5 text-[12px]">
        <span className="pt-1.5 text-mute">Name</span>
        <input
          className="k-input font-mono"
          aria-label="Server name"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="github"
        />
        <span className="pt-1.5 text-mute">Command</span>
        <input
          className="k-input font-mono"
          aria-label="Server command"
          value={command}
          onChange={(e) => setCommand(e.target.value)}
          placeholder="npx"
        />
        <span className="pt-1.5 text-mute">Arguments</span>
        <textarea
          className="k-input !h-auto min-h-[64px] py-1.5 font-mono"
          aria-label="Server arguments"
          placeholder="one per line"
          value={args}
          onChange={(e) => setArgs(e.target.value)}
        />
        <span className="pt-1.5 text-mute">Secrets</span>
        <div>
          <textarea
            className="k-input !h-auto min-h-[52px] w-full py-1.5 font-mono"
            aria-label="Server environment"
            placeholder="GITHUB_TOKEN=ghp_…  (one per line)"
            value={env}
            onChange={(e) => setEnv(e.target.value)}
          />
          <p className="mt-1 text-[11px] text-faint">Values go straight to your OS keychain. Leave a value empty to keep the stored one.</p>
        </div>
        <span className="pt-1.5 text-mute">Risk</span>
        <div className="flex gap-1.5">
          {(
            [
              ["ask", "Ask before each call", "default — any tool could act"],
              ["read", "Trusted read-only", "runs freely on “ask for risky”"],
            ] as const
          ).map(([id, label, sub]) => (
            <button
              key={id}
              onClick={() => setTrust(id)}
              className={`rounded-[8px] px-3 py-1.5 text-left transition-colors ${trust === id ? "bg-white/[0.08] text-ink shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.14)]" : "text-mute hover:bg-white/[0.04]"}`}
            >
              <div className="text-[12px]">{label}</div>
              <div className="text-[10.5px] text-faint">{sub}</div>
            </button>
          ))}
        </div>
      </div>
      <div className="mt-3 flex gap-2">
        <button className="k-btn k-btn-accent" disabled={busy || !name.trim() || !command.trim()} onClick={() => void save()}>
          {busy ? "Connecting…" : "Save & connect"}
        </button>
        <button className="k-btn" onClick={onDone}>
          Cancel
        </button>
      </div>
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </div>
  );
}

/** Settings → Connections: MCP servers that give agents new tools. */
/** Open a sign-in page in a new tab and refresh when it reports back (or the tab returns). */
function openSignIn(url: string, onBack: () => void) {
  window.open(url, "_blank", "noopener=no");
  const done = (e: MessageEvent) => {
    if (e.data === "kestrel:connected") {
      window.removeEventListener("message", done);
      onBack();
    }
  };
  window.addEventListener("message", done);
  const back = () => {
    window.removeEventListener("focus", back);
    setTimeout(onBack, 400);
  };
  window.addEventListener("focus", back);
}

/** The services people connect, and exactly how each one connects. */
function Catalog({ connected, onChange }: { connected: string[]; onChange: () => void }) {
  const [entries, setEntries] = useState<CatalogEntry[]>([]);
  const [indirect, setIndirect] = useState<CatalogIndirect[]>([]);
  const [keyFor, setKeyFor] = useState<string | null>(null);
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void mcp
      .catalog()
      .then((c) => {
        setEntries(c.entries);
        setIndirect(c.indirect);
      })
      .catch(() => {});
  }, []);
  const add = async (e: CatalogEntry, withKey?: string) => {
    setError(null);
    if (e.auth === "bearer" && !withKey) {
      setKeyFor(e.id);
      setKey("");
      return;
    }
    setBusy(e.id);
    try {
      const r = await mcp.add(e.id, withKey);
      setKeyFor(null);
      if (r.signIn) openSignIn(r.signIn, onChange);
      onChange();
    } catch (x) {
      setError(err(x));
    } finally {
      setBusy(null);
    }
  };
  if (entries.length === 0) return null;
  return (
    <section className="mb-6" data-testid="connector-catalog">
      <div className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-2">
        {entries.map((e) => {
          const on = connected.includes(e.id);
          return (
            <div key={e.id} className="flex flex-col rounded-[12px] bg-white/[0.03] p-3 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]">
              <div className="flex items-center gap-2">
                <span className="grid size-7 shrink-0 place-items-center rounded-[7px] bg-white/[0.06] text-[11px] font-semibold text-ink">
                  {e.name.charAt(0)}
                </span>
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[13px] font-medium text-ink">{e.name}</div>
                  <div className="text-[10.5px] text-faint">{e.category}</div>
                </div>
              </div>
              <p className="mt-2 flex-1 text-[11.5px] leading-snug text-mute">{e.blurb}</p>
              {keyFor === e.id ? (
                <div className="mt-2 space-y-1.5">
                  <p className="text-[11px] leading-snug text-faint">{e.keyHelp}</p>
                  <input
                    type="password"
                    autoComplete="off"
                    className="k-input !h-8 w-full !text-[12px]"
                    placeholder="Paste the key"
                    aria-label={`${e.name} API key`}
                    value={key}
                    onChange={(x) => setKey(x.target.value)}
                  />
                  <button className="k-btn k-btn-accent !h-7 w-full !text-[11.5px]" disabled={!key.trim()} onClick={() => void add(e, key)}>
                    Connect
                  </button>
                </div>
              ) : (
                <button
                  className="k-btn mt-2 !h-7 !text-[11.5px]"
                  disabled={busy === e.id || on}
                  onClick={() => void add(e)}
                  aria-label={`Connect ${e.name}`}
                >
                  {on ? "Connected" : busy === e.id ? "Connecting…" : e.auth === "oauth" ? "Sign in" : "Connect"}
                </button>
              )}
            </div>
          );
        })}
      </div>
      {indirect.length > 0 && (
        <details className="mt-3 text-[12px] text-mute">
          <summary className="cursor-pointer text-faint hover:text-mute">
            Gmail, Calendar, Sheets, Shopify, Etsy, eBay, Slack… — how to connect those
          </summary>
          <ul className="mt-2 space-y-1">
            {indirect.map((i) => (
              <li key={i.name}>
                <span className="text-ink">{i.name}</span>: through Zapier for now. {i.why}
              </li>
            ))}
          </ul>
        </details>
      )}
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </section>
  );
}

/** Calendars by their private iCal link: read-only, nothing to approve with Google or Apple. */
function Calendars() {
  const [list, setList] = useState<CalendarFeed[]>([]);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void calendar
      .list()
      .then(setList)
      .catch(() => {});
  }, []);
  const add = async () => {
    setBusy(true);
    setError(null);
    try {
      setList(await calendar.add(name.trim(), url.trim()));
      setAdding(false);
      setName("");
      setUrl("");
    } catch (e) {
      setError(err(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <section className="mb-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]" data-testid="calendars">
      <div className="flex items-center gap-2">
        <CalendarDays className="size-4 text-mute" />
        <h3 className="flex-1 text-[13.5px] font-medium text-ink">Calendars</h3>
        {!adding && (
          <button className="k-btn !h-7 !text-[11.5px]" onClick={() => setAdding(true)}>
            Add a calendar
          </button>
        )}
      </div>
      <p className="mt-1 text-[12px] leading-snug text-mute">
        Today shows what's on, and your agents can read your schedule to plan. Read-only: Kestrel never changes your calendar.
      </p>
      {list.length > 0 && (
        <ul className="mt-3 space-y-1">
          {list.map((f) => (
            <li key={f.name} className="flex items-center gap-2 text-[12.5px] text-ink">
              <span className="size-1.5 rounded-full bg-ok" />
              <span className="flex-1">{f.name}</span>
              <button
                className="grid size-7 place-items-center rounded-[6px] text-faint hover:bg-white/[0.06] hover:text-danger"
                aria-label={`Remove the ${f.name} calendar`}
                onClick={() =>
                  void calendar
                    .remove(f.name)
                    .then(setList)
                    .catch((e) => setError(err(e)))
                }
              >
                <Trash2 className="size-3.5" />
              </button>
            </li>
          ))}
        </ul>
      )}
      {adding && (
        <div className="mt-3 space-y-2">
          <input
            className="k-input w-full"
            placeholder="Name (Work, Family…)"
            aria-label="Calendar name"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <input
            className="k-input w-full font-mono !text-[12px]"
            type="password"
            autoComplete="off"
            placeholder="Calendar link (https://… or webcal://… ending in .ics)"
            aria-label="Calendar link"
            value={url}
            onChange={(e) => setUrl(e.target.value)}
          />
          <p className="text-[11.5px] leading-snug text-faint">
            Google Calendar: Settings → your calendar → “Secret address in iCal format”. iPhone: Calendar app → the calendar's (i) → Public
            Calendar → Share Link. Outlook: Settings → Calendar → Shared calendars → Publish → ICS. The link is kept in your vault.
          </p>
          <div className="flex gap-2">
            <button className="k-btn k-btn-accent !h-8" disabled={busy || !name.trim() || !url.trim()} onClick={() => void add()}>
              {busy ? "Checking the link…" : "Add"}
            </button>
            <button className="k-btn !h-8" onClick={() => setAdding(false)}>
              Cancel
            </button>
          </div>
        </div>
      )}
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </section>
  );
}

const CARD = "mb-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]";

/** The address agents send email from. Every email still waits for a yes before it goes. */
function EmailSending() {
  const [st, setSt] = useState<MailSendStatus | null>(null);
  const [open, setOpen] = useState(false);
  const [address, setAddress] = useState("");
  const [password, setPassword] = useState("");
  const [host, setHost] = useState("");
  const [port, setPort] = useState("587");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void mailSend
      .status()
      .then(setSt)
      .catch(() => {});
  }, []);
  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      setSt(await mailSend.connect(address.trim(), password, host.trim() || undefined, Number(port) || 587));
      setOpen(false);
      setPassword("");
    } catch (e) {
      setError(err(e));
    } finally {
      setBusy(false);
    }
  };
  const remove = async () => {
    setError(null);
    try {
      await mailSend.disconnect();
      setSt(await mailSend.status());
    } catch (e) {
      setError(err(e));
    }
  };
  return (
    <section className={CARD} data-testid="email-sending">
      <div className="flex items-center gap-2">
        <Mail className="size-4 text-mute" />
        <h3 className="flex-1 text-[13.5px] font-medium text-ink">Email sending</h3>
        {st?.connected ? (
          <button className="k-btn !h-7 !text-[11.5px]" onClick={() => void remove()}>
            Disconnect
          </button>
        ) : (
          !open && (
            <button className="k-btn !h-7 !text-[11.5px]" onClick={() => setOpen(true)}>
              Connect
            </button>
          )
        )}
      </div>
      <p className="mt-1 text-[12px] leading-snug text-mute">
        Your agents can send email from your own address: invoices, reminders, replies. You see each email and say yes before it goes;
        routines that run on their own never send.
      </p>
      {st?.connected && (
        <p className="mt-3 flex items-center gap-2 text-[12.5px] text-ink">
          <span className="size-1.5 rounded-full bg-ok" />
          Sending as {st.address}{" "}
          <span className="font-mono text-[11px] text-faint">
            via {st.host}:{st.port}
          </span>
        </p>
      )}
      {open && !st?.connected && (
        <div className="mt-3 space-y-2">
          <input
            className="k-input w-full"
            type="email"
            autoComplete="off"
            placeholder="you@yourbusiness.com"
            aria-label="Sending address"
            value={address}
            onChange={(e) => setAddress(e.target.value)}
          />
          <input
            className="k-input w-full font-mono !text-[12px]"
            type="password"
            autoComplete="off"
            placeholder="App password"
            aria-label="App password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
          <div className="flex flex-wrap gap-2">
            <input
              className="k-input min-w-0 flex-1"
              placeholder="Server (blank for Gmail, Outlook, iCloud, Yahoo)"
              aria-label="Sending server"
              value={host}
              onChange={(e) => setHost(e.target.value)}
            />
            <select className="k-input !w-28" aria-label="Port" value={port} onChange={(e) => setPort(e.target.value)}>
              <option value="587">587 (STARTTLS)</option>
              <option value="465">465 (TLS)</option>
            </select>
          </div>
          <p className="text-[11.5px] leading-snug text-faint">
            Use an app password, not your normal one. Gmail: myaccount.google.com/apppasswords. iCloud: account.apple.com → App-Specific
            Passwords. Kestrel signs in once to check it, then keeps it in your vault.
          </p>
          <div className="flex gap-2">
            <button className="k-btn k-btn-accent !h-8" disabled={busy || !address.trim() || !password.trim()} onClick={() => void save()}>
              {busy ? "Checking…" : "Save"}
            </button>
            <button className="k-btn !h-8" onClick={() => setOpen(false)}>
              Cancel
            </button>
          </div>
        </div>
      )}
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </section>
  );
}

/** The operator's own Stripe key, for payment links. Only the masked key comes back. */
function Stripe() {
  const [st, setSt] = useState<StripeStatus | null>(null);
  const [open, setOpen] = useState(false);
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void stripe
      .status()
      .then(setSt)
      .catch(() => {});
  }, []);
  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      setSt(await stripe.connect(key.trim()));
      setOpen(false);
      setKey("");
    } catch (e) {
      setError(err(e));
    } finally {
      setBusy(false);
    }
  };
  const remove = async () => {
    setError(null);
    try {
      await stripe.disconnect();
      setSt(await stripe.status());
    } catch (e) {
      setError(err(e));
    }
  };
  return (
    <section className={CARD} data-testid="stripe">
      <div className="flex items-center gap-2">
        <CreditCard className="size-4 text-mute" />
        <h3 className="flex-1 text-[13.5px] font-medium text-ink">Stripe</h3>
        {st?.hasKey ? (
          <button className="k-btn !h-7 !text-[11.5px]" onClick={() => void remove()}>
            Remove key
          </button>
        ) : (
          !open && (
            <button className="k-btn !h-7 !text-[11.5px]" onClick={() => setOpen(true)}>
              Add key
            </button>
          )
        )}
      </div>
      <p className="mt-1 text-[12px] leading-snug text-mute">
        Your agents can make payment links so clients pay you by card, straight into your Stripe account. Making a link moves no money;
        emailing it to a client still asks you first.
      </p>
      {st?.hasKey && (
        <p className="mt-3 flex items-center gap-2 text-[12.5px] text-ink">
          <span className="size-1.5 rounded-full bg-ok" />
          <span className="font-mono text-[12px]">{st.masked}</span>
          <span className="text-faint">{st.live ? "live: real payments" : "test mode: test cards only"}</span>
        </p>
      )}
      {open && !st?.hasKey && (
        <div className="mt-3 space-y-2">
          <input
            className="k-input w-full font-mono !text-[12px]"
            type="password"
            autoComplete="off"
            placeholder="sk_live_… or rk_live_…"
            aria-label="Stripe secret key"
            value={key}
            onChange={(e) => setKey(e.target.value)}
          />
          <p className="text-[11.5px] leading-snug text-faint">
            Stripe Dashboard → Developers → API keys. A restricted key with write access to Prices and Payment Links is enough. It's kept in
            your vault and only ever sent to Stripe.
          </p>
          <div className="flex gap-2">
            <button className="k-btn k-btn-accent !h-8" disabled={busy || !key.trim()} onClick={() => void save()}>
              {busy ? "Checking…" : "Save"}
            </button>
            <button className="k-btn !h-8" onClick={() => setOpen(false)}>
              Cancel
            </button>
          </div>
        </div>
      )}
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </section>
  );
}

export function ConnectionsPane() {
  const [items, setItems] = useState<McpEntry[]>([]);
  const [editing, setEditing] = useState<McpServerConfig | null>(null);
  const [error, setError] = useState<string | null>(null);
  const desktop = hasHost();
  // Local servers run a program: on a shared server only its owner may add those.
  const canLocal = desktop && (!inServer() || !!serverMe()?.owner);

  const load = useCallback(async () => {
    try {
      setItems(await mcp.list());
    } catch (e) {
      setError(err(e));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const act = async (fn: () => Promise<unknown>) => {
    setError(null);
    try {
      await fn();
      await load();
    } catch (e) {
      setError(err(e));
    }
  };

  return (
    <>
      <header className="mb-5">
        <h2 className="text-[17px] font-semibold tracking-[-0.015em] text-ink">Connections</h2>
        <p className="mt-1 max-w-[560px] text-[12.5px] leading-relaxed text-mute">
          Connect the services you use and their tools become your agents' tools. Sign-ins and keys stay in your vault, never in a prompt,
          and every action that changes something asks first unless you trust it.
        </p>
      </header>
      {/* Calendars first: the one everyone has. */}
      {desktop && <Calendars />}
      {/* Doing real work for them: sending email and getting paid. */}
      {desktop && <EmailSending />}
      {desktop && <Stripe />}
      {/* Claude and Telegram (account-level links on a Kestrel server) sit with the rest. */}
      {inServer() && (
        <div className="mb-6">
          <ConnectClaude />
          <ClaudeHistory />
          <Telegram />
        </div>
      )}
      {desktop && <Catalog connected={items.filter((m) => m.state === "ready").map((m) => m.config.name)} onChange={() => void load()} />}

      {/* Developer tools (a program run on the server) stay out of the way until asked for. */}
      {canLocal && (
        <details
          className="group mb-5 rounded-[12px] bg-white/[0.02] px-4 py-3 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]"
          open={!!editing || undefined}
        >
          <summary className="cursor-pointer list-none text-[12.5px] font-medium text-mute select-none hover:text-ink [@media(pointer:coarse)]:py-2">
            Advanced: add a custom tool <span className="text-faint">(for developers)</span>
          </summary>
          <div className="mt-3">
            {editing ? (
              <Editor initial={editing} onDone={() => (setEditing(null), void load())} />
            ) : (
              <div className="mb-5 flex flex-wrap items-center gap-2">
                <button
                  className="k-btn"
                  disabled={!desktop}
                  onClick={() => setEditing({ name: "", command: "", args: [], envKeys: [], trust: "ask", enabled: true })}
                >
                  <Plug className="size-3.5" strokeWidth={1.75} /> Add a local server
                </button>
                {PRESETS.map((p) => (
                  <button
                    key={p.label}
                    title={p.note}
                    disabled={!desktop}
                    className="rounded-full bg-white/[0.04] px-2.5 py-1 text-[11px] text-mute hover:bg-white/[0.08] hover:text-ink disabled:opacity-40"
                    onClick={() => setEditing({ ...p.config, trust: "ask", enabled: true })}
                  >
                    + {p.label}
                  </button>
                ))}
              </div>
            )}
          </div>
        </details>
      )}

      {canLocal && items.length === 0 && !editing && (
        <p className="text-[12.5px] text-faint">Or run any MCP server here: start with a preset, or paste the command from its README.</p>
      )}
      <ul className="space-y-2" aria-label="MCP servers">
        {items.map((m) => (
          <li key={m.config.name} className="rounded-[10px] bg-black/20 px-3.5 py-3 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.05)]">
            <div className="flex items-center gap-2.5">
              <span className={`size-2 rounded-full ${DOT[m.state] ?? DOT.off}`} />
              <span className="font-mono text-[12.5px] text-ink">{m.config.name}</span>
              {m.serverName && <span className="text-[11px] text-faint">{m.serverName}</span>}
              <span className="text-[11px] text-mute" data-testid={`mcp-state-${m.config.name}`}>
                {m.state === "ready" ? `${m.tools.length} tools` : m.state}
              </span>
              <span className="rounded-full bg-white/[0.05] px-1.5 py-px text-[10px] text-mute">
                {m.config.trust === "read" ? "trusted read-only" : "asks first"}
              </span>
              <div className="ml-auto flex gap-1.5">
                <button
                  className="k-btn !h-7 !px-2"
                  aria-label={`Reconnect ${m.config.name}`}
                  title="Reconnect"
                  onClick={() => void act(() => mcp.reconnect(m.config.name))}
                >
                  <RefreshCw className="size-3" />
                </button>
                <button className="k-btn !h-7 !text-[11px]" onClick={() => setEditing(m.config)}>
                  Edit
                </button>
                <button
                  className="k-btn !h-7 !px-2"
                  aria-label={`Remove ${m.config.name}`}
                  title="Remove"
                  onClick={() => void act(() => mcp.remove(m.config.name))}
                >
                  <Trash2 className="size-3" />
                </button>
              </div>
            </div>
            <div className="mt-1 truncate font-mono text-[11px] text-faint">
              {m.config.url ? m.config.url : `${m.config.command} ${m.config.args.join(" ")}`}
              {m.config.envKeys.length > 0 &&
                ` · ${m.config.envKeys.map((k) => `${k}${m.envPresent.includes(k) ? " ✓" : " (missing)"}`).join(", ")}`}
            </div>
            {m.error?.startsWith("needs sign-in") || (m.config.auth === "oauth" && m.state !== "ready") ? (
              <div className="mt-2 flex items-center gap-2 text-[11.5px] text-mute">
                Not signed in yet — finish signing in, or remove it.
                <button
                  className="k-btn !h-7 !text-[11.5px]"
                  onClick={() => void act(async () => openSignIn(await mcp.signIn(m.config.name), () => void load()))}
                >
                  Sign in to {m.config.name}
                </button>
              </div>
            ) : (
              m.error && <div className="mt-1 text-[11.5px] text-danger">{m.error}</div>
            )}
            {m.tools.length > 0 && (
              <div className="mt-2 flex flex-wrap gap-1">
                {m.tools.slice(0, 24).map((t) => (
                  <span
                    key={t.name}
                    title={t.description}
                    className="rounded-[6px] bg-white/[0.04] px-1.5 py-0.5 font-mono text-[10.5px] text-ink/75"
                  >
                    {t.name}
                  </span>
                ))}
                {m.tools.length > 24 && <span className="text-[10.5px] text-faint">+{m.tools.length - 24} more</span>}
              </div>
            )}
          </li>
        ))}
      </ul>
      {error && <p className="mt-3 text-[12px] text-danger">{error}</p>}
    </>
  );
}
