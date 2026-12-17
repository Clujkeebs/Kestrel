import { forwardRef, useImperativeHandle, useLayoutEffect, useRef } from "react";
import { mdToRich, richToMd } from "../lib/richdoc";

export type RichCommand = "h1" | "h2" | "list" | "check" | "bold";

export interface RichEditorApi {
  run: (cmd: RichCommand) => void;
  focusEnd: () => void;
}

/** The line the caret is in: the nearest paragraph or heading around it. */
function blockAt(root: HTMLElement): HTMLElement | null {
  let n: Node | null = window.getSelection()?.anchorNode ?? null;
  while (n && n !== root) {
    if (n instanceof HTMLElement && /^(P|DIV|H[1-6])$/.test(n.tagName)) return n;
    n = n.parentNode;
  }
  return null;
}

/** Browsers sometimes nest a new list inside the line it was made from: lift it out. */
function liftLists(root: HTMLElement) {
  root.querySelectorAll(":scope > :is(p, div) > :is(ul, ol)").forEach((list) => {
    const line = list.parentElement!;
    const after = document.createElement(line.tagName);
    while (list.nextSibling) after.appendChild(list.nextSibling);
    line.after(list);
    if (after.childNodes.length) list.after(after);
    if (!line.textContent && !line.querySelector("br, img")) line.remove();
  });
}

function caretToStart(el: Node) {
  const r = document.createRange();
  r.setStart(el, 0);
  r.collapse(true);
  const s = window.getSelection();
  s?.removeAllRanges();
  s?.addRange(r);
}

/** The list item the caret is in, if any. */
function itemAt(root: HTMLElement): HTMLLIElement | null {
  const sel = window.getSelection();
  let n: Node | null = sel?.anchorNode ?? null;
  // A caret placed "between" nodes points at its container: look at the node it's before.
  const before = n?.childNodes[sel?.anchorOffset ?? 0];
  if (before) n = before instanceof HTMLElement ? (before.querySelector("li") ?? before) : before;
  while (n && n !== root) {
    if (n instanceof HTMLLIElement) return n;
    n = n.parentNode;
  }
  return null;
}

/** Turn the list around the caret into a checklist (or back into bullets). */
function toggleChecklist(root: HTMLElement) {
  let li = itemAt(root);
  let fresh = false;
  if (!li || li.parentElement?.tagName !== "UL") {
    document.execCommand("insertUnorderedList");
    li = itemAt(root);
    fresh = true;
  }
  let ul = li?.parentElement;
  if (!li || !ul) return;
  if (fresh && ul.children.length > 1) {
    // The browser joined the new line onto a bullet list next to it: a checklist typed
    // under bullets is its own list, so split it out (and any bullets after it).
    const own = document.createElement("ul");
    const rest = document.createElement("ul");
    let n = li.nextElementSibling;
    while (n) {
      const next = n.nextElementSibling;
      rest.appendChild(n);
      n = next;
    }
    ul.after(own);
    own.appendChild(li);
    if (rest.children.length) own.after(rest);
    if (!ul.children.length) ul.remove();
    caretToStart(li.firstChild ?? li);
    ul = own;
  }
  if (ul.hasAttribute("data-checklist")) {
    ul.removeAttribute("data-checklist");
    ul.querySelectorAll(":scope > li").forEach((x) => x.removeAttribute("data-check"));
  } else {
    ul.setAttribute("data-checklist", "");
    ul.querySelectorAll(":scope > li").forEach((x) => x.setAttribute("data-check", x.getAttribute("data-check") === "1" ? "1" : "0"));
  }
}

/**
 * Docs' editor: you see headings, bold and lists as they'll look while you type, and the doc
 * is still saved as Markdown. Typing "# ", "## ", "- ", "1. " or "[] " at the start of a line
 * turns it into that block, like most writing apps.
 */
