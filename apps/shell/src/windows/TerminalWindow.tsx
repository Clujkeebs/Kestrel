import { useEffect, useRef, useState } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import "@xterm/xterm/css/xterm.css";
import type { AppProps } from "../apps/types";
import { inServer, inTauri, isMac, onPtyExit, onPtyOutput, ptyKill, ptyResize, ptySpawn, ptyWrite } from "../lib/host";
import { useSettings } from "../stores/settingsStore";
import { useWindows } from "../stores/windowStore";
import { KestrelShell } from "./KestrelShell";
import { serverMe } from "../lib/server";

/**
 * Terminal app. In the desktop app it is a real shell (zsh/bash/fish/PowerShell)
 * on a pseudo-terminal owned by kestrel-core. On a server, the owner gets a real
 * Linux shell on that server. Everyone else (and the browser preview) gets the
 * built-in Kestrel command shell.
 */
const TOUCH_KEYS: [string, string][] = [
  ["Esc", "\x1b"],
  ["Tab", "\t"],
  ["Ctrl", ""],
  ["^C", "\x03"],
  ["↑", "\x1b[A"],
  ["↓", "\x1b[B"],
  ["←", "\x1b[D"],
  ["→", "\x1b[C"],
  ["|", "|"],
  ["~", "~"],
  ["/", "/"],
  ["-", "-"],
];

export function TerminalWindow(props: AppProps) {
  const real = inTauri() || (inServer() && !!serverMe()?.owner);
  return real ? <RealTerminal {...props} /> : <KestrelShell {...props} />;
}

function theme(accent: string) {
  return {
    background: "#00000000",
    foreground: "#ECECEF",
    cursor: accent,
    cursorAccent: "#0A0A0C",
    selectionBackground: accent + "55",
    black: "#1F1F28",
    red: "#FF5F57",
    green: "#3DDC97",
    yellow: "#F5C451",
    blue: "#7FB8FF",
    magenta: "#D9A7FF",
    cyan: "#7FE7FF",
    white: "#ECECEF",
    brightBlack: "#5D5D69",
    brightRed: "#FF7B72",
    brightGreen: "#5BE7AE",
    brightYellow: "#FFD479",
    brightBlue: "#A3CBFF",
    brightMagenta: "#E5C2FF",
    brightCyan: "#A6F0FF",
    brightWhite: "#FFFFFF",
  };
}

