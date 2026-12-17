/**
 * House rule: Kestrel never sounds or looks like a generic AI product.
 * This scans every user-visible string in the shell (string literals and JSX text that
 * contain a space, so ids and slugs like "app-forge" are left alone) and every class list
 * for the banned AI gradients. Add words here; never add exceptions.
 */
import { describe, expect, it } from "vitest";

export const BANNED_WORDS = [
  /\bforg(e|ed|es|ing)\b/i,
  /\bunleash/i,
  /\bseamless(ly)?\b/i,
  /\bsupercharg/i,
  /\brevolutioni[sz]/i,
  /\bempower/i,
  /\belevate\b/i,
  /\bgame[- ]?chang/i,
  /\bcutting[- ]edge\b/i,
  /\bnext[- ]gen/i,
  /\bharness the\b/i,
  /\bmagic(al|ally)?\b/i,
  /\bai[- ]powered\b/i,
  /\bai[- ]native\b/i,
  /\blorem ipsum\b/i,
  /\bdelve\b/i,
  /\beffortless(ly)?\b/i,
  /\bsynerg/i,
  /\bunlock (the|your|new)\b/i,
  /\bin today's\b/i,
  /\bworld[- ]class\b/i,
  /\bstate[- ]of[- ]the[- ]art\b/i,
  /\bbest[- ]in[- ]class\b/i,
  /\brobust\b/i,
  /\bleverag(e|ing)\b/i,
  /\bembark\b/i,
  /\btapestry\b/i,
  /\bgroundbreaking\b/i,
  /\bblazing(ly)?[- ]fast\b/i,
  /\bunparalleled\b/i,
  /\bsupercharge\b/i,
  /\bwizard\b/i,
  /✨|🚀|🪄/,
];

// Purple/blue "AI" gradients (CLAUDE.md design rules).
const BANNED_CLASSES = /\b(from|via|to)-(purple|violet|indigo|fuchsia)-\d{2,3}\b|\bbg-gradient-to-\w+ [^"]*(purple|violet|indigo)/;

// Every source file of the shell, as text (Vite inlines them for the test run).
const SOURCES = import.meta.glob(["../**/*.{ts,tsx,css}", "!../__tests__/**", "!../assets/**"], {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/** User-visible text: quoted strings and JSX text with at least one space. */
export function visibleStrings(src: string): string[] {
  const code = src.replace(/\/\*[\s\S]*?\*\//g, "").replace(/^\s*\/\/.*$/gm, "");
  const out: string[] = [];
  for (const re of [/"((?:[^"\\\n]|\\.)*)"/g, /'((?:[^'\\\n]|\\.)*)'/g, /`((?:[^`\\]|\\.)*)`/g, />([^<>{}]+)</g]) {
    for (const m of code.matchAll(re)) {
      const t = (m[1] ?? "").trim();
      if (t.includes(" ") && !/^(import|export)\b/.test(t)) out.push(t);
    }
  }
  return out;
}

describe("no generic AI wording or look", () => {
  it("visibleStrings finds UI text and skips ids", () => {
    const s = visibleStrings(`const a = "app-forge"; <b>Forge it now</b>; t("Seamless magic")`);
    expect(s).toEqual(["Seamless magic", "Forge it now"]);
  });

  it("the shell's UI text uses plain words", () => {
    const hits: string[] = [];
    for (const [f, src] of Object.entries(SOURCES)) {
      for (const s of visibleStrings(src)) {
        if (/\bclassName\b|^[\w\-:/[\]!.%#() ]+$/.test(s) && !/[A-Z][a-z]+ [a-z]/.test(s)) continue; // class lists
        const bad = BANNED_WORDS.find((w) => w.test(s));
        if (bad) hits.push(`${f}: "${s.slice(0, 90)}" (${bad})`);
      }
      const cls = src.match(BANNED_CLASSES);
      if (cls) hits.push(`${f}: AI gradient "${cls[0]}"`);
    }
    expect(hits).toEqual([]);
  });

  it("what the Home Screen and the page title show uses plain words", () => {
    const pages = import.meta.glob(["../../public/manifest.webmanifest", "../../index.html"], {
      query: "?raw",
      import: "default",
      eager: true,
    }) as Record<string, string>;
    expect(Object.keys(pages).length).toBe(2);
    const hits = Object.entries(pages).flatMap(([f, src]) => BANNED_WORDS.filter((w) => w.test(src)).map((w) => `${f} (${w})`));
    expect(hits).toEqual([]);
  });
});
