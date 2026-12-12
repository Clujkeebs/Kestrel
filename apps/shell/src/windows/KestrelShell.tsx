import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import type { AppProps, AppId } from "../apps/types";
import { APPS } from "../apps/registry";
import { openApp, switchRealm, triggerKillSwitch } from "../lib/actions";
import { ACCENT_PRESETS, normalizeHex } from "../lib/color";
import { fetchBootInfo } from "../lib/host";
import { formatUptime } from "../lib/time";
import { KestrelGlyph } from "../components/KestrelGlyph";
import { useRealms } from "../stores/realmStore";
import { useSettings } from "../stores/settingsStore";
import { useWindows } from "../stores/windowStore";
import { useShell } from "../stores/shellStore";

type Line = { id: number; kind: "in" | "out" | "err" | "sys"; node: ReactNode; prompt?: string };

const COMMANDS: Record<string, string> = {
  help: "List commands",
  neofetch: "System overview",
  open: "open <app> — launch an app",
  apps: "List installed apps",
  ps: "List open windows",
  kill: "kill <window-id> — close a window",
  realm: "realm [list | use <slug>]",
  accent: "accent <hex | preset> — retune the accent",
  mutate: "mutate <prompt> — Live Mutation Engine",
  killswitch: "Halt every agent and stream",
  history: "Show command history",
  uname: "Host kernel info",
  whoami: "Current operator",
  date: "Current date and time",
  echo: "Print arguments",
  clear: "Clear the screen  (Ctrl+L)",
  exit: "Close this terminal",
};

let lineSeq = 0;
const L = (kind: Line["kind"], node: ReactNode, prompt?: string): Line => ({ id: lineSeq++, kind, node, prompt });

function Table({ rows }: { rows: [ReactNode, ReactNode][] }) {
  return (
    <div className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-0.5">
      {rows.map(([a, b], i) => (
        <div key={i} className="contents">
          <span className="text-ink">{a}</span>
          <span className="text-mute">{b}</span>
        </div>
      ))}
    </div>
  );
}

async function neofetch(): Promise<ReactNode> {
  const info = await fetchBootInfo();
  const realm = useRealms.getState();
  const active = realm.realms.find((r) => r.slug === realm.activeSlug);
  const wins = Object.values(useWindows.getState().windows).filter((w) => !w.closing).length;
  const accent = useSettings.getState().accent;
  const rows: [string, string][] = [
    ["OS", "Kestrel OS 0.0.1 · developer preview"],
    [
      "Host",
      info.host === "tauri"
        ? `Tauri v2 · ${info.os} ${info.arch}`
        : info.host === "server"
          ? `Kestrel server · ${info.os} ${info.arch}`
          : `Browser preview · ${info.os}`,
    ],
    ["Core", info.host !== "browser" ? `kestrel-core ${info.coreVersion}` : "kestrel-core (offline in browser)"],
    ["Uptime", formatUptime(info.uptimeMs)],
    ["Realm", active ? `${active.name} (${active.slug})` : "—"],
    ["Windows", String(wins)],
    ["Agents", "0 airborne"],
    ["Type", "Your device's own interface font"],
    ["Accent", accent],
  ];
  return (
    <div className="flex items-start gap-6 py-1.5">
      <div className="relative grid size-[92px] shrink-0 place-items-center">
        <div className="absolute inset-2 rounded-full bg-accent/20 blur-xl" />
        <KestrelGlyph size={80} className="relative text-accent" />
      </div>
      <div>
        <div className="mb-1">
          <span className="text-accent">operator</span>
          <span className="text-faint">@</span>
          <span className="text-accent">kestrel</span>
        </div>
        <div className="mb-1.5 text-ghost">─────────────────</div>
        <Table rows={rows.map(([k, v]) => [<span className="text-accent">{k}</span>, v])} />
        <div className="mt-2 flex gap-1">
          {["#0A0A0C", "#121216", "#1F1F28", "#5D5D69", "#9A9AA6", "#ECECEF"].map((c) => (
            <span key={c} className="h-3 w-5 rounded-[2px]" style={{ background: c }} />
          ))}
          <span className="h-3 w-5 rounded-[2px] bg-accent" />
        </div>
      </div>
    </div>
  );
}

