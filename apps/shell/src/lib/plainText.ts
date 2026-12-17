/** A one-line preview of an agent's markdown report: no table bars, headings, bullets or stars. */
export function plainText(md: string): string {
  return md
    .split("\n")
    .filter((l) => !/^\s*\|?\s*:?-{2,}/.test(l)) // table divider rows
    .map((l) =>
      l
        .replace(/^\s*#{1,6}\s+/, "")
        .replace(/^\s*[-*+]\s+/, "")
        .replace(/^\s*\|\s*|\s*\|\s*$/g, "")
        .replace(/\s*\|\s*/g, " · ")
        .replace(/\*\*|__|`/g, ""),
    )
    .filter((l) => l.trim())
    .join(" ")
    .replace(/\s+/g, " ")
    .trim();
}

/** Kestrel's own history note ("[Done in this reply: …]") that a model sometimes copies into its answer. */
/** Notes about its own bookkeeping ("Save that as the lasting fact before I ask anything else",
 * "It's saved. I'm waiting on your answer") aren't for them. */
export function isMetaNote(sentence: string): boolean {
  const s = sentence.trim();
  if (/^(it's|it is|that's) saved\.?$/i.test(s)) return true;
  if (/\b(i'm|i am) (still )?waiting (on|for) your (answer|reply)\b/i.test(s)) return true;
  if (/\bbefore i ask anything else\b/i.test(s)) return true;
  // "Let me check what apps you already have before I propose the setup."
  if (/^(let me|i'll|i will|first,? i'll) (check|look at|see) what\b.*\b(already|have|exists?)\b/i.test(s)) return true;
  return /^(save|saving|saved|i've saved|i saved|noted|noting)\b/i.test(s) && /\b(lasting fact|to memory|in memory|as a fact)\b/i.test(s);
}

/** The reply without Kestrel's italic "reply was cut off" note, for where the setup card already
 *  says the build stopped and what's left (it said so twice, once in italics, once on the card). */
export function withoutCutNote(text: string): string {
  return text.replace(/\n*_The model's reply was cut off\.[^\n]*_\s*$/, "");
}

export function withoutDoneNote(text: string): string {
  const cleaned = text.replace(/\n*\[Done in this reply:[^\]\n]*\]?\s*$/gm, "");
  // A paragraph said again word for word (a summary written twice) shows once.
  const seen = new Set<string>();
  // A question asked again later in the same reply (often after a tool call) shows once.
  const asked = new Set<string>();
  const once = (line: string) => {
    const parts = line.split(/(?<=[.!?]) /);
    const kept = parts.filter((s) => {
      if (isMetaNote(s)) return false;
      if (!s.trimEnd().endsWith("?")) return true;
      const q = s
        .toLowerCase()
        .replace(/[^\p{L}\p{N} ]/gu, "")
        .split(/\s+/)
        .filter(Boolean)
        .join(" ");
      if (q.length < 15) return true;
      if (asked.has(q)) return false;
      asked.add(q);
      return true;
    });
    return kept.length === 0 && line.trim() ? null : kept.join(" ");
  };
  return (
    cleaned
      .split("\n\n")
      .filter((p) => {
        const key = p.split(/\s+/).join(" ").trim().toLowerCase();
        if (key.length >= 40 && seen.has(key)) return false;
        seen.add(key);
        return true;
      })
      .map((p) =>
        p
          .split("\n")
          .map(once)
          .filter((l): l is string => l !== null)
          .join("\n"),
      )
      // A bold mark left open ("**$285") would show its stars: drop the stray one.
      .map((p) => ((p.match(/\*\*/g)?.length ?? 0) % 2 === 1 ? p.replace(/\*\*(?![\s\S]*\*\*)/, "") : p))
      .filter((p) => p.trim())
      .join("\n\n")
      .trimEnd()
  );
}

/** A plain name for a color code: "059669" → "green". */
function colorName(hex: string): string {
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255) as [number, number, number];
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max - min < 0.08) return l > 0.8 ? "white" : l < 0.2 ? "black" : "gray";
  const d = max - min;
  const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  const deg = h * 60;
  const names: [number, string][] = [
    [15, "red"],
    [40, "orange"],
    [65, "yellow"],
    [165, "green"],
    [195, "teal"],
    [255, "blue"],
    [290, "purple"],
    [335, "pink"],
    [360, "red"],
  ];
  return names.find(([end]) => deg < end)![1];
}

/** "a green accent (#008000)" → "a green accent": a color code in brackets says nothing
 * to someone setting up (live check), so the setup screen leaves it out. */
export function withoutColorCodes(text: string): string {
  return (
    text
      // A code standing in for the color's name: "#059669 accent" becomes "green accent", not
      // "accent" (live check: "Forest look, accent").
      .replace(/`?#([0-9a-f]{6})`?(?=[ \t]+(?:accent|wallpaper|color|colour)\b)/gi, (_, hex: string) => colorName(hex))
      .replace(/[ \t]*\((?:#[0-9a-f]{3}|#[0-9a-f]{6}|#[0-9a-f]{8})\)/gi, "")
      // A bare one too: "green accent #008000" (live check).
      // In code marks too: "accent `#008000`" (live check).
      .replace(/[ \t]*`#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3})`/gi, "")
      .replace(/[ \t]+#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3})\b/gi, "")
      .replace(/[ \t]+\)/g, ")")
      // "green accent (`#008000`)" leaves "()" (live check).
      .replace(/[ \t]*\(\s*\)/g, "")
  );
}

/** A plan written twice in one reply, each ending "Build it?" (live check), shows once: the
 * intro, the last plan, one "Build it?". */
/** The plan written out twice before one "Build it?", with a line about itself between (live
 *  check: a 5-step list, "After I build these, I'll end with Build it? — just confirm…", then
 *  4 of the same steps again): the heading and the last list stay. */
function samePlanTwice(text: string): string {
  const starts = [...text.matchAll(/^[ \t]*1[.)][ \t]/gm)].map((m) => m.index ?? 0);
  if (starts.length < 2) return text;
  const firstAt = starts[0]!;
  const lastAt = starts[starts.length - 1]!;
  const tail = text.slice(lastAt);
  if (!/^[ \t]*\**Build it\?\**[ \t]*$/m.test(tail)) return text;
  const names = (block: string) =>
    new Set([...block.matchAll(/^[ \t]*\d+[.)][ \t]+\**([^*:\n]{3,40})/gm)].map((m) => (m[1] ?? "").trim().toLowerCase()));
  const a = names(text.slice(firstAt, lastAt));
  const b = names(tail);
  const shared = [...b].filter((n) => a.has(n)).length;
  if (b.size < 2 || shared < Math.ceil(b.size / 2)) return text;
  return `${text.slice(0, firstAt).trimEnd()}\n\n${tail.trimStart()}`;
}

export function lastPlanOnly(text: string): string {
  const parts = text.split(/^[ \t]*\**Build it\?\**[ \t]*$/m);
  if (parts.length < 3) return samePlanTwice(text);
  const first = parts[0] ?? "";
  const list = first.search(/^[ \t]*\d+[.)][ \t]/m);
  const intro = list > 0 ? first.slice(0, list) : "";
  const after = (parts[parts.length - 1] ?? "").trim();
  const last = (parts[parts.length - 2] ?? "").trim();
  return `${intro.trimEnd()}${intro.trim() ? "\n\n" : ""}${last}\n\nBuild it?${after ? `\n\n${after}` : ""}`;
}

/** The setup screen's plan text: no color codes, and no "already set" on a step, since
 * nothing is built until they press Build it (live check: "green accent, already set"). */
/** A finished summary followed by a second, shorter recap of the same build (live check:
 *  "All set." with the list, then "Here's your setup:" with it again): the recap goes. */
function withoutSecondRecap(text: string): string {
  const head = /\n+[ \t]*\**here'?s your setup:?\**[ \t]*\n+((?:[ \t]*(?:\d+[.)]|[-*\u2022])[^\n]*(?:\n|$))+)/i.exec(text);
  if (!head) return text;
  const before = text.slice(0, head.index);
  if (!/\b(?:all set|all built|all done|setup complete|build complete|here'?s what(?:'s| i| is| was) (?:built|set up))\b/i.test(before))
    return text;
  return before + (text.slice(head.index + head[0].length).trim() ? "\n\n" + text.slice(head.index + head[0].length).trimStart() : "");
}

const DONE_RECAP = /\b(?:all set|all built|all done|setup complete|build complete|here'?s what(?:'s| i| is| was) (?:built|set up))\b/i;

