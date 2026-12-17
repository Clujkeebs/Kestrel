/**
 * Sandbox runtime for generated widgets. Runs inside
 * <iframe sandbox="allow-scripts"> — an opaque origin with no cookies,
 * storage, Tauri IPC or access to the shell's DOM. The shell sends the widget
 * source; we compile it with Sucrase and render it with our own React.
 */
import { localDateOnly, noDoubleDollar } from "./fixups";
import "@tailwindcss/browser";
import * as React from "react";
import * as JsxRuntime from "react/jsx-runtime";
import { createRoot } from "react-dom/client";
import { transform } from "sucrase";
import * as sdk from "./sdk";
import { initStorage, post, receiveAppData, replaceStorage, setState } from "./sdk";
import type { ToFrame } from "./protocol";
import geistFont from "../assets/fonts/Geist-Variable.woff2?inline";

// A day written as YYYY-MM-DD means that day here, not UTC midnight (the day before in the US).
(window as unknown as { Date: DateConstructor }).Date = localDateOnly(Date);

// Design tokens so generated Tailwind classes match the OS.
const tokens = document.createElement("style");
tokens.setAttribute("type", "text/tailwindcss");
tokens.textContent = `
@theme {
  --font-sans: "Geist", system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI Variable Text", "Segoe UI", Roboto, sans-serif;
  /* Generated widgets reach for font-mono for numbers and end up with typewriter text:
     the interface font with even-width digits reads like a real OS. */
  --font-mono: "Geist", system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI Variable Text", "Segoe UI", Roboto, sans-serif;
  --color-surface: #121216; --color-raised: #18181d; --color-line: #1f1f28;
  --color-ink: #ececef; --color-mute: #9a9aa6; --color-faint: #7c7c88; --color-ghost: #3a3a44;
  --color-danger: #ff453a; --color-ok: #3ddc97;
}
@theme inline { --color-accent: var(--k-accent); --color-accent-ink: #0a0a0c; }
:root { color-scheme: dark; --k-accent: #ff5500; --k-hi: 255 255 255; --ink: var(--color-ink); --text: var(--color-ink); --fg: var(--color-ink); --mute: var(--color-mute); --muted: var(--color-mute); --faint: var(--color-faint); --accent: var(--k-accent); --surface: var(--color-surface); --line: var(--color-line); color: var(--color-ink); font: 13px/1.45 "Geist", system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI Variable Text", "Segoe UI", Roboto, sans-serif; font-variant-numeric: tabular-nums; -webkit-font-smoothing: antialiased; }
/* A desktop widget is a card, not a column one word wide. */
html:not(.k-app) #root > * { min-width: 220px; max-width: 340px; }
html.k-fill:not(.k-app) #root > * { width: var(--k-fill); min-width: 0; max-width: none; box-sizing: border-box; }
.k-glass { background: var(--color-raised); box-shadow: inset 0 0 0 1px rgb(var(--k-hi) / 0.08), inset 0 1px 0 rgb(var(--k-hi) / 0.06); }
html.k-app * { overflow-anchor: none; }
html.k-empty #root > * { display: none; }
html.k-empty #root::before { content: attr(data-empty); display: block; min-width: 220px; padding: 10px 12px; font-size: 12px; color: var(--color-mute); }
.k-label { font-size: 12px; font-weight: 600; letter-spacing: 0; color: var(--color-mute); }
.k-input { height: 30px; padding: 0 10px; border-radius: 8px; font-size: 12.5px; color: var(--color-ink); background: rgb(0 0 0 / .25); box-shadow: inset 0 0 0 1px rgb(var(--k-hi) / .08); outline: none; }
.k-input:focus { box-shadow: inset 0 0 0 1px var(--k-accent); }
/* A choice looks like a choice: a chevron, not a filled-in text box (review 90). */
select.k-input { appearance: none; -webkit-appearance: none; padding-right: 28px; background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='10' height='6' viewBox='0 0 10 6'%3E%3Cpath d='M1 1l4 4 4-4' fill='none' stroke='%23999' stroke-width='1.5' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E"); background-repeat: no-repeat; background-position: right 10px center; background-size: 10px 6px; }
/* Touch screens: fields, choices, buttons and ticks are finger-sized (44 px), text 14 px. */
@media (pointer: coarse) {
  html.k-app .k-input, html.k-app input:not([type=checkbox]):not([type=radio]):not([type=range]):not([type=color]):not([type=file]), html.k-app select { min-height: 44px; font-size: 14px; }
  html.k-app button { min-height: 44px; }
  html.k-app input[type=checkbox] { width: 24px; height: 24px; }
  html.k-app label:has(> input[type=checkbox]) { min-height: 44px; }
}
html.k-app, html.k-app body, html.k-app #root { height: 100%; width: 100%; }
html.k-app #root { display: block !important; }
/* Plain fields and buttons look like fields and buttons even when generated code forgets
   to style them (the reset leaves them invisible). Utilities still override these. */
@layer base {
  input:not([type=checkbox]):not([type=radio]):not([type=range]):not([type=color]):not([type=file]), textarea, select {
    min-height: 30px; padding: 0 10px; border-radius: 8px; font-size: 12.5px; color: var(--color-ink);
    background-color: rgb(0 0 0 / .25); box-shadow: inset 0 0 0 1px rgb(var(--k-hi) / .1); outline: none;
  }
  textarea { padding: 8px 10px; }
  input:focus, textarea:focus, select:focus { box-shadow: inset 0 0 0 1px var(--k-accent); }
  input::placeholder, textarea::placeholder { color: var(--color-faint); }
  button { cursor: pointer; min-height: 28px; padding: 0 11px; border-radius: 7px; font-size: 12px; font-weight: 500;
    color: var(--color-ink); background-color: rgb(var(--k-hi) / .06); box-shadow: inset 0 0 0 1px rgb(var(--k-hi) / .08); }
  button:hover:not(:disabled) { background-color: rgb(var(--k-hi) / .1); }
  button:disabled { opacity: .45; cursor: default; }
  input[type=checkbox], input[type=radio] { accent-color: var(--k-accent); }
  /* Dropdowns and dates drawn like the OS's own fields, not the browser's. */
  select { appearance: none; -webkit-appearance: none; padding-right: 28px;
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='10' height='6' viewBox='0 0 10 6'%3E%3Cpath d='M1 1l4 4 4-4' fill='none' stroke='%239a9aa6' stroke-width='1.5' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E");
    background-repeat: no-repeat; background-position: right 10px center; }
  select option { background: var(--color-raised); color: var(--color-ink); }
  input[type=date], input[type=time], input[type=datetime-local] { color-scheme: dark; }
  input[type=date]::-webkit-calendar-picker-indicator { opacity: .55; cursor: pointer; }
}
/* An app's last row is never cut off by the window's bottom edge. */
html.k-app #root { padding-bottom: 16px; box-sizing: border-box; overflow: auto; }
.k-found { background: color-mix(in srgb, var(--k-accent, #ff5500) 16%, transparent); box-shadow: 0 0 0 8px color-mix(in srgb, var(--k-accent, #ff5500) 16%, transparent); border-radius: 4px; transition: background 0.6s, box-shadow 0.6s; }
.k-btn:hover { background-color: rgb(var(--k-hi) / .1); }
.k-btn-accent { background-color: var(--k-accent); color: #0a0a0c; }
.k-btn-accent:hover { background-color: color-mix(in oklab, var(--k-accent) 88%, white); }
.k-btn { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 11px; border-radius: 7px; font-size: 12px; font-weight: 500; color: var(--color-ink); background: rgb(var(--k-hi) / .06); box-shadow: inset 0 0 0 1px rgb(var(--k-hi) / .08); }
/* Light looks (paper, daylight): white-on-dark overlays flip to black-on-light. */
:root[data-theme="light"] { color-scheme: light; --k-hi: 0 0 0; --color-white: #000; --color-black: #fff; --color-line: color-mix(in oklab, var(--color-ink) 13%, var(--color-surface)); --color-ghost: color-mix(in oklab, var(--color-ink) 30%, var(--color-surface)); }
:root[data-theme="light"] .k-input, :root[data-theme="light"] input:not([type=checkbox]):not([type=radio]):not([type=range]):not([type=color]):not([type=file]), :root[data-theme="light"] textarea, :root[data-theme="light"] select { background-color: rgb(255 255 255 / .8); box-shadow: inset 0 0 0 1px rgb(0 0 0 / .12); }
:root[data-theme="light"] input[type=date], :root[data-theme="light"] input[type=time], :root[data-theme="light"] input[type=datetime-local] { color-scheme: light; }
`;
document.head.appendChild(tokens);
// The interface font, inside the script: a sandboxed frame can't fetch the shell's files.
const font = document.createElement("style");
font.textContent = `@font-face { font-family: "Geist"; src: url(${geistFont}) format("woff2"); font-weight: 100 900; font-display: swap; }`;
document.head.appendChild(font);