export function KestrelShell({ windowId }: AppProps) {
  const realmSlug = useRealms((s) => s.activeSlug);
  const prompt = `operator@${realmSlug}`;
  const [lines, setLines] = useState<Line[]>(() => [
    L(
      "sys",
      <span className="text-faint">
        Kestrel shell 0.0.1 — type <span className="text-ink">help</span> to begin.
      </span>,
    ),
  ]);
  const [input, setInput] = useState("");
  const [history, setHistory] = useState<string[]>([]);
  const [hIdx, setHIdx] = useState<number | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const booted = useRef(false);

  const print = (...ls: Line[]) => setLines((prev) => [...prev, ...ls].slice(-400));

  useEffect(() => {
    if (booted.current) return;
    booted.current = true;
    void neofetch().then((n) => print(L("out", n)));
  }, []);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight });
  }, [lines]);

  async function run(raw: string) {
    const cmdline = raw.trim();
    print(L("in", raw, prompt));
    if (!cmdline) return;
    setHistory((h) => [...h.filter((x) => x !== cmdline), cmdline].slice(-100));
    const [cmd = "", ...args] = cmdline.split(/\s+/);
    const rest = cmdline.slice(cmd.length).trim();

    switch (cmd.toLowerCase()) {
      case "help":
        print(L("out", <Table rows={Object.entries(COMMANDS)} />));
        break;
      case "clear":
        setLines([]);
        break;
      case "echo":
        print(L("out", rest));
        break;
      case "date":
        print(L("out", new Date().toString()));
        break;
      case "whoami":
        print(L("out", "operator"));
        break;
      case "uname": {
        const i = await fetchBootInfo();
        print(L("out", args.includes("-a") ? `Kestrel ${i.coreVersion} ${i.os} ${i.arch} ${i.family} host=${i.host}` : "Kestrel"));
        break;
      }
      case "neofetch":
      case "kestrel":
        print(L("out", await neofetch()));
        break;
      case "apps":
        print(
          L(
            "out",
            <Table
              rows={Object.values(APPS)
                .filter((a) => !a.hidden)
                .map((a) => [
                  a.id,
                  <>
                    {a.name}
                    {a.arrivesIn && <span className="text-faint"> · arrives {a.arrivesIn}</span>}
                  </>,
                ])}
            />,
          ),
        );
        break;
      case "open": {
        const q = (args[0] ?? "").toLowerCase();
        const app = Object.values(APPS)
          .filter((a) => !a.hidden)
          .find((a) => a.id === q || a.name.toLowerCase().startsWith(q) || a.keywords?.includes(q));
        if (!q || !app) {
          print(L("err", `open: unknown app '${q}'. Try: ${Object.keys(APPS).join(", ")}`));
        } else {
          openApp(app.id as AppId);
          print(
            L(
              "out",
              <span>
                Launched <span className="text-ink">{app.name}</span>
              </span>,
            ),
          );
        }
        break;
      }
      case "ps": {
        const wins = Object.values(useWindows.getState().windows)
          .filter((w) => !w.closing)
          .sort((a, b) => b.z - a.z);
        print(
          L(
            "out",
            <Table
              rows={[
                [<span className="text-faint">ID</span>, <span className="text-faint">APP · STATE</span>],
                ...wins.map((w): [ReactNode, ReactNode] => [
                  w.id,
                  `${APPS[w.appId].name} · ${w.minimized ? "minimized" : w.mode}${w.id === windowId ? " · this" : ""}`,
                ]),
              ]}
            />,
          ),
        );
        break;
      }
      case "kill": {
        const id = args[0];
        if (!id) print(L("err", "kill: usage: kill <window-id>   (see ps)"));
        else if (!useWindows.getState().windows[id]) print(L("err", `kill: no such window '${id}'`));
        else {
          useWindows.getState().close(id);
          print(L("out", `closed ${id}`));
        }
        break;
      }
      case "killswitch":
        triggerKillSwitch();
        print(L("out", <span className="text-danger">Stopped everything.</span>));
        break;
      case "realm": {
        const { realms, activeSlug } = useRealms.getState();
        if (!args[0] || args[0] === "list") {
          print(
            L(
              "out",
              <Table
                rows={realms.map((r) => [
                  <span className="flex items-center gap-2">
                    <span className="size-1.5 rounded-full" style={{ background: r.accentColor }} />
                    {r.slug}
                  </span>,
                  `${r.name}${r.slug === activeSlug ? "  ← active" : ""}`,
                ])}
              />,
            ),
          );
        } else if (args[0] === "use" && args[1]) {
          if (!realms.some((r) => r.slug === args[1])) print(L("err", `realm: no realm '${args[1]}'`));
          else {
            switchRealm(args[1]);
            print(L("out", `switched to ${args[1]}`));
          }
        } else print(L("err", "realm: usage: realm [list | use <slug>]"));
        break;
      }
      case "accent": {
        const preset = ACCENT_PRESETS.find((p) =>
          p.name.toLowerCase().replace(/\s/g, "-").includes(rest.toLowerCase().replace(/\s/g, "-")),
        );
        const hex = normalizeHex(rest) ?? (rest ? preset?.hex : undefined);
        if (!hex) print(L("err", `accent: give a hex or one of: ${ACCENT_PRESETS.map((p) => p.name.toLowerCase()).join(", ")}`));
        else {
          useSettings.getState().setAccent(hex);
          print(
            L(
              "out",
              <span>
                accent → <span className="text-accent">{hex}</span>
              </span>,
            ),
          );
        }
        break;
      }
      case "mutate":
        if (!rest) print(L("err", "mutate: describe the widget, e.g. mutate a countdown to Friday"));
        else {
          useShell.getState().askDrawer(`/mutate ${rest}`, true);
          print(L("out", <span>Sent to Kestrel — the widget appears on your desktop when it's built.</span>));
        }
        break;
      case "history":
        print(L("out", <Table rows={history.map((h, i) => [String(i + 1).padStart(3, " "), h])} />));
        break;
      case "sudo":
        print(L("err", "sudo: permissions are enforced by kestrel-core, not by asking nicely."));
        break;
      case "exit":
        useWindows.getState().close(windowId);
        break;
      case "spotlight":
        useShell.getState().setSpotlight(true, rest);
        break;
      default:
        print(L("err", `${cmd}: command not found`));
    }
  }

  function complete() {
    const parts = input.split(/\s+/);
    if (parts.length === 1) {
      const hits = Object.keys(COMMANDS).filter((c) => c.startsWith(parts[0]!));
      if (hits.length === 1) setInput(hits[0] + " ");
      else if (hits.length > 1) print(L("in", input, prompt), L("out", hits.join("   ")));
      return;
    }
    const pool =
      parts[0] === "open"
        ? Object.keys(APPS)
        : parts[0] === "realm"
          ? parts.length === 2
            ? ["list", "use"]
            : useRealms.getState().realms.map((r) => r.slug)
          : parts[0] === "kill"
            ? Object.keys(useWindows.getState().windows)
            : [];
    const last = parts[parts.length - 1]!;
    const hits = pool.filter((p) => p.startsWith(last));
    if (hits.length === 1) setInput([...parts.slice(0, -1), hits[0]].join(" ") + " ");
    else if (hits.length > 1) print(L("in", input, prompt), L("out", hits.join("   ")));
  }

  function onKey(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "Enter") {
      const v = input;
      setInput("");
      setHIdx(null);
      void run(v);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (!history.length) return;
      const i = hIdx === null ? history.length - 1 : Math.max(0, hIdx - 1);
      setHIdx(i);
      setInput(history[i] ?? "");
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      if (hIdx === null) return;
      const i = hIdx + 1;
      if (i >= history.length) {
        setHIdx(null);
        setInput("");
      } else {
        setHIdx(i);
        setInput(history[i] ?? "");
      }
    } else if (e.key === "Tab") {
      e.preventDefault();
      complete();
    } else if (e.ctrlKey && e.key.toLowerCase() === "l") {
      e.preventDefault();
      setLines([]);
    } else if (e.ctrlKey && e.key.toLowerCase() === "c") {
      if (window.getSelection()?.toString()) return;
      e.preventDefault();
      print(L("in", input + "^C", prompt));
      setInput("");
    }
  }

  const Prompt = ({ text }: { text: string }) => (
    <span className="mr-2 shrink-0 select-none">
      <span className="text-accent">{text}</span>
      <span className="text-faint"> ~ </span>
      <span className="text-ink">›</span>
    </span>
  );

  return (
    <div
      className="flex h-full flex-col bg-[#09090b]/80 font-mono text-[12.5px] leading-[1.65]"
      onMouseUp={() => {
        if (!window.getSelection()?.toString()) inputRef.current?.focus();
      }}
    >
      <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto px-4 pt-3 pb-2 select-text">
        {lines.map((l) => (
          <div key={l.id} className={l.kind === "err" ? "text-danger" : l.kind === "in" ? "flex text-ink" : "text-mute"}>
            {l.kind === "in" ? (
              <>
                <Prompt text={l.prompt ?? prompt} />
                <span className="break-all whitespace-pre-wrap">{l.node}</span>
              </>
            ) : (
              <div className="whitespace-pre-wrap">{l.node}</div>
            )}
          </div>
        ))}
        <div className="flex items-center">
          <Prompt text={prompt} />
          <div className="relative flex-1">
            <input
              ref={inputRef}
              autoFocus
              value={input}
              spellCheck={false}
              autoCapitalize="off"
              autoComplete="off"
              aria-label="Terminal input"
              onChange={(e) => setInput(e.target.value)}
              onKeyDown={onKey}
              className="peer w-full bg-transparent text-ink caret-transparent outline-none"
            />
            <span
              aria-hidden
              className="pointer-events-none absolute top-[3px] hidden h-[15px] w-[7.5px] animate-k-blink bg-accent peer-focus:block"
              style={{ left: `${input.length}ch` }}
            />
          </div>
        </div>
      </div>
    </div>
  );
}
