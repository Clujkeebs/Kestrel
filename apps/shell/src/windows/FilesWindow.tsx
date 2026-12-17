import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import {
  ArrowUp,
  Copy,
  Mail,
  Eye,
  EyeOff,
  File,
  FileCode2,
  FileImage,
  FileText,
  Folder,
  FolderPlus,
  Upload,
  X,
  HardDrive,
  ExternalLink,
  Search,
  Sparkles,
  Trash2,
} from "lucide-react";
import type { FileEntry, FileListing, FilePlace, FilePreview } from "@kestrel/protocols";
import type { AppProps } from "../apps/types";
import { fileToBase64, files, hasHost, inServer } from "../lib/host";
import { Markdown } from "../lib/markdown";
import { relativeTime } from "../lib/time";
import { useShell } from "../stores/shellStore";
import { useWindows } from "../stores/windowStore";

const CODE = /\.(ts|tsx|js|jsx|mjs|rs|py|go|rb|java|kt|swift|c|h|cpp|cs|php|sh|zsh|toml|yaml|yml|json|css|html|sql|lua)$/i;
const IMAGE = /\.(png|jpe?g|gif|webp|svg|heic|avif|bmp|ico)$/i;
const TEXT = /\.(md|txt|log|csv|rtf|ini|env|conf)$/i;

function iconFor(e: FileEntry) {
  if (e.isDir) return Folder;
  if (CODE.test(e.name)) return FileCode2;
  if (IMAGE.test(e.name)) return FileImage;
  if (TEXT.test(e.name)) return FileText;
  return File;
}

export function humanSize(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function FilesWindow(props: AppProps) {
  if (!hasHost()) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 bg-[var(--k-side)] px-10 text-center">
        <HardDrive className="size-8 text-mute" strokeWidth={1.5} />
        <div className="text-[14px] font-semibold text-ink">Files runs in the desktop app</div>
        <p className="max-w-[360px] text-[12px] leading-relaxed text-mute">
          A browser tab can't see your disk. Install Kestrel or run <span className="font-mono text-ink">pnpm tauri dev</span> to browse
          your home folder here.
        </p>
      </div>
    );
  }
  return <FileBrowser {...props} />;
}

