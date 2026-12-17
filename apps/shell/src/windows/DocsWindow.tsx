import { useEffect, useMemo, useRef, useState } from "react";
import { Bold, ChevronLeft, BookOpen, Columns2, Heading1, Heading2, List, ListChecks, PenLine, Plus, Search, Trash2 } from "lucide-react";
import type { AppProps } from "../apps/types";
import { Markdown } from "../lib/markdown";
import { hasHost, inServer } from "../lib/host";
import { richSupported } from "../lib/richdoc";
import { relativeTime } from "../lib/time";
import { RichEditor, type RichEditorApi } from "./RichEditor";
import { useDocs } from "../stores/docsStore";
import { useWindows } from "../stores/windowStore";

type Mode = "write" | "split" | "read";

export function DocsWindow({ windowId }: AppProps) {
  const { docs, activeId, create, update, remove, setActive, error: saveError, saving } = useDocs();
  // Delete asks once: the first tap arms it, the second deletes.
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  // Docs open as a formatted page you can type on directly (no # or ** marks). Split view
  // stays one tap away for people who like to see the Markdown too.
  const [mode, setMode] = useState<Mode>("write");
  // A doc the styled editor can't show losslessly (tables, code) opens formatted; clicking
  // it opens the plain Markdown editor.
  const [plain, setPlain] = useState(false);
  // In a narrow window (a phone) the list and the doc take turns filling it.
  const rootRef = useRef<HTMLDivElement>(null);
  const [narrow, setNarrow] = useState(false);
  const [pane, setPane] = useState<"list" | "doc">("list");
  useEffect(() => {
    const el = rootRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setNarrow(el.offsetWidth < 600));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const [query, setQuery] = useState("");
  const [, tick] = useState(0);
  const editorRef = useRef<HTMLTextAreaElement>(null);
  const richRef = useRef<RichEditorApi>(null);
  // A doc made with "New doc": its editor takes the keyboard the moment it shows it, so the
  // first keystroke isn't lost to a frame-late focus (e2e: "- pack box" lost its "-").
  const justMade = useRef<string | null>(null);
  const doc = docs.find((d) => d.id === activeId) ?? docs[0];
  // Write mode shows headings, bold and lists styled as you type. Docs with tables, code
  // blocks or quotes keep the plain Markdown editor, so nothing gets lost.
  // Decided when a doc opens for writing, so typing a "> " mid-sentence doesn't swap editors.
  const body = doc?.body ?? "";
  const bodyRef = useRef(body);
  bodyRef.current = body;
  const rich = useMemo(() => mode === "write" && richSupported(bodyRef.current), [mode, doc?.id]);
  useEffect(() => setPlain(false), [doc?.id]);
  useEffect(() => {
    if (narrow && mode === "split") setMode("write");
  }, [narrow, mode]);
  // Write view on a doc the styled editor can't hold: the formatted page until it's clicked.
  const page = mode === "read" || (mode === "write" && !rich && !plain);
  const focusEnd = () =>
    requestAnimationFrame(() => {
      if (richRef.current) return richRef.current.focusEnd();
      const el = editorRef.current;
      if (!el) return;
      el.focus();
      el.setSelectionRange(el.value.length, el.value.length);
    });

  useEffect(() => {
    const t = window.setInterval(() => tick((n) => n + 1), 15_000);
    return () => window.clearInterval(t);
  }, []);

  useEffect(() => {
    useWindows.getState().setTitle(windowId, doc ? `${doc.title} — Docs` : "Docs");
  }, [doc?.title, windowId]);

  const filtered = useMemo(() => {
    const q = query.toLowerCase().trim();
    const list = [...docs].sort((a, b) => b.updatedAt - a.updatedAt);
    return q ? list.filter((d) => d.title.toLowerCase().includes(q) || d.body.toLowerCase().includes(q)) : list;
  }, [docs, query]);

  const words = doc ? (doc.body.match(/\S+/g)?.length ?? 0) : 0;

  // The format bar: write the formatting for them, at the line (or selection) they're on.
  const format = (kind: "h1" | "h2" | "list" | "check" | "bold") => {
    if (rich) return richRef.current?.run(kind);
    const el = editorRef.current;
    if (!el || !doc) return;
    const { selectionStart: a, selectionEnd: b, value } = el;
    let next = value;
    let caret = b;
    if (kind === "bold") {
      next = `${value.slice(0, a)}**${value.slice(a, b) || "bold"}**${value.slice(b)}`;
      caret = b + (a === b ? 6 : 4);
    } else {
      const start = value.lastIndexOf("\n", a - 1) + 1;
      const line = value.slice(start).split("\n")[0] ?? "";
      const bare = line.replace(/^(#{1,6}\s+|[-*]\s+\[[ x]\]\s+|[-*]\s+)/, "");
      const prefix = { h1: "# ", h2: "## ", list: "- ", check: "- [ ] " }[kind];
      const replaced = line.startsWith(prefix) ? bare : prefix + bare;
      next = value.slice(0, start) + replaced + value.slice(start + line.length);
      caret = start + replaced.length;
    }
    update(doc.id, next);
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(caret, caret);
    });
  };

  return (
    <div ref={rootRef} className="flex h-full bg-[var(--k-side)]">
      {/* Sidebar */}
      <aside
        className={`flex shrink-0 flex-col border-r border-white/[0.06] bg-black/20 ${
          narrow ? (pane === "list" ? "w-full border-r-0" : "hidden") : "w-[212px]"
        }`}
      >
        <div className="flex items-center gap-1.5 p-2.5">
          <div className="relative flex-1">
            <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-faint" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search docs"
              className="k-input !h-[28px] !pl-7 !text-[12px]"
            />
          </div>
          <button
            title="New doc"
            aria-label="New doc"
            onClick={() => {
              justMade.current = create();
              setMode("write");
              setPane("doc");
              focusEnd();
            }}
            className="k-btn !size-[28px] !p-0"
          >
            <Plus className="size-3.5" />
          </button>
        </div>
        <div className="min-h-0 flex-1 space-y-px overflow-y-auto px-1.5 pb-2">
          {filtered.map((d) => {
            const active = d.id === doc?.id;
            const preview = d.body
              .replace(/^#.*$/m, "")
              .replace(/\[[ xX]\]/g, "")
              .replace(/[#*`>\-[\]]/g, "")
              .trim()
              .slice(0, 70);
            return (
              <button
                key={d.id}
                onClick={() => {
                  setActive(d.id);
                  setPane("doc");
                  if (!d.body.trim()) setMode("write");
                }}
                className={`group relative w-full rounded-[8px] px-2.5 py-2 text-left transition-colors ${
                  active ? "bg-white/[0.07]" : "hover:bg-white/[0.035]"
                }`}
              >
                {active && <span className="absolute top-2.5 bottom-2.5 left-0 w-[2px] rounded-full bg-accent" />}
                <div className="flex items-center justify-between gap-2">
                  <span className={`truncate text-[12.5px] font-medium ${active ? "text-ink" : "text-ink/80"}`}>{d.title}</span>
                  <span className="shrink-0 text-[10.5px] text-faint tabular-nums">{relativeTime(d.updatedAt)}</span>
                </div>
                <div className="mt-0.5 line-clamp-2 text-[11.5px] leading-snug text-faint">{preview || "Empty"}</div>
              </button>
            );
          })}
          {!filtered.length && (
            <div className="px-3 py-6 text-center text-[12px] text-faint">
              {query.trim() ? `No docs match “${query}”.` : "No docs yet."}
            </div>
          )}
        </div>
      </aside>

      {/* Editor */}
      <section className={`min-w-0 flex-1 flex-col ${narrow && pane === "list" ? "hidden" : "flex"}`}>
        <div className="flex h-10 shrink-0 items-center justify-between gap-1 border-b border-white/[0.06] px-3 [@media(pointer:coarse)]:h-12">
          {narrow && (
            <button
              aria-label="All docs"
              title="All docs"
              onClick={() => setPane("list")}
              className="grid size-9 shrink-0 place-items-center rounded-[8px] text-mute hover:bg-white/[0.07] hover:text-ink"
            >
              <ChevronLeft className="size-5" />
            </button>
          )}
          <div className="flex rounded-[8px] bg-black/30 p-[3px] shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.05)]">
            {(
              [
                ["write", PenLine, "Write"],
                ["split", Columns2, "Split"],
                ["read", BookOpen, "Read"],
              ] as const
            )
              // Side by side doesn't fit a phone.
              .filter(([m]) => !(narrow && m === "split"))
              .map(([m, Icon, label]) => (
                <button
                  key={m}
                  onClick={() => setMode(m)}
                  className={`flex h-6 items-center gap-1.5 rounded-[6px] px-2.5 text-[11.5px] font-medium transition-colors [@media(pointer:coarse)]:h-9 [@media(pointer:coarse)]:px-3.5 ${
                    mode === m ? "bg-white/[0.09] text-ink shadow-[inset_0_1px_0_rgb(var(--k-hi)/0.06)]" : "text-faint hover:text-mute"
                  }`}
                >
                  <Icon className="size-3.5" />
                  <span className={narrow ? "sr-only" : ""}>{label}</span>
                </button>
              ))}
          </div>
          {!page && doc && (
            <div className="flex min-w-0 items-center gap-0.5 overflow-x-auto [scrollbar-width:none]" aria-label="Formatting">
              {(
                [
                  ["h1", Heading1, "Title"],
                  ["h2", Heading2, "Heading"],
                  ["bold", Bold, "Bold"],
                  ["list", List, "List"],
                  ["check", ListChecks, "Checklist"],
                ] as const
              ).map(([k, Icon, label]) => (
                <button
                  key={k}
                  title={label}
                  aria-label={label}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => format(k)}
                  className="grid size-7 shrink-0 place-items-center rounded-[7px] text-mute transition-colors hover:bg-white/[0.07] hover:text-ink [@media(pointer:coarse)]:size-10"
                >
                  <Icon className="size-4" />
                </button>
              ))}
            </div>
          )}
          {doc && (
            <button
              title="Delete doc"
              aria-label={confirmDelete === doc.id ? "Confirm delete" : "Delete doc"}
              onClick={() => {
                if (confirmDelete === doc.id) {
                  remove(doc.id);
                  setConfirmDelete(null);
                } else {
                  setConfirmDelete(doc.id);
                  window.setTimeout(() => setConfirmDelete((c) => (c === doc.id ? null : c)), 4000);
                }
              }}
              className={`flex h-7 shrink-0 items-center gap-1.5 rounded-[7px] px-2 text-[12px] transition-colors [@media(pointer:coarse)]:h-10 ${
                confirmDelete === doc.id ? "bg-danger/15 text-danger" : "text-faint hover:bg-danger/10 hover:text-danger"
              }`}
            >
              <Trash2 className="size-3.5" />
              {confirmDelete === doc.id && "Delete this doc?"}
            </button>
          )}
        </div>

        {doc ? (
          <div className="flex min-h-0 flex-1">
            {rich && doc && (
              <RichEditor
                ref={richRef}
                docId={doc.id}
                body={doc.body}
                focusOnOpen={justMade.current === doc.id}
                onChange={(md) => update(doc.id, md)}
              />
            )}
            {(mode === "split" || (mode === "write" && !rich && plain)) && (
              <textarea
                ref={editorRef}
                value={doc.body}
                onChange={(e) => update(doc.id, e.target.value)}
                aria-label="Document"
                placeholder={"Title\n\nStart writing…"}
                // Written in the normal reading font (not code): the format bar adds the marks.
                className={`min-h-0 flex-1 resize-none bg-transparent px-7 py-6 text-[15px] leading-[1.7] text-ink/90 outline-none placeholder:text-faint ${
                  mode === "split" ? "border-r border-white/[0.06]" : ""
                }`}
              />
            )}
            {(mode === "split" || page) && (
              <article
                className={`min-h-0 flex-1 overflow-y-auto px-8 py-6 select-text max-sm:px-5 ${page ? "cursor-text" : ""}`}
                title={page ? "Click to edit" : undefined}
                onClick={(e) => {
                  if (!page) return;
                  // Links, check boxes and selected text keep working; anywhere else starts editing.
                  if ((e.target as HTMLElement).closest("a, button, input, label")) return;
                  if (window.getSelection()?.toString()) return;
                  setMode("write");
                  setPlain(true);
                  focusEnd();
                }}
              >
                <div className="mx-auto max-w-[640px]">
                  <Markdown source={doc.body} />
                </div>
              </article>
            )}
          </div>
        ) : (
          <div className="grid flex-1 place-items-center text-[12.5px] text-faint">
            <button className="k-btn" onClick={() => create()}>
              <Plus className="size-3.5" /> New doc
            </button>
          </div>
        )}

        <footer className="flex h-7 shrink-0 items-center justify-between gap-3 border-t border-white/[0.06] px-3 text-[11px] whitespace-nowrap text-faint tabular-nums">
          <span className="shrink-0">
            {words.toLocaleString()} words
            <span className={narrow ? "hidden" : ""}> · {(doc?.body.length ?? 0).toLocaleString()} chars</span>
          </span>
          <span className="flex min-w-0 items-center gap-1.5 truncate" data-testid="docs-saved">
            <span className={`size-1.5 rounded-full ${saveError ? "bg-danger" : saving ? "animate-k-pulse bg-mute" : "bg-ok/80"}`} />
            {saveError
              ? `Not saved: ${saveError}`
              : saving
                ? "Saving…"
                : `${inServer() ? "Saved to your account" : hasHost() ? "Saved on this computer" : "Saved in this browser"} · ${doc ? relativeTime(doc.updatedAt) : "—"}`}
          </span>
        </footer>
      </section>
    </div>
  );
}