const MODULES: Record<string, unknown> = {
  react: React,
  "react/jsx-runtime": JsxRuntime,
  "@kestrel/widget-sdk": sdk,
};

/** Every SDK helper and React itself are in scope even when a widget forgot to import them
 *  ("daysUntil is not defined" broke home-screen boxes; "React is not defined", review 141); the widget's own code runs in an inner scope so it can still redeclare them. */
const PRELUDE = `const {${Object.keys(sdk)
  .filter((k) => /^[A-Za-z_$][\w$]*$/.test(k) && k !== "default")
  .join(", ")}} = require("@kestrel/widget-sdk");
const React = require("react");
const { useState, useEffect, useMemo, useRef, useCallback } = React;`;

type Loaded = (require: (m: string) => unknown, exports: Record<string, unknown>, module: { exports: Record<string, unknown> }) => void;

function load(source: string): Promise<React.ComponentType> {
  const { code: compiled } = transform(source, { transforms: ["typescript", "jsx", "imports"], jsxRuntime: "automatic", production: true });
  const code = noDoubleDollar(compiled);
  return new Promise((resolve, reject) => {
    const w = window as unknown as { __kestrelWidget?: (f: Loaded) => void };
    w.__kestrelWidget = (factory) => {
      try {
        const module = { exports: {} as Record<string, unknown> };
        factory(
          (m) => {
            if (!(m in MODULES)) throw new Error(`Widgets can't import "${m}"`);
            return MODULES[m];
          },
          module.exports,
          module,
        );
        const C = (module.exports.default ?? module.exports) as React.ComponentType;
        if (typeof C !== "function") throw new Error("The widget must export default a component.");
        resolve(C);
      } catch (e) {
        reject(e);
      }
    };
    // A blob: script keeps 'unsafe-eval' out of the CSP entirely.
    const url = URL.createObjectURL(
      new Blob([`window.__kestrelWidget(function(require, exports, module){\n${PRELUDE}\n(function(){\n${code}\n})();\n});`], {
        type: "text/javascript",
      }),
    );
    const s = document.createElement("script");
    s.src = url;
    s.onerror = () => reject(new Error("The widget failed to load."));
    s.onload = () => URL.revokeObjectURL(url);
    document.head.appendChild(s);
  });
}

