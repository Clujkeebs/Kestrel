import { touchLayout } from "../lib/layout";
import { useEffect, useMemo, useRef, useState } from "react";
import { BookOpen, Columns2, PenLine, Plus, Search, Trash2 } from "lucide-react";
import type { AppProps } from "../apps/types";
import { Markdown } from "../lib/markdown";
import { hasHost, inServer } from "../lib/host";
import { relativeTime } from "../lib/time";
import { useDocs } from "../stores/docsStore";
import { useWindows } from "../stores/windowStore";

type Mode = "write" | "split" | "read";

export function DocsWindow({ windowId }: AppProps) {
  const { docs, activeId, create, update, remove, setActive, error: saveError } = useDocs();
  // Side-by-side needs room; an iPad or phone opens on the formatted page.
  const [mode, setMode] = useState<Mode>(() => (touchLayout() ? "read" : "split"));
  const [query, setQuery] = useState("");
  const [, tick] = useState(0);
  const editorRef = useRef<HTMLTextAreaElement>(null);
  const doc = docs.find((d) => d.id === activeId) ?? docs[0];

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

  return (
    <div className="flex h-full bg-[#0c0c0f]/70">
      {/* Sidebar */}
      <aside className="flex w-[212px] shrink-0 flex-col border-r border-white/[0.06] bg-black/20">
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
            onClick={() => {
              create();
              setMode("write");
              requestAnimationFrame(() => editorRef.current?.focus());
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
              .replace(/[#*`>\-[\]]/g, "")
              .trim()
              .slice(0, 70);
            return (
              <button
                key={d.id}
                onClick={() => setActive(d.id)}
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
          {!filtered.length && <div className="px-3 py-6 text-center text-[12px] text-faint">No docs match “{query}”.</div>}
        </div>
      </aside>

      {/* Editor */}
      <section className="flex min-w-0 flex-1 flex-col">
        <div className="flex h-10 shrink-0 items-center justify-between border-b border-white/[0.06] px-3">
          <div className="flex rounded-[8px] bg-black/30 p-[3px] shadow-[inset_0_0_0_1px_rgb(255_255_255/0.05)]">
            {(
              [
                ["write", PenLine, "Write"],
                ["split", Columns2, "Split"],
                ["read", BookOpen, "Read"],
              ] as const
            ).map(([m, Icon, label]) => (
              <button
                key={m}
                onClick={() => setMode(m)}
                className={`flex h-6 items-center gap-1.5 rounded-[6px] px-2.5 text-[11.5px] font-medium transition-colors ${
                  mode === m ? "bg-white/[0.09] text-ink shadow-[inset_0_1px_0_rgb(255_255_255/0.06)]" : "text-faint hover:text-mute"
                }`}
              >
                <Icon className="size-3.5" />
                {label}
              </button>
            ))}
          </div>
          {doc && (
            <button
              title="Delete doc"
              onClick={() => remove(doc.id)}
              className="grid size-7 place-items-center rounded-[7px] text-faint transition-colors hover:bg-danger/10 hover:text-danger"
            >
              <Trash2 className="size-3.5" />
            </button>
          )}
        </div>

        {doc ? (
          <div className="flex min-h-0 flex-1">
            {mode !== "read" && (
              <textarea
                ref={editorRef}
                value={doc.body}
                onChange={(e) => update(doc.id, e.target.value)}
                spellCheck={false}
                aria-label="Document source"
                className={`min-h-0 flex-1 resize-none bg-transparent px-6 py-5 font-mono text-[12.5px] leading-[1.75] text-ink/90 outline-none placeholder:text-faint ${
                  mode === "split" ? "border-r border-white/[0.06]" : ""
                }`}
              />
            )}
            {mode !== "write" && (
              <article className="min-h-0 flex-1 overflow-y-auto px-8 py-6 select-text">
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

        <footer className="flex h-7 shrink-0 items-center justify-between border-t border-white/[0.06] px-3 text-[11px] text-faint tabular-nums">
          <span>
            {words.toLocaleString()} words · {(doc?.body.length ?? 0).toLocaleString()} chars
          </span>
          <span className="flex items-center gap-1.5" data-testid="docs-saved">
            <span className={`size-1.5 rounded-full ${saveError ? "bg-danger" : "bg-ok/80"}`} />
            {saveError
              ? `Not saved: ${saveError}`
              : `${inServer() ? "Saved to your account" : hasHost() ? "Saved on this computer" : "Saved in this browser"} · ${doc ? relativeTime(doc.updatedAt) : "—"}`}
          </span>
        </footer>
      </section>
    </div>
  );
}