/** "What else from the plan would you like built next?" after a recap of everything built: an
 * idle question that also kept the setup from counting as finished (live check). Dropped. */
/**
 * Its closing "You can ask: …" list, and anything in quotes, are things they could say, not a
 * question to them (live check: "Who owes me?" as the last bullet kept the ready card away).
 */
export function withoutAskSuggestions(text: string): string {
  return text
    .replace(/^[^\n]*\b(?:you can (?:also )?ask|things to ask(?: for)?(?: next)?|ask (?:me )?(?:for )?next)\b[\s\S]*$/im, "")
    .replace(/["\u201c][^"\u201d\n]*["\u201d]/g, "")
    .trimEnd();
}

export function withoutIdleAsk(text: string): string {
  const m =
    /\n+[ \t]*\**(?:what else(?: from the plan)? (?:would you like|do you want|should i)(?: me)?(?: to)? (?:build|built|add|set up|make)(?: next)?|anything else(?: you'd like| to build)?(?: next)?)\??\**[ \t]*$/i.exec(
      text.trimEnd(),
    );
  if (!m || !DONE_RECAP.test(text.slice(0, m.index))) return text;
  return text.trimEnd().slice(0, m.index);
}

const squash = (s: string) => s.toLowerCase().replace(/[^a-z0-9]/g, "");

/** "The To ship widget isn't built yet" when that widget's build step finished (live check: a
 * checked "Build desktop widget To Ship" step above a sentence saying it wasn't built). The
 * sentence goes; one about a widget that really failed stays. */
export function withoutFalseNotBuilt(text: string, tools: { name: string; summary: string; status: string }[] = []): string {
  const built = tools.filter((t) => t.status === "done" && /^create_(widget|app)$/.test(t.name)).map((t) => squash(t.summary));
  if (!built.length) return text;
  return text
    .replace(
      /(^|(?<=[.!?]) +)[^.!?\n]*?\b(?:the )?([A-Z][\w' -]{1,40}?) (widget|app) (?:isn't|is not|wasn't|was not|hasn't been|has not been|couldn't be|could not be) (?:built|saved|made)\b[^.!?\n]*[.!?]?/g,
      (whole, _lead: string, name: string, kind: string) => {
        const key = squash(name.replace(/^the\s+/i, ""));
        const kindKey = kind === "widget" ? "widget" : "app";
        return built.some((b) => b.includes(kindKey) && key.length > 2 && b.includes(key)) ? "" : whole;
      },
    )
    .replace(
      // A list line (live check: "Card Inventory app — Not yet built (the totals keep being refused…)").
      /^[ \t]*(?:[-*\u2022][ \t]+)?\**(?:the )?([A-Z][\w' -]{1,40}?) (widget|app)\**[ \t]*[\u2014\u2013:-][ \t]*\**not (?:yet )?(?:built|saved|made)\b[^\n]*(?:\n|$)/gim,
      (whole, name: string, kind: string) => {
        const key = squash(name.replace(/^the\s+/i, ""));
        return built.some((b) => b.includes(kind.toLowerCase()) && key.length > 2 && b.includes(key)) ? "" : whole;
      },
    );
}

export function planForDisplay(text: string): string {
  return asYou(
    askList(withoutColorCodes(withoutIdleAsk(withoutSecondRecap(lastPlanOnly(text)))))
      // A lead-in left hanging over the plan (live check: "First, I'll set your dark look with a
      // green accent:" right above "Here's your setup plan:").
      .replace(/^(?:First|Now|Next|Then),? I'?ll [^\n]*:[ \t]*\n+(?=[ \t]*\**(?:here'?s )?your setup plan)/gim, "\n")
      // A whole paragraph in quote marks reads as someone else talking (live check:
      // "\"You can ask: Who owes me? … in the app).\""): drop the marks.
      .replace(/^["\u201c]([^"\u201c\u201d\n]{20,})["\u201d]$/gm, "$1")
      // A heading said twice in a row (live check: "Your setup plan:" over "Your setup plan:").
      .replace(/^([^\n]{3,80})\n+(?=\1$)/gm, "")
      // …but "works with what's already set up" is a sentence, not a status (live check: "works
      // with what's — no new connections needed").
      .replace(
        /(?<!\b(?:what's|what is|you've|you have)[ \t]*)[ \t]*(?:[,;:\u2014\u2013-][ \t]*)?\(?\b(?:is )?already (?:set|applied|done|built|in place)\b\)?/gi,
        "",
      )
      // Words from inside Kestrel, not theirs (live check: "Realm — Card Seller", "profit (compute)",
      // "9:00 AM (desktop)"): the app calls a realm a space.
      .replace(/\bRealms\b/g, "Spaces")
      .replace(/\bRealm\b/g, "Space")
      .replace(/\brealms\b/g, "spaces")
      .replace(/\brealm\b/g, "space")
      // "profit (compute: price minus cost)": the sum stays, the word from inside goes.
      .replace(/\((?:compute|computed):\s*/gi, "(")
      .replace(/[ \t]*\((?:compute|computed|desktop|kestrel font|applied|set|done|built)\)/gi, "")
      // Setting names, not theirs (live check: "green accent, kestrel font, chat drawer").
      .replace(/,[ \t]*(?:kestrel|geist|system) font\b/gi, "")
      .replace(/,?[ \t]*(?:and )?chat (?:drawer|side panel|window)\b/gi, "")
      // Two headings in a row (live check: "Here's your setup plan:" then "Your setup:"): one.
      .replace(
        /^([ \t]*\**here'?s your (?:setup|plan)[^\n]*:\**[ \t]*)\n+[ \t]*\**(?:your |the )?(?:setup|plan)(?: plan)?:?\**[ \t]*(?=\n)/gim,
        "$1",
      )
      // "Here's your setup plan for X:" then "Here's your complete setup plan for X:" (live check): the second.
      .replace(/^[ \t]*\**here'?s your [^\n]*(?:setup|plan)[^\n]*:\**[ \t]*\n+(?=[ \t]*\**here'?s your [^\n]*(?:setup|plan)[^\n]*:)/gim, "")
      // A step it was about to take, left above the finished summary (live check: "Now create the
      // ship-day widget:" right before "All built."): a line ending in ":" with no list under it.
      .replace(
        // Also "Now creating the Card Inventory app:" twice in a row with nothing under either,
        // and "Now offer to connect Stripe or import orders from an export:" above "Build it?".
        /^[ \t]*\**(?:now|next),? (?:(?:i'?ll |let me )?(?:creat|build|add|mak|set(?:ting)? up|schedul|offer|ask|suggest|connect|import)\w*\b|(?:for )?(?:the|a|an|your) )[^\n]*:\**[ \t]*(?:\n+(?!\n)|(?![\s\S]))(?![ \t]*(?:[-*\u2022]|\d+[.)])[ \t])/gim,
        "",
      )
      // A recap of the recap (live check: "**In their words:** \"On your Home: …\"").
      .replace(/^[ \t]*\**in (?:their|your) (?:own )?words:?\**:?[^\n]*\n?/gim, "")
      // A sign-in link on its own line (live check: "**Zapier sign-in**: [Sign in at mcp.zapier.com](…)"):
      // the step and the card under the reply already have the Sign in button.
      .replace(
        /^[ \t]*(?:[-*][ \t]+)?\**[^\n*:.!?]{0,40}\b(?:sign[- ]?in|log[- ]?in|connect)\b[^\n*:.!?]{0,20}\**:?\**[ \t]*(?:\[[^\]\n]*\]\(https?:\/\/[^)\s]+\)|<?https?:\/\/\S+?>?)[ \t]*\??(?:\.{3}|\u2026)?[ \t]*(?:\([^()\n]*\))?[ \t.]*(?:\n|$)?/gim,
        "",
      )
      // A list item run onto the end of the line before it (live check: "(count from the app). - **Dark look**").
      .replace(/([.)]) - (\*\*)/g, "$1\n- $2")
      // A widget's reading left after the summary (live check: "To ship — $0.00" as the last line).
      .replace(/\n+[ \t]*[\w"' ]{1,40} [\u2014\u2013-] \$\d[\d,]*(?:\.\d\d)?[ \t]*$/, ""),
  );
}

/**
 * The "things to ask for next" list, said once and in their words (live check: "Three things to ask
 * for next:" then "You can ask:", then "To add a card…", "To change a card's status…").
 */
export function askList(text: string): string {
  return text
    .replace(/^([^\n]*\bask(?: for)? next\b[^\n]*:\**[ \t]*)\n+[ \t]*\**you can ask:?\**[ \t]*(?=\n)/gim, "$1")
    .replace(
      /^([^\n]*\b(?:ask(?: for)? next|you can ask)\b[^\n]*:\**[ \t]*\n)((?:[ \t]*\n|[ \t]*(?:[-*]|\d+[.)])[ \t]+[^\n]*\n?)+)/gim,
      (_m, head: string, items: string) =>
        head +
        items.replace(/^([ \t]*(?:[-*]|\d+[.)])[ \t]+["\u201c]?)To ([a-z])/gm, (_i, lead: string, c: string) => lead + c.toUpperCase()),
    );
}

/** It talks to the owner, not about them: the setup guide's summary also shows in the side chat. */
export function asYou(text: string): string {
  return (
    text
      // An aside about them, copied from its notes: "?… (they sign in; after signing in they
      // choose which apps' actions Kestrel may use …)" after the Sign in link (live check).
      .replace(/[ \t]*\??(?:\.{3}|\u2026)?[ \t]*\((?:they|she|he) (?:sign|log|choose|connect|pick|tap)[^()\n]*\)/gi, "")
      // Why its own step was turned back, in an aside (live check: "(kept being refused — it adds
      // up price, not paid; need a paid money field first)").
      .replace(/[ \t]*\([^()\n]*\b(?:refused|rejected)\b[^()\n]*\)/gi, "")
      // The prompt's own words echoed back: "Here's your setup plan, one short item per line:".
      .replace(/,?[ \t]+one short item per line(?=:)/gi, "")
      // ...and "Plan (one short list, specific to you):" (live check).
      .replace(/[ \t]*\((?:one )?short (?:numbered )?list(?:,[^)\n]*)?\)(?=\**:)/gi, "")
      // "1. 2. **Inventory app**" (live check): one number per item.
      .replace(/^([ \t]*)\d+[.)][ \t]+(\d+[.)][ \t]+)/gm, "$1$2")
      // Two items run together: "…in the next 7 days). 4. **Ship-day routine** — …" (live check).
      .replace(/([.)!?])[ \t]+(\d+[.)][ \t]+\*\*)/g, "$1\n$2")
      // Tool arguments read out: 'Routine name: "Ship day", schedule: "days:mon,wed,fri:10:00".'
      .replace(/[ \t]*(?:Routine name: "[^"\n]*",?[ \t]*)?\bschedule: "[a-z]+:[^"\n]*"\.?/gi, "")
      // Code words in a note to them (live check: "the To ship widget (the TSX code had
      // import/render issues)"): what didn't get built is enough.
      .replace(/[ \t]*\([^()\n]*\b(?:TSX|JSX|syntax error|code (?:had|has|won't|wouldn't|failed|errors?))\b[^()\n]*\)/g, "")
      // "Set up your TCG Shipper space. Here's the plan:" (live check): a space name they never
      // gave, and one Kestrel won't build. A space they asked for is its own plan line.
      .replace(/^([ \t]*\**)Set up your [^\n.*]{1,40} space[.:!]?[ \t]*(?=Here's the plan)/gim, "$1")
      // It talks to them, not about them (live check: "now on their Home", "They can ask next").
      .replace(/\b(on|to) their (Home|Today|desktop)\b/g, "$1 your $2")
      // "On their screen now: …" and "What to ask for next: …" (live check, setup summary).
      .replace(/\b([Oo])n their screen\b/g, "$1n your screen")
      .replace(/^([ \t]*\**)What to ask for next(\**:)/gim, "$1What you can ask for next$2")
      .replace(
        /\b([Tt])hey can (ask|say|add|try|open|finish|sign|choose|connect|import|change|undo|start)\b/g,
        (_m, t: string, v: string) => `${t === "T" ? "Y" : "y"}ou can ${v}`,
      )
      // "if they take payments", "when they're ready" (live check).
      .replace(/\b(if|when|once|whenever) they(?:'re| are) (ready|done|set)\b/gi, "$1 you're $2")
      // "Price a card they're listing" (live check): their own stock, so "you're".
      .replace(/\b((?:cards?|items?|products?|things?) )they're (listing|selling|shipping|pricing)\b/gi, "$1you're $2")
      // "after signing in they'll turn on eBay actions" (live check): the owner.
      .replace(
        /\b([Tt])hey'll (turn on|finish|connect|sign in|add|see|choose)\b/g,
        (_m, t: string, v: string) => `${t === "T" ? "Y" : "y"}ou'll ${v}`,
      )
      // "prompts them to review", "reminds them to ship": the owner.
      .replace(/\b(prompts|reminds|asks|tells|pings|nudges) them to\b/g, "$1 you to")
      // Only verbs that mean the owner, not their buyers ("when they pay" stays).
      .replace(/\b(if|when|once|whenever) they (want|need|take|connect|decide|prefer|choose|like)\b/gi, "$1 you $2")
      // "after they sign in, connect eBay", "waits until they sign in" (live check, side chat).
      .replace(/\b(after|until|once|before|when) they (sign in|connect|log in)\b/gi, "$1 you $2")
      // "After signing in, at mcp.zapier.com they choose which actions to switch on" (live check).
      .replace(/\bthey (choose|pick|switch on|turn on|tap|come back|decide)\b/g, "you $1")
      // "Each card they enter", "as they list cards" (live check, setup summary).
      .replace(/\b(cards?|entries|items?|orders?|as) they (enter|add|list|sell|ship|log)\b/gi, "$1 you $2")
      // "they tap it to connect eBay", "anything else they want to change" (live check).
      .replace(/\bthey (tap|click|press) (it|the|this)\b/gi, "you $1 $2")
      .replace(/\b(anything|something|whatever)( else)? they (want|need|'d like)\b/gi, "$1$2 you $3")
      // "the code keeps being rejected" (live check): what that means for them.
      .replace(/\bthe code keeps (?:being|getting) rejected\b/gi, "it keeps failing Kestrel's checks")
      // "ready for them to start adding cards" (live check, side chat).
      .replace(/\bfor them to (start|add|use|try|open)\b/g, "for you to $1")
      // Setting names (side chat too: "Dark look with green accent — palette obsidian, accent #008000").
      // ...and after a dash (live check: "Dark look with green accent — palette dark, accent (live)").
      .replace(/[ \t]*[\u2014\u2013][ \t]*(?:palette \w+[^\n.;]*|\w+ palette(?:,[ \t]*accent)?[ \t]*(?=\n|$))/gim, "")
      // Setting names in brackets (live check: "dark look with green accent (palette dark, accent)").
      .replace(/[ \t]*\((?:\w+ )?(?:palette|accent|density|font|radius)\b[^)\n]*\)/gi, "")
      // "Appearance: Dark forest palette with green accent" (live check): a setting word, so "look".
      .replace(/\b(\w+) palette\b/gi, "$1 look")
      // ...but "dark look, forest palette" then reads "dark look, forest look" (live check): one look.
      .replace(/\b(\w+ look),[ \t]*\w+ look\b/gi, "$1")
      // ...and "Dark look with forest palette" reads "Dark look with forest look" (live check): one.
      .replace(/\b(\w+) look with (?:an? )?(\w+) look\b/gi, "$1 $2 look")
      // "Here's what's on your Home:" then "On your Home:" (live check): one heading.
      .replace(/^([ \t]*\**[^\n]*what'?s on your (Home|Today|desktop)[^\n]*:\**[ \t]*\n+)[ \t]*\**On your \2:?\**:?[ \t]*\n+/gim, "$1")
      // A bare "Ask: anything else for your setup?" (live check) reads as an order: just the question.
      .replace(/^([ \t]*)\**Ask\**:\**[ \t]+(\w)/gm, (_m, sp: string, c: string) => sp + c.toUpperCase())
  );
}

/** The "(A file about me in Context: …)" note is for Kestrel; the file chip already shows it. */
export function withoutContextNote(text: string): string {
  return text.replace(/\s*\((?:A file|Files) about me in Context: [^()\n]*\)\s*$/, "");
}