function RealTerminal({ windowId }: AppProps) {
  const host = useRef<HTMLDivElement>(null);
  const accent = useSettings((s) => s.accent);
  const termRef = useRef<Terminal | null>(null);
  const [error, setError] = useState<string | null>(null);
  const sendRef = useRef<((data: string) => void) | null>(null);
  const ctrlRef = useRef(false);
  const [ctrl, setCtrl] = useState(false);
  // iPad / phone keyboards have no Esc, Tab, Ctrl or arrows: show them as buttons.
  const [touch] = useState(() => typeof window !== "undefined" && !!window.matchMedia?.("(pointer: coarse)").matches);

  useEffect(() => {
    if (termRef.current) termRef.current.options.theme = theme(accent);
  }, [accent]);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const term = new Terminal({
      fontFamily: '"Kestrel Mono", ui-monospace, Menlo, monospace',
      fontSize: 12.5,
      lineHeight: 1.25,
      cursorBlink: true,
      cursorStyle: "bar",
      allowTransparency: true,
      scrollback: 10_000,
      theme: theme(useSettings.getState().accent),
    });
    termRef.current = term;
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.loadAddon(new WebLinksAddon());
    // OS shortcuts must still work while the shell has focus. On macOS ⌘ never
    // reaches the shell; elsewhere plain Ctrl+letter belongs to the shell
    // (Ctrl+W deletes a word), so the OS takes Ctrl+Shift+letter and F3.
    term.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown") return true;
      if (e.key === "F3") return false;
      if (isMac ? e.metaKey : e.ctrlKey && e.shiftKey) return false;
      return true;
    });
    term.open(el);
    fit.fit();

    let id: number | null = null;
    let disposed = false;
    let exited = false;
    // Output can arrive before spawn() resolves; buffer it by session id.
    const early = new Map<number, string[]>();
    const unlisten: (() => void)[] = [];

    const start = async () => {
      exited = false;
      try {
        const sid = await ptySpawn(term.cols, term.rows);
        if (disposed) return void ptyKill(sid);
        id = sid;
        for (const chunk of early.get(sid) ?? []) term.write(chunk);
        early.delete(sid);
        setError(null);
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      }
    };

    void (async () => {
      unlisten.push(
        await onPtyOutput(({ id: sid, data }) => {
          if (sid === id) term.write(data);
          else if (id === null) early.set(sid, [...(early.get(sid) ?? []), data]);
        }),
        await onPtyExit(({ id: sid, code }) => {
          if (sid !== id) return;
          exited = true;
          id = null;
          term.write(`\r\n\x1b[2m[shell exited${code === null ? "" : ` with code ${code}`} — press any key to start a new one]\x1b[0m\r\n`);
        }),
      );
      if (disposed) return unlisten.forEach((u) => u());
      await start();
    })();

    const send = (data: string) => {
      if (exited) return void start();
      if (id !== null) void ptyWrite(id, data).catch(() => {});
    };
    sendRef.current = send;
    const input = term.onData((data) => {
      // Sticky Ctrl from the touch key bar: the next letter becomes a control code.
      if (ctrlRef.current && data.length === 1 && /[a-z@[\\\]^_]/i.test(data)) {
        ctrlRef.current = false;
        setCtrl(false);
        return send(String.fromCharCode(data.toUpperCase().charCodeAt(0) & 0x1f));
      }
      send(data);
    });
    const title = term.onTitleChange((t) => t && useWindows.getState().setTitle(windowId, t.slice(0, 80)));

    let raf = 0;
    const ro = new ResizeObserver(() => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        try {
          fit.fit();
          if (id !== null) void ptyResize(id, term.cols, term.rows).catch(() => {});
        } catch {
          /* window minimized to zero size */
        }
      });
    });
    ro.observe(el);
    term.focus();

    return () => {
      disposed = true;
      ro.disconnect();
      cancelAnimationFrame(raf);
      input.dispose();
      title.dispose();
      unlisten.forEach((u) => u());
      if (id !== null) void ptyKill(id);
      term.dispose();
      termRef.current = null;
    };
  }, [windowId]);

  const key = (data: string) => {
    sendRef.current?.(data);
    termRef.current?.focus();
  };
  return (
    <div className="relative flex h-full flex-col bg-[#09090b]/85 px-3 pt-2 pb-1" onMouseDown={() => termRef.current?.focus()}>
      <div ref={host} className="min-h-0 w-full flex-1" />
      {touch && (
        <div
          className="flex shrink-0 gap-1 overflow-x-auto pt-1.5 pb-0.5"
          aria-label="Terminal keys"
          onMouseDown={(e) => e.preventDefault()}
        >
          {TOUCH_KEYS.map(([label, data]) => (
            <button
              key={label}
              className={`k-btn !h-8 shrink-0 !px-2.5 font-mono !text-[12px] ${label === "Ctrl" && ctrl ? "k-btn-accent" : ""}`}
              aria-label={label}
              onClick={() => {
                if (label === "Ctrl") {
                  ctrlRef.current = !ctrlRef.current;
                  setCtrl(ctrlRef.current);
                  termRef.current?.focus();
                } else key(data);
              }}
            >
              {label}
            </button>
          ))}
        </div>
      )}
      {error && (
        <div className="absolute inset-x-3 bottom-3 rounded-[9px] bg-danger/12 px-3 py-2 text-[12px] text-ink shadow-[inset_0_0_0_1px_rgb(255_69_58/0.3)]">
          {error}
        </div>
      )}
    </div>
  );
}
