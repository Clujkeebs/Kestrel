/**
 * Minimal, safe Markdown -> React renderer for Kestrel Docs.
 * No HTML passthrough and no dangerouslySetInnerHTML: every node is a React
 * element, so pasted content can never inject script into the shell.
 */
import { Fragment, type ReactNode } from "react";

type Block =
  | { t: "h"; level: 1 | 2 | 3 | 4; text: string }
  | { t: "p"; text: string }
  | { t: "quote"; text: string }
  | { t: "code"; lang: string; text: string }
  | { t: "hr" }
  | { t: "ul"; items: { text: string; checked?: boolean }[] }
  | { t: "ol"; items: string[]; start: number }
  | { t: "table"; head: string[]; rows: string[][] };

const cells = (row: string) =>
  row
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((c) => c.trim());
const isDivider = (row: string) => /^\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)*\|?\s*$/.test(row.trim());

function parseBlocks(src: string): Block[] {
  // A table squeezed onto one line ("| a | b | |---|---| | 1 | 2 |") gets its rows back.
  const unsqueezed = src.replace(
    /^(\|[^\n]*\|)\s+(\|\s*:?-{3,}[^\n]*)$/gm,
    (_, a: string, b: string) => `${a}\n${b.replace(/\|\s+\|/g, "|\n|")}`,
  );
  const lines = unsqueezed.replace(/\r\n?/g, "\n").split("\n");
  const out: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i]!;
    if (!line.trim()) {
      i++;
      continue;
    }
    const fence = line.match(/^```\s*([\w-]*)/);
    if (fence) {
      const body: string[] = [];
      i++;
      while (i < lines.length && !/^```/.test(lines[i]!)) body.push(lines[i++]!);
      i++;
      out.push({ t: "code", lang: fence[1] ?? "", text: body.join("\n") });
      continue;
    }
    // A table: a header row, a --- divider row, then rows.
    if (/^\s*\|/.test(line) && i + 1 < lines.length && isDivider(lines[i + 1]!)) {
      const head = cells(line);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && /^\s*\|/.test(lines[i]!)) rows.push(cells(lines[i++]!));
      out.push({ t: "table", head, rows });
      continue;
    }
    const h = line.match(/^(#{1,4})\s+(.*)$/);
    if (h) {
      out.push({ t: "h", level: h[1]!.length as 1 | 2 | 3 | 4, text: h[2]! });
      i++;
      continue;
    }
    if (/^(-{3,}|\*{3,}|_{3,})\s*$/.test(line)) {
      out.push({ t: "hr" });
      i++;
      continue;
    }
    if (/^>\s?/.test(line)) {
      const body: string[] = [];
      while (i < lines.length && /^>\s?/.test(lines[i]!)) body.push(lines[i++]!.replace(/^>\s?/, ""));
      out.push({ t: "quote", text: body.join(" ") });
      continue;
    }
    if (/^\s*[-*+]\s+/.test(line)) {
      const items: { text: string; checked?: boolean }[] = [];
      while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i]!)) {
        const raw = lines[i++]!.replace(/^\s*[-*+]\s+/, "");
        const task = raw.match(/^\[( |x|X)\]\s+(.*)$/);
        items.push(task ? { text: task[2]!, checked: task[1] !== " " } : { text: raw });
      }
      out.push({ t: "ul", items });
      continue;
    }
    if (/^\s*\d+[.)]\s+/.test(line)) {
      const items: string[] = [];
      // Keep the writer's numbering: "1." … blank line … "2." is one list, not two lists of "1".
      const start = Number(/^\s*(\d+)/.exec(line)?.[1] ?? 1);
      while (i < lines.length && /^\s*\d+[.)]\s+/.test(lines[i]!)) items.push(lines[i++]!.replace(/^\s*\d+[.)]\s+/, ""));
      // Items spaced with blank lines (often all written "1.") continue the list above.
      const prev = out[out.length - 1];
      if (prev?.t === "ol") prev.items.push(...items);
      else out.push({ t: "ol", items, start });
      continue;
    }
    const body: string[] = [];
    while (i < lines.length && lines[i]!.trim() && !/^(#{1,4}\s|```|>\s?|\s*[-*+]\s+|\s*\d+[.)]\s+|(-{3,}|\*{3,})\s*$)/.test(lines[i]!)) {
      body.push(lines[i++]!);
    }
    // Short lines written one under another ("Maya — $120 owed" / "Ethan — paid") stay on
    // their own lines; a sentence wrapped across lines still reads as one paragraph.
    const listy = body.length > 1 && body.every((l) => l.trim().length <= 90 && !/[,;]$/.test(l.trim()));
    out.push({ t: "p", text: body.join(listy ? "\n" : " ") });
  }
  return out;
}