function FileBrowser({ windowId, props }: AppProps) {
  const [places, setPlaces] = useState<FilePlace[]>([]);
  const [listing, setListing] = useState<FileListing | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [preview, setPreview] = useState<FilePreview | null>(null);
  const [showHidden, setShowHidden] = useState(false);
  const [filter, setFilter] = useState("");
  const [renaming, setRenaming] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const toast = useShell((s) => s.toast);

  const go = useCallback(
    async (path: string, select?: string) => {
      try {
        const l = await files.list(path);
        setListing(l);
        // `select` is a full path, or just a name in this folder (links from Today).
        setSelected(select ? (l.entries.find((e) => e.path === select || e.name === select)?.path ?? null) : null);
        setPreview(null);
        setFilter("");
        setError(null);
        const name = l.parent === null ? "Home" : (l.path.split(/[\\/]/).pop() ?? "Files");
        useWindows.getState().setTitle(windowId, `${name} — Files`);
      } catch (e) {
        setError(msg(e));
      }
    },
    [windowId],
  );

  useEffect(() => {
    void files
      .places()
      .then(setPlaces)
      .catch((e) => setError(msg(e)));
    // Spotlight can open Files at a folder with an item selected.
    void go(typeof props.dir === "string" ? props.dir : "", typeof props.select === "string" ? props.select : undefined);
    rootRef.current?.focus();
  }, [go]); // eslint-disable-line react-hooks/exhaustive-deps

  const visible = useMemo(() => {
    const q = filter.toLowerCase();
    return (listing?.entries ?? []).filter((e) => (showHidden || !e.hidden) && (!q || e.name.toLowerCase().includes(q)));
  }, [listing, showHidden, filter]);

  const sel = visible.find((e) => e.path === selected) ?? null;

  useEffect(() => {
    if (!sel || sel.isDir) return setPreview(null);
    let live = true;
    files
      .preview(sel.path)
      .then((p) => live && setPreview(p))
      .catch((e) => live && setPreview({ path: sel.path, size: sel.size, text: null, reason: msg(e) }));
    return () => {
      live = false;
    };
  }, [sel?.path]); // eslint-disable-line react-hooks/exhaustive-deps

  const refresh = (select?: string) => listing && go(listing.path, select);

  const open = (e: FileEntry) => {
    if (e.isDir) void go(e.path);
    // In a browser there's no other app to hand it to: the preview here is the file.
    else if (inServer()) setSelected(e.path);
    else void files.open(e.path).catch((err) => setError(msg(err)));
  };

  const trash = async (e: FileEntry) => {
    try {
      await files.trash(e.path);
      toast({
        title: `Moved “${e.name}” to the Trash`,
        body: "It's in the Trash, not gone.",
        action: {
          label: "Undo",
          run: () =>
            void files
              .untrash(e.path)
              .then(() => refresh(e.path))
              .catch((err) => toast({ title: `Couldn't put “${e.name}” back`, body: msg(err) })),
        },
      });
      await refresh();
    } catch (err) {
      setError(msg(err));
    }
  };

  const newFolder = async () => {
    if (!listing) return;
    const existing = new Set(listing.entries.map((e) => e.name));
    let name = "New Folder";
    for (let i = 2; existing.has(name); i++) name = `New Folder ${i}`;
    try {
      const path = await files.mkdir(listing.path, name);
      await refresh(path);
      setRenaming(path);
    } catch (err) {
      setError(msg(err));
    }
  };

  // Files from this device (an iPad's Files, a phone's photos) into the folder you're in.
  const [uploading, setUploading] = useState(0);
  const uploadHere = async (picked: FileList | null) => {
    if (!listing || !picked?.length) return;
    const folder = listing.path.slice(root.length).split(/[\\/]/).filter(Boolean).join("/");
    const list = Array.from(picked);
    setUploading(list.length);
    let last: string | undefined;
    try {
      for (const f of list) {
        last = await files.upload(f.name, await fileToBase64(f), folder);
        setUploading((n) => n - 1);
      }
    } catch (err) {
      setError(msg(err));
    } finally {
      setUploading(0);
      await refresh(last && (root.includes("\\") ? root + "\\" + last.replace(/\//g, "\\") : `${root}/${last}`));
    }
  };

  const commitRename = async (e: FileEntry, value: string) => {
    setRenaming(null);
    if (!value.trim() || value === e.name) return;
    try {
      const path = await files.rename(e.path, value);
      await refresh(path);
    } catch (err) {
      setError(msg(err));
    }
  };

  const [copied, setCopied] = useState(false);
  const copyText = () => {
    if (!preview?.text) return;
    void navigator.clipboard
      ?.writeText(preview.text)
      .then(() => {
        setCopied(true);
        window.setTimeout(() => setCopied(false), 1500);
      })
      .catch(() => {});
  };
  // A draft, straight into Mail: "Subject: …" on the first lines becomes the subject.
  const emailIt = () => {
    if (!preview?.text || !sel) return;
    let body = preview.text.replace(/^#+\s.*\n+/, "");
    let subject = sel.name.replace(/\.[a-z0-9]+$/i, "");
    const m = /^\**subject:?\**:?\s*(.+)$/im.exec(body);
    if (m?.[1]) {
      subject = m[1].replace(/\*\*/g, "").trim();
      body = body.replace(m[0], "").trim();
    }
    // "To: jane@shop.com" in the draft fills the To: field.
    let to = "";
    const t = /^\**to:?\**:?\s*<?([^\s<>@]+@[^\s<>]+\.[a-z]{2,})>?.*$/im.exec(body);
    if (t?.[1]) {
      to = t[1];
      body = body.replace(t[0], "").trim();
    }
    window.location.href = `mailto:${encodeURIComponent(to)}?subject=${encodeURIComponent(subject)}&body=${encodeURIComponent(body.slice(0, 6000))}`;
  };

  const askKestrel = () => {
    if (!preview?.text || !sel) return;
    const body = preview.text.length > 24_000 ? preview.text.slice(0, 24_000) + "\n…(truncated)" : preview.text;
    useShell.getState().askDrawer(`Here is ${sel.name}:\n\n\`\`\`\n${body}\n\`\`\`\n\nSummarize it and tell me anything I should act on.`);
  };

  const onKey = (ev: KeyboardEvent<HTMLDivElement>) => {
    if (renaming || (ev.target as HTMLElement).tagName === "INPUT") return;
    const i = visible.findIndex((e) => e.path === selected);
    if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
      ev.preventDefault();
      const next = visible[Math.max(0, Math.min(visible.length - 1, i + (ev.key === "ArrowDown" ? 1 : -1)))];
      if (!sel && visible[0] && i === -1) {
        setSelected(visible[0].path);
        return;
      }
      if (next) {
        setSelected(next.path);
        listRef.current?.querySelector(`[data-path="${CSS.escape(next.path)}"]`)?.scrollIntoView({ block: "nearest" });
      }
    } else if (ev.key === "Enter" && sel) {
      ev.preventDefault();
      open(sel);
    } else if (ev.key === "Backspace" && listing?.parent) {
      ev.preventDefault();
      void go(listing.parent, listing.path);
    } else if (ev.key === "F2" && sel) {
      setRenaming(sel.path);
    } else if ((ev.key === "Delete" || (ev.key === "Backspace" && (ev.metaKey || ev.ctrlKey))) && sel) {
      ev.preventDefault();
      void trash(sel);
    }
  };

  // Breadcrumbs relative to the home root.
  const root = places[0]?.path ?? "";
  const crumbs = useMemo(() => {
    if (!listing || !root) return [];
    const rel = listing.path.slice(root.length).split(/[\\/]/).filter(Boolean);
    const sep = root.includes("\\") ? "\\" : "/";
    return [{ name: "Home", path: root }, ...rel.map((n, i) => ({ name: n, path: root + sep + rel.slice(0, i + 1).join(sep) }))];
  }, [listing, root]);

  // Inside a subfolder, the place it belongs to stays highlighted (the deepest match).
  const here = listing?.path ?? "";
  const placeHere = places
    .filter((x) => here === x.path || here.startsWith(x.path.endsWith("/") ? x.path : x.path + "/"))
    .sort((a, b) => b.path.length - a.path.length)[0];

  return (
    <div ref={rootRef} className="flex h-full bg-[var(--k-side)] outline-none" tabIndex={0} onKeyDown={onKey}>
      <aside className="w-[170px] shrink-0 border-r border-white/[0.06] bg-black/20 p-2 max-sm:hidden">
        <div className="k-label px-2 pt-1 pb-2">Places</div>
        {places.map((p) => {
          const on = placeHere?.path === p.path;
          return (
            <button
              key={p.path}
              onClick={() => void go(p.path)}
              className={`mb-px flex h-7 w-full items-center gap-2 rounded-[7px] px-2 text-[12.5px] transition-colors [@media(pointer:coarse)]:h-10 [@media(pointer:coarse)]:text-[14px] ${
                on ? "bg-white/[0.08] text-ink" : "text-mute hover:bg-white/[0.035] hover:text-ink"
              }`}
            >
              <Folder className={`size-[14px] ${on ? "text-accent" : ""}`} strokeWidth={1.75} />
              {p.name}
            </button>
          );
        })}
      </aside>

      <section className="flex min-w-0 flex-1 flex-col">
        {/* Phones have no room for the Places column: the same places as a row of chips. */}
        {places.length > 1 && (
          <nav
            aria-label="Places"
            className="flex shrink-0 gap-1.5 overflow-x-auto border-b border-white/[0.06] px-2.5 py-2 [scrollbar-width:none] sm:hidden"
          >
            {places.map((p) => {
              const on = placeHere?.path === p.path;
              return (
                <button
                  key={p.path}
                  onClick={() => void go(p.path)}
                  aria-current={on ? "location" : undefined}
                  className={`flex h-9 shrink-0 items-center gap-1.5 rounded-full px-3.5 text-[13px] transition-colors ${
                    on ? "bg-white/[0.1] text-ink" : "bg-white/[0.04] text-mute"
                  }`}
                >
                  <Folder className={`size-[14px] ${on ? "text-accent" : ""}`} strokeWidth={1.75} />
                  {p.name}
                </button>
              );
            })}
          </nav>
        )}
        <div className="flex h-10 shrink-0 items-center gap-1.5 border-b border-white/[0.06] px-2.5">
          <button
            aria-label="Up one folder"
            disabled={!listing?.parent}
            onClick={() => listing?.parent && void go(listing.parent, listing.path)}
            className="grid size-7 place-items-center rounded-[7px] text-mute transition-colors hover:bg-white/[0.07] hover:text-ink disabled:opacity-30"
          >
            <ArrowUp className="size-4" />
          </button>
          <nav aria-label="Path" className="flex min-w-[5.5rem] flex-1 items-center gap-0.5 overflow-hidden text-[12.5px]">
            {/* A phone shows the folder you're in, in full ("… / Context"); Up goes back. */}
            {crumbs.length > 1 && <span className="hidden shrink-0 px-1 text-faint max-sm:inline">…</span>}
            {crumbs.map((c, i) => (
              <span
                key={c.path}
                className={`flex items-center gap-0.5 ${i === crumbs.length - 1 ? "min-w-[2.5rem] shrink-0 max-w-[70%] max-sm:max-w-full max-sm:shrink" : "min-w-0"} ${i < crumbs.length - 1 ? "max-sm:hidden" : ""}`}
              >
                {i > 0 && <span className="text-faint">/</span>}
                <button
                  onClick={() => void go(c.path)}
                  className={`truncate rounded-[5px] px-1.5 py-0.5 hover:bg-white/[0.07] ${i === crumbs.length - 1 ? "font-medium text-ink" : "text-mute"}`}
                >
                  {c.name}
                </button>
              </span>
            ))}
          </nav>
          <div className="relative w-[150px] max-sm:w-[96px] max-sm:min-w-[84px] max-sm:shrink-0">
            <Search className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-faint" />
            <input
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              placeholder="Filter"
              aria-label="Filter files"
              className="k-input !h-[26px] w-full !pl-7 !text-[12px]"
            />
          </div>
          <button
            aria-label={showHidden ? "Hide hidden files" : "Show hidden files"}
            title={showHidden ? "Hide hidden files" : "Show hidden files"}
            onClick={() => setShowHidden((v) => !v)}
            className="grid size-7 place-items-center rounded-[7px] text-mute transition-colors hover:bg-white/[0.07] hover:text-ink"
          >
            {showHidden ? <Eye className="size-4" /> : <EyeOff className="size-4" />}
          </button>
          <label
            aria-label="Upload files here"
            title="Upload files here"
            className={`k-btn !h-7 cursor-pointer !px-2 ${uploading ? "pointer-events-none opacity-60" : ""}`}
          >
            <Upload className="size-4" />
            <span className="text-[12px] max-sm:hidden">{uploading ? `Uploading ${uploading}…` : "Upload"}</span>
            <input
              type="file"
              multiple
              className="hidden"
              data-testid="files-upload"
              onChange={(e) => {
                void uploadHere(e.target.files);
                e.target.value = "";
              }}
            />
          </label>
          <button aria-label="New folder" title="New folder" onClick={() => void newFolder()} className="k-btn !h-7 !px-2">
            <FolderPlus className="size-4" />
          </button>
        </div>

        {error && (
          <div className="mx-3 mt-2 flex items-center justify-between rounded-[8px] bg-danger/10 px-3 py-1.5 text-[12px] text-danger">
            {error}
            <button className="text-faint hover:text-ink" onClick={() => setError(null)}>
              Dismiss
            </button>
          </div>
        )}

        <div className="relative flex min-h-0 flex-1">
          <div ref={listRef} role="listbox" aria-label="Files" className="@container min-h-0 flex-1 overflow-y-auto p-1.5">
            {visible.map((e) => {
              const Icon = iconFor(e);
              const isSel = e.path === selected;
              return (
                <div
                  key={e.path}
                  data-path={e.path}
                  role="option"
                  aria-selected={isSel}
                  // On a touch screen (iPad) one tap opens a folder; a file is selected to preview.
                  onClick={() => (e.isDir && window.matchMedia?.("(pointer: coarse)").matches ? open(e) : setSelected(e.path))}
                  onDoubleClick={() => open(e)}
                  className={`group/row grid h-[30px] grid-cols-[minmax(0,1fr)_110px_70px_28px] items-center @max-[520px]:grid-cols-[minmax(0,1fr)_64px_28px] max-sm:grid-cols-[minmax(0,1fr)_64px_40px] max-sm:gap-2 gap-3 rounded-[7px] px-2.5 text-[12.5px] [@media(pointer:coarse)]:h-[46px] [@media(pointer:coarse)]:text-[14px] ${
                    isSel ? "bg-accent/15 text-ink" : "text-ink/85 hover:bg-white/[0.035]"
                  } ${e.hidden ? "opacity-60" : ""}`}
                >
                  <span className="flex min-w-0 items-center gap-2">
                    <Icon className={`size-[15px] shrink-0 ${e.isDir ? "text-accent/90" : "text-mute"}`} strokeWidth={1.6} />
                    {renaming === e.path ? (
                      <input
                        autoFocus
                        defaultValue={e.name}
                        aria-label="New name"
                        onFocus={(ev) => {
                          const dot = e.isDir ? -1 : e.name.lastIndexOf(".");
                          ev.currentTarget.setSelectionRange(0, dot > 0 ? dot : e.name.length);
                        }}
                        onBlur={(ev) => void commitRename(e, ev.currentTarget.value)}
                        onKeyDown={(ev) => {
                          if (ev.key === "Enter") ev.currentTarget.blur();
                          if (ev.key === "Escape") setRenaming(null);
                          ev.stopPropagation();
                        }}
                        className="k-input !h-[22px] !px-1.5 !text-[12.5px]"
                      />
                    ) : (
                      <span className="truncate">{e.name}</span>
                    )}
                  </span>
                  <span className="truncate text-[11.5px] text-faint tabular-nums">{e.modifiedMs ? relativeTime(e.modifiedMs) : ""}</span>
                  {/* A phone keeps the room for the name: size is in the details below. */}
                  <span className="text-right text-[11.5px] text-faint tabular-nums @max-[520px]:hidden max-sm:hidden">
                    {e.isDir ? "—" : humanSize(e.size)}
                  </span>
                  {/* Rename, trash and more for this item without opening it (folders too). */}
                  <button
                    aria-label={`More for ${e.name}`}
                    title="More"
                    onClick={(ev) => {
                      ev.stopPropagation();
                      setSelected(e.path);
                    }}
                    className="grid size-7 place-items-center rounded-[6px] text-faint opacity-0 transition-opacity group-hover/row:opacity-100 hover:bg-white/[0.08] hover:text-ink [@media(pointer:coarse)]:size-10 [@media(pointer:coarse)]:opacity-100"
                  >
                    <span className="text-[15px] leading-none">⋯</span>
                  </button>
                </div>
              );
            })}
            {listing && !visible.length && (
              <div className="flex flex-col items-center gap-3 py-12 text-center">
                <FolderPlus className="size-8 text-ghost" strokeWidth={1.4} />
                <div className="text-[13px] text-mute">{filter ? `Nothing matches “${filter}”.` : "This folder is empty."}</div>
                {!filter && (
                  <div className="flex gap-2">
                    <label className={`k-btn cursor-pointer ${uploading ? "pointer-events-none opacity-60" : ""}`}>
                      <Upload className="size-4" /> Upload files
                      <input
                        type="file"
                        multiple
                        className="hidden"
                        onChange={(ev) => {
                          void uploadHere(ev.target.files);
                          ev.target.value = "";
                        }}
                      />
                    </label>
                    <button className="k-btn" onClick={() => void newFolder()}>
                      <FolderPlus className="size-4" /> New folder
                    </button>
                  </div>
                )}
              </div>
            )}
            {listing?.truncated && <div className="py-2 text-center text-[11px] text-faint">Showing the first 5,000 items.</div>}
          </div>

          {sel && (
            <aside className="flex w-[300px] shrink-0 flex-col border-l border-white/[0.06] bg-black/15 max-sm:absolute max-sm:inset-0 max-sm:z-10 max-sm:w-full max-sm:bg-[var(--k-panel)]">
              <div className="border-b border-white/[0.06] p-3">
                <div className="flex items-start gap-2">
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[13px] font-medium text-ink">{sel.name}</div>
                    <div className="mt-0.5 text-[11px] text-faint">
                      {sel.isDir ? "Folder" : humanSize(sel.size)} · {sel.modifiedMs ? relativeTime(sel.modifiedMs) : ""}
                    </div>
                  </div>
                  <button
                    aria-label="Close preview"
                    title="Close"
                    onClick={() => setSelected(null)}
                    className="grid size-7 shrink-0 place-items-center rounded-[7px] text-faint hover:bg-white/[0.07] hover:text-ink [@media(pointer:coarse)]:size-10"
                  >
                    <X className="size-4" />
                  </button>
                </div>
                {/* One row that scrolls sideways on a phone: buttons never wrap or run off. */}
                <div className="mt-2.5 flex flex-wrap gap-1.5 [&>*]:shrink-0 [&>*]:whitespace-nowrap">
                  {sel.isDir && (
                    <button className="k-btn k-btn-accent !h-7 !text-[11.5px]" onClick={() => open(sel)}>
                      Open folder
                    </button>
                  )}
                  <button className="k-btn !h-7 !text-[11.5px]" onClick={() => setRenaming(sel.path)}>
                    Rename
                  </button>
                  {!inServer() && !sel.isDir && (
                    <button className="k-btn k-btn-accent !h-7 !text-[11.5px]" onClick={() => open(sel)}>
                      <ExternalLink className="size-3.5" /> Open
                    </button>
                  )}
                  {preview?.text && (
                    <button className="k-btn !h-7 !text-[11.5px]" onClick={copyText} data-testid="file-copy">
                      <Copy className="size-3.5" /> {copied ? "Copied" : "Copy"}
                    </button>
                  )}
                  {preview?.text && /\.(md|txt)$/i.test(sel.name) && (
                    <button className="k-btn !h-7 !text-[11.5px]" onClick={emailIt} title="Open it as an email draft in Mail">
                      <Mail className="size-3.5" /> Email it
                    </button>
                  )}
                  {preview?.text && (
                    <button className="k-btn !h-7 !text-[11.5px]" onClick={askKestrel} aria-label="Ask Kestrel">
                      <Sparkles className="size-3.5" /> Ask
                    </button>
                  )}
                  <button aria-label="Move to Trash" title="Move to Trash" className="k-btn !h-7 !px-2" onClick={() => void trash(sel)}>
                    <Trash2 className="size-3.5" />
                  </button>
                </div>
              </div>
              <div className="min-h-0 flex-1 overflow-auto p-3 select-text">
                {sel.isDir ? (
                  <div className="text-[12px] text-faint">Open it to see what's inside, or rename or trash it above.</div>
                ) : !preview ? (
                  <div className="text-[11.5px] text-faint">Loading preview…</div>
                ) : preview.text === null ? (
                  <div className="text-[11.5px] text-faint">{preview.reason}</div>
                ) : /\.md$/i.test(sel.name) ? (
                  <div className="[&_h1]:text-[18px]">
                    <Markdown source={preview.text} />
                  </div>
                ) : (
                  <pre
                    className={`${/\.txt$/i.test(sel.name) ? "font-sans text-[13px]" : "font-mono text-[11px]"} leading-[1.55] whitespace-pre-wrap text-ink/85`}
                  >
                    {preview.text.slice(0, 40_000)}
                  </pre>
                )}
              </div>
            </aside>
          )}
        </div>
        <footer className="flex h-7 shrink-0 items-center justify-between border-t border-white/[0.06] px-3 text-[11px] text-faint tabular-nums">
          <span>
            {visible.length} {visible.length === 1 ? "item" : "items"}
          </span>
          <span className="[@media(pointer:coarse)]:hidden">Enter open · Backspace up · F2 rename · Del to Trash</span>
        </footer>
      </section>
    </div>
  );
}
