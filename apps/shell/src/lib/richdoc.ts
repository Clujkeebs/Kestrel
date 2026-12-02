/**
 * Docs' rich editor works on HTML but saves Markdown. This file is the bridge for the
 * subset the editor shows styled: headings (1–3), paragraphs, bulleted / numbered / check
 * lists, bold, italic, inline code and links. A doc with anything else (tables, code blocks,
 * quotes, rules) stays in the plain editor so nothing is ever lost in translation.
 */

const UNSUPPORTED = /^\s*(```|~~~|>|\||-{3,}\s*$|\*{3,}\s*$|#{4,}\s)/m;

/** True when every line of the doc survives a trip through the rich editor. */
export function richSupported(md: string): boolean {
  // Key caps (<kbd>⌘K</kbd>) are the one bit of HTML it shows and keeps.
  return !UNSUPPORTED.test(md) && !/<[a-z/][^>]*>/i.test(md.replace(/<kbd>[^<]+<\/kbd>/g, ""));
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** Bold, italic, code and links inside one line, already HTML-escaped. */
function inlineHtml(text: string): string {
  // Code first, so its contents aren't read as formatting.
  const parts = text.split(/(`[^`]+`)/g);
  return parts
    .map((p) => {
      if (/^`[^`]+`$/.test(p)) return `<code>${esc(p.slice(1, -1))}</code>`;
      return esc(p)
        .replace(/&lt;kbd&gt;([^&]+?)&lt;\/kbd&gt;/g, "<kbd>$1</kbd>")
        .replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, (_m, t: string, u: string) => `<a href="${u}">${t}</a>`)
        .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
        .replace(/(^|[^*])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>")
        .replace(/(^|[\s(])_([^_\s][^_]*)_(?=[\s).,!?;:]|$)/g, "$1<em>$2</em>");
    })
    .join("");
}

type Item = { kind: "ul" | "ol" | "check"; text: string; checked?: boolean };

/** Markdown → the editor's HTML. */
export function mdToRich(md: string): string {
  const lines = md.replace(/\r\n?/g, "\n").split("\n");
  const out: string[] = [];
  let para: string[] = [];
  let list: { tag: "ul" | "ol"; check: boolean; items: Item[] } | null = null;
  const flushPara = () => {
    if (para.length) out.push(`<p>${para.map(inlineHtml).join("<br>")}</p>`);
    para = [];
  };
  const flushList = () => {
    if (!list) return;
    const lis = list.items
      .map((it) =>
        it.kind === "check"
          ? `<li data-check="${it.checked ? "1" : "0"}">${inlineHtml(it.text) || "<br>"}</li>`
          : `<li>${inlineHtml(it.text) || "<br>"}</li>`,
      )
      .join("");
    out.push(list.check ? `<ul data-checklist="">${lis}</ul>` : `<${list.tag}>${lis}</${list.tag}>`);
    list = null;
  };
  for (const raw of lines) {
    const line = raw.replace(/\s+$/, "");
    const h = /^(#{1,3})\s+(.*)$/.exec(line);
    const check = /^\s*[-*]\s+\[([ xX])\]\s?(.*)$/.exec(line);
    const ul = !check && /^\s*[-*]\s+(.*)$/.exec(line);
    const ol = /^\s*\d+[.)]\s+(.*)$/.exec(line);
    if (!line.trim()) {
      flushPara();
      flushList();
    } else if (h) {
      flushPara();
      flushList();
      out.push(`<h${h[1]!.length}>${inlineHtml(h[2]!)}</h${h[1]!.length}>`);
    } else if (check || ul || ol) {
      flushPara();
      const tag = ol ? "ol" : "ul";
      const isCheck = !!check;
      if (list && (list.tag !== tag || list.check !== isCheck)) flushList();
      list ??= { tag, check: isCheck, items: [] };
      if (check) list.items.push({ kind: "check", text: check[2]!, checked: check[1] !== " " });
      else list.items.push({ kind: tag, text: (ol ? ol[1] : (ul as RegExpExecArray)[1])! });
    } else {
      flushList();
      para.push(line);
    }
  }
  flushPara();
  flushList();
  return out.join("") || "<p><br></p>";
}

/** The Markdown for an element's inline content (bold, links, line breaks…). */
function inlineMd(node: Node): string {
  let s = "";
  node.childNodes.forEach((c) => {
    if (c.nodeType === Node.TEXT_NODE) {
      s += (c.textContent ?? "").replace(/ /g, " ");
      return;
    }
    if (!(c instanceof HTMLElement)) return;
    const inner = inlineMd(c);
    switch (c.tagName) {
      case "BR":
        s += "\n";
        break;
      case "STRONG":
      case "B":
        s += inner.trim() ? `**${inner}**` : inner;
        break;
      case "EM":
      case "I":
        s += inner.trim() ? `*${inner}*` : inner;
        break;
      case "KBD":
        s += inner ? `<kbd>${inner}</kbd>` : "";
        break;
      case "CODE":
        s += inner ? `\`${inner}\`` : "";
        break;
      case "A": {
        const href = c.getAttribute("href") ?? "";
        s += /^https?:\/\//.test(href) ? `[${inner}](${href})` : inner;
        break;
      }
      default:
        s += inner;
    }
  });
  return s;
}

/** The editor's HTML → Markdown (what gets saved). */
export function richToMd(root: HTMLElement): string {
  const blocks: string[] = [];
  const text = (el: Node) => inlineMd(el).replace(/\n+$/, "");
  const walk = (parent: Node) =>
    parent.childNodes.forEach((n) => {
      if (n.nodeType === Node.TEXT_NODE) {
        const t = (n.textContent ?? "").trim();
        if (t) blocks.push(t);
        return;
      }
      if (!(n instanceof HTMLElement)) return;
      const tag = n.tagName;
      if (/^H[1-6]$/.test(tag)) {
        const level = Math.min(3, Number(tag[1]));
        const t = text(n).replace(/\n/g, " ").trim();
        if (t) blocks.push(`${"#".repeat(level)} ${t}`);
      } else if (tag === "UL" || tag === "OL") {
        const check = n.hasAttribute("data-checklist");
        const items: string[] = [];
        let i = 0;
        n.querySelectorAll(":scope > li").forEach((li) => {
          i += 1;
          const t = text(li).replace(/\n/g, " ").trim();
          if (check) items.push(`- [${li.getAttribute("data-check") === "1" ? "x" : " "}] ${t}`.trimEnd());
          else if (tag === "OL") items.push(`${i}. ${t}`.trimEnd());
          else items.push(`- ${t}`.trimEnd());
        });
        if (items.length) blocks.push(items.join("\n"));
      } else if ((tag === "DIV" || tag === "P") && n.querySelector(":scope > :is(ul, ol, h1, h2, h3, h4, h5, h6, p, div)")) {
        // Browsers wrap a list made inside a line in that line's DIV: read its blocks one by one.
        walk(n);
      } else {
        // P, DIV (what Enter makes after a heading) and anything else: a paragraph.
        const t = text(n).trim();
        if (t) blocks.push(t);
      }
    });
  walk(root);
  return blocks.join("\n\n");
}