const INLINE_SRC =
  /(`[^`]+`)|(\*\*[^*]+\*\*)|(~~[^~]+~~)|(\*[^*\s][^*]*\*|(?<![A-Za-z0-9])_[^_\s][^_]*_(?![A-Za-z0-9]))|(\[[^\]]+\]\([^)\s]+\))|(<kbd>[^<]+<\/kbd>)|(https:\/\/[^\s<>()\]]+[^\s<>()\].,;:!?'"])/g;

const safeUrl = (t: string): URL | null => {
  try {
    return new URL(t);
  } catch {
    return null;
  }
};
const hostOf = (u: URL) => u.hostname.replace(/^www\./, "");
/** An OAuth sign-in page: "/authorize", "/oauth/…", or a query that asks for a client's consent. */
const isSignIn = (u: URL) =>
  /authori[sz]e|oauth|\/login\b|\/signin\b/i.test(u.pathname) || (u.searchParams.has("client_id") && u.searchParams.has("redirect_uri"));
/** "example.com/a/b" for a link's text: the site and a short path, never the query string. */
export function shortUrl(t: string): string {
  const u = safeUrl(t);
  if (!u) return t.length > 40 ? t.slice(0, 39) + "…" : t;
  const path = u.pathname.length > 1 ? (u.pathname.length > 28 ? u.pathname.slice(0, 27) + "…" : u.pathname) : "";
  return hostOf(u) + path;
}

function SignInButton({ href, host }: { href: string; host: string }) {
  return (
    <a
      href={href}
      target="_blank"
      rel="noreferrer noopener"
      title={`Opens ${host} to sign in`}
      data-testid="sign-in-link"
      className="mx-[2px] inline-flex max-w-full items-center rounded-[8px] bg-accent px-2.5 py-0.5 align-baseline text-[12.5px] font-medium whitespace-nowrap text-accent-ink no-underline hover:brightness-110"
    >
      <span className="truncate">Sign in at {host}</span>
    </a>
  );
}

function inline(text: string, keyBase: string): ReactNode[] {
  // A bold that was opened and never closed ("**$237.60 on supplies") shows no stray asterisks.
  if ((text.match(/\*\*/g)?.length ?? 0) % 2 === 1) text = text.replace(/\*\*/g, "");
  const nodes: ReactNode[] = [];
  let last = 0;
  let m: RegExpExecArray | null;
  let n = 0;
  // Fresh regex per call: inline() recurses, and a shared /g regex would
  // have its lastIndex reset by the inner call (infinite loop).
  const re = new RegExp(INLINE_SRC.source, "g");
  while ((m = re.exec(text))) {
    if (m.index > last) nodes.push(text.slice(last, m.index));
    const tok = m[0];
    const key = `${keyBase}-${n++}`;
    if (m[1]) {
      nodes.push(
        <code key={key} className="rounded-[5px] bg-white/[0.06] px-[5px] py-[1px] font-mono text-[0.88em] text-ink">
          {tok.slice(1, -1)}
        </code>,
      );
    } else if (m[2]) {
      nodes.push(
        <strong key={key} className="font-semibold text-ink">
          {inline(tok.slice(2, -2), key)}
        </strong>,
      );
    } else if (m[3]) {
      nodes.push(
        <del key={key} className="text-faint">
          {inline(tok.slice(2, -2), key)}
        </del>,
      );
    } else if (m[4]) {
      nodes.push(<em key={key}>{inline(tok.slice(1, -1), key)}</em>);
    } else if (m[5]) {
      const lm = tok.match(/^\[([^\]]+)\]\(([^)\s]+)\)$/)!;
      const href = /^(https?:|mailto:)/i.test(lm[2]!) ? lm[2]! : undefined;
      // A sign-in link is one button, whatever its label says; a label that is itself an
      // address reads as the site's name, never as a wall of query string.
      const u = href ? safeUrl(href) : null;
      const label = /^https?:\/\//i.test(lm[1]!.trim()) ? shortUrl(lm[1]!.trim()) : lm[1]!;
      nodes.push(
        u && isSignIn(u) ? (
          <SignInButton key={key} href={href!} host={hostOf(u)} />
        ) : (
          <a
            key={key}
            href={href}
            target="_blank"
            rel="noreferrer noopener"
            title={href}
            className="text-accent underline decoration-accent/40 underline-offset-2 [overflow-wrap:anywhere] hover:decoration-accent"
          >
            {label}
          </a>
        ),
      );
    } else if (m[7]) {
      // A bare address. Sign-in pages (OAuth "authorize") read as a button, others as a short link.
      const u = safeUrl(tok);
      nodes.push(
        u && isSignIn(u) ? (
          <SignInButton key={key} href={tok} host={hostOf(u)} />
        ) : (
          <a
            key={key}
            href={tok}
            target="_blank"
            rel="noreferrer noopener"
            title={tok}
            className="text-accent underline decoration-accent/40 underline-offset-2 [overflow-wrap:anywhere] hover:decoration-accent"
          >
            {shortUrl(tok)}
          </a>
        ),
      );
    } else if (m[6]) {
      nodes.push(
        <kbd key={key} className="k-kbd mx-[1px]">
          {tok.slice(5, -6)}
        </kbd>,
      );
    }
    last = m.index + tok.length;
  }
  if (last < text.length) nodes.push(text.slice(last));
  return nodes;
}

export function Markdown({ source }: { source: string }) {
  const blocks = parseBlocks(source);
  return (
    <div className="text-[13.5px] leading-[1.7] [overflow-wrap:break-word] text-ink/85">
      {blocks.map((b, i) => {
        const k = `b${i}`;
        switch (b.t) {
          case "h": {
            const cls = {
              1: "mt-1 mb-4 text-[26px] font-semibold tracking-[-0.025em] leading-tight text-ink",
              2: "mt-7 mb-2.5 text-[17px] font-semibold tracking-[-0.015em] text-ink",
              3: "mt-5 mb-2 text-[14px] font-semibold text-ink",
              4: "mt-4 mb-1.5 k-label !text-mute",
            }[b.level];
            const Tag = `h${b.level}` as "h1";
            return (
              <Tag key={k} className={cls}>
                {inline(b.text, k)}
              </Tag>
            );
          }
          case "p": {
            // A short line that introduces what follows ("Overdue:", "**Today**") is a
            // heading, not body text.
            const t = b.text.trim();
            const lead = t.length <= 60 && !t.includes("\n") && (/:$/.test(t) || /^\*\*[^*]+\*\*:?$/.test(t));
            return lead ? (
              <p key={k} className="mt-4 mb-1 text-[13.5px] font-semibold text-ink first:mt-0">
                {inline(t.replace(/^\*\*|\*\*(?=:?$)/g, ""), k)}
              </p>
            ) : (
              <p key={k} className="my-3">
                {b.text.split("\n").map((line, j) => (
                  <Fragment key={j}>
                    {j > 0 && <br />}
                    {inline(line, `${k}-${j}`)}
                  </Fragment>
                ))}
              </p>
            );
          }
          case "quote":
            return (
              <blockquote key={k} className="my-4 border-l-2 border-accent/70 pl-4 text-mute italic">
                {inline(b.text, k)}
              </blockquote>
            );
          case "code":
            return (
              <pre
                key={k}
                className="my-4 overflow-x-auto rounded-[10px] bg-black/40 p-3.5 font-mono text-[12px] leading-[1.6] text-ink/90 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]"
              >
                {b.lang && <div className="k-label mb-2">{b.lang}</div>}
                <code>{b.text}</code>
              </pre>
            );
          case "table":
            return (
              <div key={k} className="my-3 overflow-x-auto">
                <table className="w-full border-collapse text-[12.5px]">
                  <thead>
                    <tr>
                      {b.head.map((h, j) => (
                        <th key={j} className="border-b border-white/[0.1] px-2 py-1.5 text-left font-semibold text-ink">
                          {inline(h, `${k}-h${j}`)}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {b.rows.map((r, ri) => (
                      <tr key={ri} className="border-b border-white/[0.05]">
                        {r.map((c, j) => (
                          <td key={j} className="px-2 py-1.5 text-ink/85 tabular-nums">
                            {inline(c, `${k}-${ri}-${j}`)}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );
          case "hr":
            return <hr key={k} className="my-6 border-0 k-hairline" />;
          case "ul":
            return (
              <ul key={k} className="my-3 space-y-1.5 pl-1">
                {b.items.map((it, j) => (
                  <li key={j} className="flex gap-2.5">
                    {it.checked === undefined ? (
                      <span className="mt-[0.72em] size-[5px] shrink-0 rounded-full bg-accent/80" />
                    ) : (
                      <span
                        className={`mt-[0.32em] grid size-[14px] shrink-0 place-items-center rounded-[4px] text-[10px] ${
                          it.checked ? "bg-accent text-accent-ink" : "shadow-[inset_0_0_0_1.5px_rgb(var(--k-hi)/0.2)]"
                        }`}
                      >
                        {it.checked ? "✓" : ""}
                      </span>
                    )}
                    <span className={it.checked ? "text-faint line-through" : undefined}>{inline(it.text, `${k}-${j}`)}</span>
                  </li>
                ))}
              </ul>
            );
          case "ol":
            return (
              <ol key={k} className="my-3 space-y-1.5 pl-1">
                {b.items.map((it, j) => (
                  <li key={j} className="flex gap-2.5">
                    <span className="w-4 shrink-0 text-right font-mono text-[11.5px] leading-[2] text-faint tabular-nums">
                      {b.start + j}
                    </span>
                    <span>{inline(it, `${k}-${j}`)}</span>
                  </li>
                ))}
              </ol>
            );
          default:
            return <Fragment key={k} />;
        }
      })}
    </div>
  );
}

/** Chat prose with the app's field keys in plain words ("list_price" → "list price") and
 *  "(id bc5c348a)" dropped: the person sees labels, never what's behind them (review 115).
 *  Code blocks, file names and paths are left as they are. */
export function plainKeys(text: string): string {
  // Code blocks, link targets and web addresses are left exactly as written: an OAuth link's
  // "redirect_uri" turned into "redirect uri" broke the address in two, and the rest of it
  // leaked onto the screen as one long line (setup chat, Zapier sign-in).
  return text
    .split(/(```[\s\S]*?```|\]\([^)\s]*\)|https?:\/\/[^\s<>()\]]+)/)
    .map((part, i) =>
      i % 2 === 1
        ? part
        : part
            .replace(/\s*\((?:entry )?id:? [0-9a-f]{6,12}\)/gi, "")
            .replace(/`([a-z]+(?:_[a-z0-9]+)+)`/g, (_, k: string) => k.replace(/_/g, " "))
            .replace(/(^|[^\w/.\\-])([a-z]+(?:_[a-z0-9]+)+)(?![\w/\\-]|\.\w)/g, (_, pre: string, k: string) => pre + k.replace(/_/g, " ")),
    )
    .join("");
}