/** Bumped when app data arrives: a widget that crashed on empty apps tries again with rows. */
const dataListeners = new Set<() => void>();

class Guard extends React.Component<{ children: React.ReactNode }, { failed: boolean }> {
  state = { failed: false };
  // Review 88: built while the apps were empty, it crashed and stayed blank after entries came.
  private retry = () => {
    if (this.state.failed) this.setState({ failed: false });
  };
  componentDidMount() {
    dataListeners.add(this.retry);
  }
  componentWillUnmount() {
    dataListeners.delete(this.retry);
  }
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch(error: Error) {
    post({ type: "error", message: error.message });
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

/** Scroll to the first list row that mentions `text` and mark it briefly (rendering can lag a frame). */
function findRow(text: string, tries = 30) {
  const needle = text.trim().toLowerCase();
  if (!needle) return;
  const has = (el: Element) => (el.textContent ?? "").toLowerCase().includes(needle);
  const rows = Array.from(document.querySelectorAll<HTMLElement>("li, tr"));
  let hit = rows.find(has);
  if (!hit) {
    // Apps laid out with plain blocks: the innermost element naming it, widened to its row
    // (the block whose parent holds the other rows).
    const all = Array.from(document.querySelectorAll<HTMLElement>("#root *"));
    let el = all.filter(has).find((e) => !Array.from(e.children).some(has));
    while (el?.parentElement && el.parentElement.id !== "root" && el.parentElement.children.length < 2) el = el.parentElement;
    if (
      el &&
      el.parentElement &&
      el.parentElement.id !== "root" &&
      (el.tagName === "SPAN" || el.tagName === "B" || el.tagName === "STRONG")
    )
      el = el.parentElement;
    hit = el;
  }
  if (!hit) {
    if (tries > 0) window.setTimeout(() => findRow(text, tries - 1), 150);
    return;
  }
  // Scroll only inside the app: scrollIntoView can also move the window around the frame.
  let box: HTMLElement | null = hit.parentElement;
  while (box && !(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement;
  const scroller = box ?? (document.scrollingElement as HTMLElement | null);
  // Already in view: leave the scroll alone (the totals at the top stay visible).
  const inView = (() => {
    const r = hit.getBoundingClientRect();
    const b = (box ?? document.documentElement).getBoundingClientRect();
    return r.top >= b.top && r.bottom <= Math.min(b.bottom, window.innerHeight);
  })();
  if (scroller && !inView) {
    const top = hit.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop;
    scroller.scrollTop = Math.max(0, top - scroller.clientHeight / 2 + hit.offsetHeight / 2);
  }
  hit.classList.add("k-found");
  window.setTimeout(() => hit.classList.remove("k-found"), 2400);
}

const rootEl = document.getElementById("root")!;
let started = false;

window.addEventListener("message", (e: MessageEvent<ToFrame>) => {
  if (e.source !== window.parent || !e.data || typeof e.data !== "object") return;
  const msg = e.data;
  if (msg.type === "state") return setState(msg.state);
  if (msg.type === "data") return replaceStorage(msg.data ?? {});
  if (msg.type === "appData") {
    receiveAppData(msg.app, msg.data ?? {});
    dataListeners.forEach((f) => f());
    return;
  }
  if (msg.type === "find") return findRow(String(msg.text ?? ""));
  if (msg.type === "fill") {
    const w = Math.round(Number(msg.w) || 0);
    document.documentElement.classList.toggle("k-fill", w >= 160);
    if (w >= 160) document.documentElement.style.setProperty("--k-fill", `${w}px`);
    return;
  }
  if (msg.type !== "init" || started) return;
  started = true;
  const isApp = msg.mode === "app";
  if (isApp) document.documentElement.classList.add("k-app");
  initStorage(msg.data, isApp);
  setState(msg.state);
  load(msg.source)
    .then((Component) => {
      createRoot(rootEl).render(
        <Guard>
          <Component />
        </Guard>,
      );
      const report = () => {
        const r = rootEl.getBoundingClientRect();
        post({ type: "size", w: Math.ceil(r.width), h: Math.ceil(r.height) });
      };
      new ResizeObserver(report).observe(rootEl);
      if (!isApp) {
        // A widget that renders no words at all (an empty list it hides) still says what it is.
        const label = String(msg.name ?? "")
          .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
          .trim();
        rootEl.dataset.empty = `${label || "This widget"} · nothing to show yet`;
        let lastBlank = false;
        // Its words, once they settle: Kestrel keeps them so an agent can read what it shows.
        // null, not "": a widget that stays blank reports that too, so the agent that built it
        // hears it shows nothing (review 83: a blank profit widget reported as "on your desktop").
        let lastText: string | null = null;
        let textTimer = 0;
        const sendText = () => {
          window.clearTimeout(textTimer);
          textTimer = window.setTimeout(() => {
            const text = (rootEl.innerText || rootEl.textContent || "")
              .replace(/[ \t]+/g, " ")
              .replace(/\n{2,}/g, "\n")
              .trim()
              .slice(0, 2000);
            if (text !== lastText) post({ type: "text", text });
            lastText = text;
          }, 500);
        };
        const check = () => {
          sendText();
          const blank = !(rootEl.textContent ?? "").trim() && !rootEl.querySelector("img,svg,canvas,video,input,button");
          document.documentElement.classList.toggle("k-empty", blank);
          if (blank !== lastBlank) post({ type: "blank", blank });
          lastBlank = blank;
        };
        new MutationObserver(check).observe(rootEl, { childList: true, subtree: true, characterData: true });
        window.setTimeout(check, 400);
      }
      requestAnimationFrame(report);
      // Browsers pause animation frames and resize callbacks in off-screen sandboxed frames
      // (a widget below the fold on a phone): plain timers still run, so it reports anyway.
      window.setTimeout(report, 60);
      window.setTimeout(report, 600);
    })
    .catch((err: unknown) => post({ type: "error", message: err instanceof Error ? err.message : String(err) }));
});

window.addEventListener("error", (e) => post({ type: "error", message: e.message }));
// Keep OS shortcuts working while the frame has focus: hand modifier combos (and F3) to the shell.
window.addEventListener(
  "keydown",
  (e) => {
    if (!(e.ctrlKey || e.metaKey || e.key === "F3") || ["Control", "Meta", "Shift", "Alt"].includes(e.key)) return;
    post({ type: "key", key: e.key, code: e.code, ctrl: e.ctrlKey, meta: e.metaKey, shift: e.shiftKey, alt: e.altKey });
  },
  true,
);
post({ type: "ready" });
