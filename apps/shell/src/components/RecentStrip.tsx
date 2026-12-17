import { useEffect, useState } from "react";
import { FileText, StickyNote } from "lucide-react";
import type { FileEntry } from "@kestrel/protocols";
import { files, hasHost } from "../lib/host";
import { openApp } from "../lib/actions";
import { useDocs } from "../stores/docsStore";
import { relativeTime } from "../lib/time";

const WEEKS = 1000 * 60 * 60 * 24 * 14;

/**
 * "Pick up where you left off" on Home: the docs and files you touched lately, one tap from
 * where they were. Shows nothing until there is something real to show.
 */
export function RecentStrip() {
  const docs = useDocs((s) => s.docs);
  const [recentFiles, setRecentFiles] = useState<FileEntry[]>([]);

  useEffect(() => {
    if (!hasHost()) return;
    let live = true;
    void useDocs.getState().syncFromCore();
    const load = () =>
      void files
        .list("")
        .then((l) => {
          if (!live) return;
          setRecentFiles(
            l.entries
              .filter((e) => !e.isDir && !e.hidden && Date.now() - e.modifiedMs < WEEKS)
              .sort((a, b) => b.modifiedMs - a.modifiedMs)
              .slice(0, 3),
          );
        })
        .catch(() => live && setRecentFiles([]));
    load();
    const t = window.setInterval(load, 60_000);
    return () => {
      live = false;
      window.clearInterval(t);
    };
  }, []);

  const recentDocs = docs
    .filter((d) => d.id !== "doc_welcome" && d.body.trim() && Date.now() - d.updatedAt < WEEKS)
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .slice(0, 3);

  if (!hasHost() || (recentDocs.length === 0 && recentFiles.length === 0)) return null;

  const item = (key: string, icon: React.ReactNode, title: string, sub: string, open: () => void) => (
    <li key={key}>
      <button
        onClick={open}
        className="flex w-full min-w-0 items-center gap-3 rounded-[10px] px-3 py-2 text-left transition-colors hover:bg-white/[0.05]"
      >
        <span className="grid size-8 shrink-0 place-items-center rounded-[8px] bg-white/[0.05] text-mute">{icon}</span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[13px] text-ink">{title}</span>
          <span className="block truncate text-[11.5px] text-faint">{sub}</span>
        </span>
      </button>
    </li>
  );

  return (
    <section aria-label="Pick up where you left off" className="mt-5 shrink-0">
      <h3 className="px-1 pb-1.5 text-[11px] font-semibold tracking-[0.06em] text-faint uppercase">Pick up where you left off</h3>
      <ul className="grid grid-cols-2 gap-1 max-sm:grid-cols-1">
        {recentDocs.map((d) =>
          item(`doc-${d.id}`, <StickyNote className="size-4" />, d.title || "Untitled", `Doc · ${relativeTime(d.updatedAt)}`, () => {
            useDocs.getState().setActive(d.id);
            openApp("docs");
          }),
        )}
        {recentFiles.map((f) =>
          item(`file-${f.path}`, <FileText className="size-4" />, f.name, `File · ${relativeTime(f.modifiedMs)}`, () =>
            openApp("files", { dir: f.path.slice(0, f.path.lastIndexOf("/")) || "", select: f.path }),
          ),
        )}
      </ul>
    </section>
  );
}
