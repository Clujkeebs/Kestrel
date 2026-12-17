/**
 * What the setup plan promised that the build hasn't made yet (review 164: "Your setup is
 * ready" with 1 of 4 widgets and no routine built). Reads the last numbered plan in the
 * assistant's replies and counts the widgets and routines built after it.
 */
export type PlanMessage = {
  role: string;
  content?: string;
  tools?: { name: string; status: string }[];
};

export function planGap(messages: PlanMessage[]): { widgets: number; routines: number } {
  let at = -1;
  let plan: string[] = [];
  messages.forEach((m, i) => {
    if (m.role !== "assistant") return;
    const lines = (m.content ?? "").split("\n").filter((l) => /^\s*\d+[.)]\s+\S/.test(l));
    if (lines.length >= 2) {
      at = i;
      plan = lines;
    }
  });
  if (at < 0) return { widgets: 0, routines: 0 };
  const wantWidgets = plan.filter((l) => /\bwidgets?\b/i.test(l)).length;
  const wantRoutines = plan.filter((l) => /\broutines?\b/i.test(l)).length;
  // Built anywhere in this setup: a plan re-shown after the first builds still counts them.
  const done = (name: string) =>
    messages.reduce((n, m) => n + (m.tools ?? []).filter((t) => t.name === name && t.status === "done").length, 0);
  return {
    widgets: Math.max(0, wantWidgets - done("create_widget")),
    routines: Math.max(0, wantRoutines - done("schedule_routine")),
  };
}

/** What one line of the plan builds, by the tool that builds it. */
const KINDS: [RegExp, string][] = [
  // "Remember your ship days — Mon, Wed, Fri (saved so the routine can …)" is a memory step, not
  // a second routine (live check: it sat in "still to do" after the routine was built).
  [/^remember\b/i, "remember"],
  [/\b(connect|sign in|log in|link (?:your|my)|zapier|gmail|google calendar|outlook|slack|notion)\b/i, "connect_service"],
  [/\bwidgets?\b/i, "create_widget"],
  [/\broutines?\b|\bevery (?:day|morning|week|monday|friday)\b/i, "schedule_routine"],
  [/\bapps?\b|\btracker\b/i, "create_app"],
  [/\b(?:space|realm)s?\b/i, "create_realm"],
  [/\b(?:specialist|assistant|agent|teammate|team)\b/i, "create_agent"],
  [/\b(?:look|theme|colou?rs?|wallpaper|appearance)\b/i, "set_appearance"],
];

export interface SetupProgress {
  /** Plan steps Kestrel can tell apart (each made by one kind of build step). */
  total: number;
  done: number;
  /** The plan's own words for the steps not built yet, in plan order. */
  left: string[];
  /** A service waiting on their sign-in ("Zapier"), and the page to do it on. */
  signIn: { name: string; url: string } | null;
}