export const RichEditor = forwardRef<RichEditorApi, { docId: string; body: string; onChange: (md: string) => void; focusOnOpen?: boolean }>(
  function RichEditor({ docId, body, onChange, focusOnOpen }, ref) {
    const root = useRef<HTMLDivElement>(null);
    // What this editor last saved: a body that differs came from elsewhere (an agent, sync).
    const emitted = useRef<string | null>(null);
    const shownFor = useRef<string | null>(null);

    // Before paint, not after: a new doc's first keystroke landed and was then wiped when its
    // (empty) body was written in a frame later ("- pack box" lost its "-").
    useLayoutEffect(() => {
      const el = root.current;
      if (!el) return;
      if (shownFor.current === docId && body === emitted.current) return;
      shownFor.current = docId;
      emitted.current = body;
      el.innerHTML = mdToRich(body);
      if (focusOnOpen) el.focus();
    }, [docId, body]);

    const emit = () => {
      const el = root.current;
      if (!el) return;
      const md = richToMd(el);
      if (md === emitted.current) return;
      emitted.current = md;
      onChange(md);
    };

    // "# " → heading, "- " → bullets, "1. " → numbers, "[] " → checklist, at a line's start.
    const shortcuts = () => {
      const el = root.current;
      if (!el) return;
      let block = blockAt(el);
      const loose = window.getSelection()?.anchorNode;
      if (!block && loose?.nodeType === Node.TEXT_NODE && loose.parentNode === el) {
        // Text typed straight into the editor (no line around it yet): give it one.
        const p = document.createElement("p");
        el.insertBefore(p, loose);
        p.appendChild(loose);
        const r = document.createRange();
        r.setStart(loose, loose.textContent?.length ?? 0);
        window.getSelection()?.removeAllRanges();
        window.getSelection()?.addRange(r);
        block = p;
      }
      // "[] " at the start of a bullet: that item becomes a checklist item, in a list of its own.
      const li = itemAt(el);
      const ul = li?.parentElement;
      if (li && ul?.tagName === "UL" && !ul.hasAttribute("data-checklist")) {
        const head = li.firstChild;
        const ht = head?.nodeType === Node.TEXT_NODE ? (head.textContent ?? "").replace(/\u00a0/g, " ") : "";
        const hm = /^\[ ?\] /.exec(ht);
        if (head && hm) {
          head.textContent = ht.slice(hm[0].length);
          if (!li.textContent) li.innerHTML = "<br>";
          const own = document.createElement("ul");
          own.setAttribute("data-checklist", "");
          const rest = document.createElement("ul");
          let n = li.nextElementSibling;
          while (n) {
            const next = n.nextElementSibling;
            rest.appendChild(n);
            n = next;
          }
          ul.after(own);
          own.appendChild(li);
          li.setAttribute("data-check", "0");
          if (rest.children.length) own.after(rest);
          if (!ul.children.length) ul.remove();
          caretToStart(li.firstChild ?? li);
          return;
        }
      }
      if (!block || !/^(P|DIV)$/.test(block.tagName)) return;
      const first = block.firstChild;
      if (!first || first.nodeType !== Node.TEXT_NODE) return;
      const t = (first.textContent ?? "").replace(/ /g, " ");
      const m = /^(#{1,3} |[-*] |1[.)] |\[ ?\] )/.exec(t);
      if (!m) return;
      first.textContent = t.slice(m[1]!.length);
      if (!block.textContent) block.innerHTML = "<br>";
      caretToStart(block.firstChild ?? block);
      const k = m[1]!.trim();
      if (k.startsWith("#")) document.execCommand("formatBlock", false, `h${k.length}`);
      else if (k === "-" || k === "*") document.execCommand("insertUnorderedList");
      else if (/^1/.test(k)) document.execCommand("insertOrderedList");
      else toggleChecklist(el);
    };

    useImperativeHandle(ref, () => ({
      run(cmd) {
        const el = root.current;
        if (!el) return;
        el.focus();
        if (cmd === "bold") document.execCommand("bold");
        else if (cmd === "list") document.execCommand("insertUnorderedList");
        else if (cmd === "check") toggleChecklist(el);
        else {
          const want = cmd === "h1" ? "H1" : "H2";
          document.execCommand("formatBlock", false, blockAt(el)?.tagName === want ? "p" : want.toLowerCase());
        }
        emit();
      },
      focusEnd() {
        const el = root.current;
        if (!el) return;
        el.focus();
        // Inside the last line, so what they type joins it rather than landing loose.
        const last = el.lastElementChild;
        const r = document.createRange();
        if (last && last.childNodes.length === 1 && last.firstChild?.nodeName === "BR") r.setStart(last, 0);
        else r.selectNodeContents(last?.matches("ul, ol") ? (last.lastElementChild ?? last) : (last ?? el));
        r.collapse(false);
        const s = window.getSelection();
        s?.removeAllRanges();
        s?.addRange(r);
      },
    }));

    return (
      <div
        ref={root}
        role="textbox"
        aria-multiline="true"
        aria-label="Document"
        contentEditable
        suppressContentEditableWarning
        spellCheck
        className="k-rich min-h-0 flex-1 overflow-y-auto py-6 outline-none select-text"
        onInput={() => {
          shortcuts();
          if (root.current) liftLists(root.current);
          emit();
        }}
        onPaste={(e) => {
          // Plain text only: formatting from other apps would bring their fonts and colors.
          e.preventDefault();
          document.execCommand("insertText", false, e.clipboardData.getData("text/plain"));
        }}
        onClick={(e) => {
          // A check box is the space left of a checklist item's text.
          const li = (e.target as HTMLElement).closest("li[data-check]");
          if (!li) return;
          const box = li.getBoundingClientRect();
          if (e.clientX > box.left + 22) return;
          li.setAttribute("data-check", li.getAttribute("data-check") === "1" ? "0" : "1");
          emit();
        }}
        onKeyDown={(e) => {
          // Enter after a checked item starts an unchecked one.
          if (e.key === "Enter")
            requestAnimationFrame(() => {
              const el = root.current;
              const li = el && itemAt(el);
              if (li?.hasAttribute("data-check") && !li.textContent) li.setAttribute("data-check", "0");
            });
        }}
      />
    );
  },
);