/** A plan line without its number or markdown. */
function stepText(line: string): string {
  return line
    .replace(/^\s*\d+[.)]\s+/, "")
    .replace(/\*\*|__|`/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

/** What builds a plan line, read from its name first ("Card Inventory app — …"), then the whole
 * line: "TCG space — holds the app and routine" is the space step, not a second app (live
 * check: "5 of 6 done" with everything built, the app step left unchecked). */
function kindOf(line: string): string | undefined {
  const name = stepText(line).split(/\s[\u2014\u2013-]\s|:/)[0] ?? "";
  return (KINDS.find(([re]) => re.test(name)) ?? KINDS.find(([re]) => re.test(line)))?.[1];
}

/** One step's identity: what builds it and the name before its description. */
function stepKey(kind: string, text: string): string {
  // One sign-in covers every line about that service (live check: "eBay/Whatnot order import
  // via Zapier" and "eBay/Whatnot import via Zapier" were two steps waiting on one sign-in).
  // One look per setup: "Look — Dark look, green accent" and "Look — Dark palette, green accent"
  // are the same step (live check: "8 of 12 done" with the look applied).
  if (kind === "set_appearance") return kind;
  const service = kind === "connect_service" ? /\b(zapier|notion|stripe|todoist|github|linear|atlassian|hubspot)\b/i.exec(text) : null;
  if (service) return `${kind}:${service[1]!.toLowerCase()}`;
  // "Routine — Ship-day reminder (…)" and "Routine – Ship-day reminder: …" are one step: the
  // name is what follows a bare label (live check: the routine was built yet still "to do").
  // "Create Card Inventory app" and "Card Inventory app", "Schedule ship-day routine" and
  // "Ship-day routine": the verb and the hyphen don't make a second step.
  const parts = text
    .replace(/^(?:create|build|make|add|schedule|set up|set|apply)\s+/i, "")
    .replace(/(\w)-(\w)/g, "$1 $2")
    .split(/\s*[:\u2014\u2013(]\s*|\s+-\s+/)
    .map((x) => x.trim().toLowerCase())
    .filter(Boolean);
  const label = /^(?:connectors?|routines?|widgets?|apps?|appearance|look|theme|spaces?|realms?|specialists?|agents?|rules?)$/;
  const name = parts[0] && label.test(parts[0]) && parts[1] ? parts[1] : (parts[0] ?? text.toLowerCase());
  // "Card Inventory — tracker" and "Card Inventory app: Tracker with fields" are one app (live
  // check: "4 of 6 done" with the one app built, its second wording left unchecked).
  const bare = name.replace(/\s+(?:app|tracker|widget|routine|space|realm|specialist|agent)$/, "").trim() || name;
  return `${kind}:${bare}`;
}

/** "mcp.zapier.com" → "Zapier". */
export function serviceName(host: string): string {
  const parts = host.replace(/^www\./, "").split(".");
  const core = parts.length >= 2 ? parts[parts.length - 2]! : parts[0]!;
  return core.charAt(0).toUpperCase() + core.slice(1);
}

const SIGN_IN_URL = /https:\/\/[^\s<>()\]]+/g;

/** The newest sign-in page an assistant reply sent them to, if they haven't connected it since. */
function pendingSignIn(messages: PlanMessage[]): SetupProgress["signIn"] {
  for (let i = messages.length - 1; i >= 0; i--) {
    const m = messages[i]!;
    if (m.role !== "assistant") continue;
    const urls = [...(m.content ?? "").matchAll(SIGN_IN_URL)].map((x) => x[0].replace(/[.,;:!?'"]+$/, ""));
    for (const raw of urls.reverse()) {
      let u: URL;
      try {
        u = new URL(raw);
      } catch {
        continue;
      }
      const signIn = /authori[sz]e|oauth/i.test(u.pathname) || (u.searchParams.has("client_id") && u.searchParams.has("redirect_uri"));
      if (!signIn) continue;
      // Connected since (a later connect step finished): nothing waits on them.
      const connected = messages.slice(i + 1).some((n) => (n.tools ?? []).some((t) => t.name === "connect_service" && t.status === "done"));
      return connected ? null : { name: serviceName(u.hostname), url: raw };
    }
  }
  return null;
}

/**
 * How far the setup plan got, step by step (review: "Kestrel stopped partway through the plan"
 * read as a failure). Each numbered plan line is matched to the build step that makes it; lines
 * that name nothing buildable are left out of the count rather than guessed at.
 */
export function setupProgress(messages: PlanMessage[]): SetupProgress {
  let plan: string[] = [];
  messages.forEach((m) => {
    if (m.role !== "assistant") return;
    const lines = (m.content ?? "").split("\n").filter((l) => /^\s*\d+[.)]\s+\S/.test(l));
    if (lines.length >= 2) plan = lines;
  });
  const signIn = pendingSignIn(messages);
  const built = new Map<string, number>();
  for (const m of messages) for (const t of m.tools ?? []) if (t.status === "done") built.set(t.name, (built.get(t.name) ?? 0) + 1);
  const refused = new Set<string>();
  for (const m of messages) for (const t of m.tools ?? []) if (t.status === "error") refused.add(t.name);
  let total = 0;
  let done = 0;
  const left: string[] = [];
  const seen = new Set<string>();
  const ready = new Set<string>();
  for (const line of plan) {
    const kind = kindOf(line);
    // Only when a step of that kind really ran: a plan can say "Dark look — already set"
    // while the screen is still orange (live check).
    if (kind && (built.get(kind) ?? 0) > 0 && /\balready (?:applied|set|done|built|in place)\b/i.test(line))
      ready.add(stepKey(kind, stepText(line)));
  }
  for (const line of plan) {
    const kind = kindOf(line);
    if (!kind) continue;
    // "Appearance — keep current look" asks for nothing to be built (review 176: it sat in
    // "still to do" for good).
    if (kind === "set_appearance" && /\b(keep|stays?|unchanged|no change|as it is)\b/i.test(line)) continue;
    const text = stepText(line);
    const key = stepKey(kind, text);
    // "Appearance: dark theme — already applied" needs nothing built, and neither does the
    // same step repeated elsewhere in the plan.
    if (ready.has(key)) continue;
    // A space Kestrel refused to make (a name they never gave) can't be built by "Build the
    // rest" either (live check: "4 of 5 done" for good, the made-up space left unchecked).
    if (kind === "create_realm" && !built.get(kind) && refused.has(kind)) continue;
    // "Optional: connect Zapier later" isn't part of this setup (live check: it sat in
    // "still to do" next to everything that was built).
    // Also "Zapier connector — optional; …" and "Zapier (optional)" (live check: "2 of 3 done"
    // with everything but the optional sign-in built).
    if (/^optional\b|^[^\u2014:(]*(?:[\u2014:-]\s*|\(\s*)optional\b/i.test(text) || /\b(later|skip for now)\b/i.test(text)) continue;
    // A plan that names a step twice ("Appearance: dark theme" in the plan and again in the
    // recap) is one step, not two (live check: "4 of 10 done" with everything built).
    if (seen.has(key)) continue;
    seen.add(key);
    total++;
    const n = built.get(kind) ?? 0;
    // A sign-in still waiting means its connect step isn't done, whatever else ran.
    const waiting = kind === "connect_service" && signIn !== null;
    if (n > 0 && !waiting) {
      built.set(kind, n - 1);
      done++;
    } else {
      // Still to do, so not "already applied" (live check: "Appearance: Dark mode … — already
      // applied" next to an empty circle, the screen still orange).
      left.push(
        text.replace(/[ \t]*(?:[,;:\u2014\u2013-][ \t]*)?\(?\b(?:is )?already (?:set|applied|done|built|in place)\b\)?/gi, "").trim(),
      );
    }
  }
  return { total, done, left, signIn };
}

/**
 * The steps the setup checklist shows: what it built, not what it only looked at (live check:
 * "Read Card Inventory" ticked between "Build app" and "Build desktop widget" as if it were made).
 */
export function builtSteps<T extends { name: string; risk?: string; status: string }>(tools: T[] | undefined): T[] | undefined {
  // A proposed rule is a card they keep, though it changes nothing until they turn it on.
  // A look-up that failed before anything existed (live check: a red "Read Card Inventory" above
  // the plan) isn't a setup step either.
  return tools?.filter((t) => !(t.risk === "read" && t.status !== "running" && !t.name.startsWith("propose_")));
}

/** Every plan step matched to something built. The rough widget/routine count (planGap) can't
 * overrule a full step-by-step match: a plan that names one widget twice counts two (live check:
 * "4 of 4 done", then the busy note and "Build the rest"). */
export function setupFinished(progress: SetupProgress): boolean {
  return progress.total > 0 && progress.done === progress.total;
}

/** Every step left is a connection to one of their own accounts ("eBay/Whatnot connectors
 *  (via Zapier)"), so Kestrel can't build it alone: the card must not say "build the rest now". */
export function waitsOnAccount(left: string[]): boolean {
  return left.length > 0 && left.every((l) => /\b(connect(?:or|ors|ion|ions)?|zapier|sign[- ]?in|log[- ]?in)\b/i.test(l));
}
