/**
 * The app kit: polished building blocks for apps Kestrel builds, so an app is a few lines
 * of assembly instead of hand-styled markup — fewer tokens, fewer mistakes, one look.
 * Everything here works at any width (an iPad, a phone, a resized window).
 */
import { useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";
import { useAppStorage, useRealm } from "./sdk";

const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(" ");

// ── Formatting ───────────────────────────────────────────────────────────────
export function money(n: unknown, currency = "USD"): string {
  // An app total arrives already written out ("$4,950.00"): read it, not "—" (review 161).
  const v =
    typeof n === "number"
      ? n
      : typeof n === "string" && /^\s*-?\$?\s*-?[\d,]+(\.\d+)?\s*$/.test(n)
        ? Number(n.replace(/[$,\s]/g, ""))
        : Number(n);
  if (!Number.isFinite(v)) return "—";
  try {
    return new Intl.NumberFormat(undefined, { style: "currency", currency }).format(v);
  } catch {
    return `$${v.toFixed(2)}`;
  }
}

/** "Deposit ($)" next to "$1,000.00" says the unit twice: the row shows "Deposit". */
/** "Allergy &amp; diet notes" → "Allergy & diet notes". */
export function unescapeText(t: string): string {
  return String(t ?? "")
    .replace(/&nbsp;/g, " ")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#(\d+);/g, (_, n) => String.fromCharCode(Number(n)))
    .replace(/&amp;/g, "&");
}

export function rowLabel(f: { label: string; type?: string }): string {
  return f.type === "money" ? f.label.replace(/\s*\((\$|usd|eur|gbp|€|£)\)\s*$/i, "") : f.label;
}

export function shortDate(d?: unknown): string {
  // shortDate() with nothing: today (review 151's title read "This week · —").
  // eslint-disable-next-line prefer-rest-params
  if (arguments.length === 0) return shortDate(today());
  // 0 or an empty date read as a number is "no date", not Jan 1, 1970 (review 104).
  if (d === null || d === undefined || d === "" || (typeof d === "number" && d <= 0)) return "—";
  const date = typeof d === "number" ? new Date(d) : new Date(String(d).length === 10 ? `${d}T12:00:00` : String(d));
  if (Number.isNaN(date.getTime())) return String(d);
  const year = date.getFullYear() !== new Date().getFullYear() ? "numeric" : undefined;
  return date.toLocaleDateString(undefined, { month: "short", day: "numeric", year });
}

export function today(): string {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}
const isoToday = today;
/** `today()` under a name the list's own `today` doesn't hide. */
const todayLocal = today;

/** Midnight of a date given as 2026-12-07, "Dec 7", "12/7/2026" or a timestamp; null if it isn't one. */
function dayOf(d: unknown): Date | null {
  if (d === null || d === undefined || d === "") return null;
  let date: Date;
  if (typeof d === "number") date = new Date(d);
  else {
    const t = String(d).trim();
    date = /^\d{4}-\d{2}-\d{2}$/.test(t) ? new Date(`${t}T12:00:00`) : new Date(t);
    // "Dec 7" parses to 2001 in most browsers: give it this year (next year if long past).
    if (!Number.isNaN(date.getTime()) && !/\d{4}/.test(t)) {
      const now = new Date();
      date.setFullYear(now.getFullYear());
      if (date.getTime() < now.getTime() - 180 * 86400000) date.setFullYear(now.getFullYear() + 1);
    }
  }
  if (Number.isNaN(date.getTime())) return null;
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

/** Whole days from today to d: 0 today, 1 tomorrow, negative when past, null if d isn't a date. */
export function daysUntil(d: unknown): number | null {
  const day = dayOf(d);
  if (!day) return null;
  const n = new Date();
  const t = new Date(n.getFullYear(), n.getMonth(), n.getDate());
  return Math.round((day.getTime() - t.getTime()) / 86400000);
}

/** d is in this calendar week, Monday to Sunday, including the days before today; on a weekend, through next Sunday too. */
export function inThisWeek(d: unknown): boolean {
  const n = daysUntil(d);
  if (n === null) return false;
  const day = new Date().getDay();
  const sinceMonday = (day + 6) % 7;
  // On a weekend "this week" also means the coming Monday to Sunday (what they'll plan for):
  // on a Sunday, a "sessions this week" box was empty though Monday was full.
  const ahead = day === 0 || day === 6 ? 7 : 0;
  return n >= -sinceMonday && n <= 6 - sinceMonday + ahead;
}

/** A total shown as money: a money field, or a worked-out balance / price / paid field (review 103:
 *  "Owed 460" beside "Taken in $235.00", because the balance was computed as a plain number). */
export function moneyTotal(t: { label: string }, f?: { key: string; label?: string; type?: string; compute?: unknown }): boolean {
  // A sum whose field isn't listed still reads as money when its label says so (review 126:
  // "Owed 0" and "Profit 0" with no dollar sign).
  if (!f)
    return (
      /owed|balance|profit|revenue|taken in|spent|earned|income|cost|paid|\$/i.test(t.label) && !/hour|count|session|mile/i.test(t.label)
    );
  if (f.type === "money") return true;
  if (/hour|qty|quantity|count|session|minute|mile|weight|\bkg\b|\blb/i.test(`${f.key} ${f.label ?? ""} ${t.label}`)) return false;
  return /owed|balance|paid|price|total|deposit|profit|cost|amount|revenue|taken in|spent|\$/i.test(`${f.key} ${f.label ?? ""} ${t.label}`);
}

/** This week's dates as inThisWeek counts them, e.g. "Dec 7–13" or "Nov 30 – Dec 6": never type a week in. */
export function weekRange(): string {
  const now = new Date();
  const day = now.getDay();
  const sinceMonday = (day + 6) % 7;
  const ahead = day === 0 || day === 6 ? 7 : 0;
  const from = new Date(now.getFullYear(), now.getMonth(), now.getDate() - sinceMonday);
  const to = new Date(now.getFullYear(), now.getMonth(), now.getDate() - sinceMonday + 6 + ahead);
  const mon = (d: Date) => d.toLocaleString("en-US", { month: "short" });
  return from.getMonth() === to.getMonth()
    ? `${mon(from)} ${from.getDate()}–${to.getDate()}`
    : `${mon(from)} ${from.getDate()} – ${mon(to)} ${to.getDate()}`;
}

/** Money that came in on the days `keep` picks, from every deposit and payment field on the rows,
 *  each counted on its own day: a deposit on its deposit date, a payment on its paid date, else the
 *  row's date (review 104: "Taken in $66" left out a $75 deposit paid the same week). */
export function moneyIn(rows: unknown, period?: unknown): number {
  if (!Array.isArray(rows)) return 0;
  // moneyIn(rows, "week") or moneyIn(rows) instead of a day test crashed the widget as soon as it
  // had a row (review 134: "t is not a function"): a period word picks its test, nothing counts all.
  const keep: (d: unknown) => boolean =
    typeof period === "function"
      ? (period as (d: unknown) => boolean)
      : typeof period === "string" && /week/i.test(period)
        ? inThisWeek
        : typeof period === "string" && /month/i.test(period)
          ? inThisMonth
          : typeof period === "string" && /today/i.test(period)
            ? (d) => daysUntil(d) === 0
            : typeof period === "string" && monthIndex(period) >= 0
              ? // moneyIn(rows, monthName()) — "December" — counted every month (review 165:
                // "Taken in this month $4,000" with an October deposit in it).
                inMonth(monthIndex(period))
              : () => true;
  const amount = (v: unknown) =>
    typeof v === "number" ? v : typeof v === "string" && /^\s*\$?[\d,.]+\s*$/.test(v) ? Number(v.replace(/[$,]/g, "")) : 0;
  let total = 0;
  for (const row of rows) {
    if (!row || typeof row !== "object") continue;
    const r = row as Record<string, unknown>;
    const before = total;
    countRow(r);
    // A paid tick with no amount-paid field (review 151: "Taken in $0.00" all week while the paid
    // grooms came to $145): a row ticked paid brought in its price.
    if (total === before && rowTickedPaid(r)) {
      const price = Object.keys(r).find(
        (k) =>
          /price|total|charge|fee|amount|rate/i.test(k) &&
          !/paid|deposit|owed|balance|cost|tip|profit|unit|count/i.test(k) &&
          amount(r[k]) > 0,
      );
      if (price && keep(paidDay(r))) total += amount(r[price]);
    }
  }
  return total;

  function countRow(r: Record<string, unknown>) {
    const dateKey = (re: RegExp) => Object.keys(r).find((k) => re.test(k) && !!dayOf(r[k]));
    // "balancePaid" shares its stem with "balanceDueDate": the day it came in is never a due date
    // (review 161: the $1,800 paid Dec 12 was counted on its Nov 5 due date, so never this month).
    const stemDay = (re: RegExp) => {
      const keys = Object.keys(r).filter((k) => re.test(k) && !!dayOf(r[k]) && !/due|deadline|expect|remind/i.test(k));
      return keys.find((k) => /paid|received|collected/i.test(k)) ?? keys[0];
    };
    // A day's sales ("Card sales", "Cash sales") are money in too (review 114: a food truck's
    // "Taken in" stayed 0.00 all week). A total beside its parts is counted once.
    const isSale = (l: string) => /sales|takings|revenue/.test(l) && !/fee|net|after|count|qty|tax|tip|date|cost|profit/.test(l);
    const parts = Object.keys(r).filter((k) => isSale(k.toLowerCase()) && !/total|all/.test(k.toLowerCase()) && amount(r[k]) > 0);
    for (const [k, v] of Object.entries(r)) {
      const l = k.toLowerCase();
      if (isSale(l)) {
        if (/total|all/.test(l) && parts.length > 0) continue;
        const n = amount(v);
        if (n > 0 && keep(paidDay(r))) total += n;
        continue;
      }
      // "Balance paid" is money in; "Balance" or "Balance due" alone is what's still owed.
      if (
        !/deposit|paid|received|collected/.test(l) ||
        /unpaid|date|on$|at$|by$|method|owed|due|count|used|left/.test(l) ||
        (/balance/.test(l) && !/paid|received|collected/.test(l))
      )
        continue;
      const n = amount(v);
      if (!(n > 0)) continue;
      // A deposit ticked not paid (or on an inquiry or quote) hasn't come in (review 168: a
      // made-up $1,000 deposit on the Halls' inquiry, "depositPaid: false", counted as taken in).
      if (/deposit/.test(l) && Object.entries(r).some(([k2, v2]) => /deposit.?paid|paid.?deposit/i.test(k2) && v2 === false)) continue;
      if (
        Object.entries(r).some(
          ([k2, v2]) => /status|stage/i.test(k2) && typeof v2 === "string" && /^\s*(inquiry|enquiry|quote|quoted|lead)\s*$/i.test(v2),
        )
      )
        continue;
      // Each payment on its own day: "balancePaid" on "balancePaidOn", never on the deposit's
      // date (review 154: both paid fields shared one date).
      const stem = l.replace(/paid|amount|received|collected|_/g, "");
      const own =
        (stem.length >= 3 ? stemDay(new RegExp(`${stem}.*(date|on|at|when)|(date|when).*${stem}`, "i")) : undefined) ??
        (/deposit/.test(l)
          ? dateKey(/deposit.*(date|on|paid)|(date|paid).*deposit/i)
          : Object.keys(r).find(
              (k) => /(paid|received).?(on|date|at)|date.?(paid|received)/i.test(k) && !/deposit/i.test(k) && !!dayOf(r[k]),
            ));
      const day = own ? r[own] : /deposit/.test(l) ? paidDay(r) : paidDay(r);
      if (keep(day)) total += n;
    }
  }
}

/** The row says it's paid: a paid tick, or a status or payment choice of "Paid". */
function rowTickedPaid(r: Record<string, unknown>): boolean {
  return Object.entries(r).some(([k, v]) =>
    v === true
      ? /paid/i.test(k) && !/unpaid|deposit|part/i.test(k)
      : typeof v === "string" &&
        /paid|status|payment/i.test(k) &&
        /^(paid|paid in full|fully paid|yes)$/i.test(v.trim()) &&
        !/unpaid/i.test(k),
  );
}

/** Money spent on the days `keep` picks: each cost row's amount on its own date
 *  ("Spent this week" = moneyOut(costs, inThisWeek)). Use it for costs, never moneyIn. */
export function moneyOut(rows: unknown, period?: unknown): number {
  if (!Array.isArray(rows)) return 0;
  const keep: (d: unknown) => boolean =
    typeof period === "function"
      ? (period as (d: unknown) => boolean)
      : typeof period === "string" && /week/i.test(period)
        ? inThisWeek
        : typeof period === "string" && /month/i.test(period)
          ? inThisMonth
          : () => true;
  const amount = (v: unknown) =>
    typeof v === "number" ? v : typeof v === "string" && /^\s*\$?[\d,.]+\s*$/.test(v) ? Number(v.replace(/[$,]/g, "")) : 0;
  let total = 0;
  for (const row of rows) {
    if (!row || typeof row !== "object") continue;
    const r = row as Record<string, unknown>;
    const key =
      Object.keys(r).find(
        (k) => /cost|amount|spent|total|price|paid/i.test(k) && !/count|qty|unit|date|per/i.test(k) && amount(r[k]) > 0,
      ) ?? null;
    if (!key) continue;
    const dk = Object.keys(r).find((k) => /date|^day$|_on$|On$|when/.test(k) && !!dayOf(r[k]));
    if (keep(dk ? r[dk] : r.date)) total += amount(r[key]);
  }
  return total;
}

/** A `where` value that names a period ("this week", "today"), not a value a row holds. */
export function isPeriodWord(v: unknown): boolean {
  if (v && typeof v === "object" && !Array.isArray(v)) return periodText(v) !== "";
  return typeof v === "string" && /^\s*(this (week|month)|today|this_week|this_month|week|month)\s*$/i.test(v);
}

/** `{ inThisMonth: true }` as a `where` value (review 154: "Spent this month" stayed $0.00 with
 *  $472 spent in December): the period it names, as words, or "" when it names none. */
function periodText(v: object): string {
  const on = Object.entries(v as Record<string, unknown>)
    .filter(([, x]) => x === true)
    // `{ $inThisMonth: true }` (review 173: the Expenses "This month" total read $0.00).
    .map(([k]) => k.toLowerCase().replace(/^\$/, ""));
  if (on.some((k) => /^(in)?this_?week$/.test(k))) return "this week";
  if (on.some((k) => /^(in)?this_?month$/.test(k))) return "this month";
  if (on.some((k) => /^(in)?today$/.test(k))) return "today";
  return "";
}

/** The period a total's label or `where` names, as a day test: "This week's taken" counts this
 *  week only, "Earned today" today only. Undefined when it names none (an all-time total). */
export function periodOfTotal(t: { label: string; where?: Record<string, unknown> }): ((d: unknown) => boolean) | undefined {
  const text = `${t.label} ${Object.values(t.where ?? {})
    .filter(isPeriodWord)
    .map((v) => (v && typeof v === "object" ? periodText(v) : String(v)))
    .join(" ")}`.toLowerCase();
  if (/\b(this week|week's|this_week|weekly)\b|^\s*week\b/.test(text)) return inThisWeek;
  if (/\b(this month|month's|this_month|monthly)\b|^\s*month\b/.test(text)) return inThisMonth;
  if (/\btoday('s)?\b/.test(text)) return (d) => daysUntil(d) === 0;
  return undefined;
}

/** This month's name, e.g. "December". */
const MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
/** "December", "Dec" → 11; anything else → -1. */
function monthIndex(word: string): number {
  const w = word.trim().toLowerCase();
  return w.length >= 3 ? MONTHS.findIndex((m) => w.startsWith(m) && /^[a-z]+$/.test(w)) : -1;
}
/** That month, in the latest year it has come round (December in January is last year's). */
function inMonth(month: number): (d: unknown) => boolean {
  return (d) => {
    const day = dayOf(d);
    if (!day) return false;
    const now = new Date();
    const year = month > now.getMonth() ? now.getFullYear() - 1 : now.getFullYear();
    return day.getMonth() === month && day.getFullYear() === year;
  };
}

export function monthName(): string {
  return new Date().toLocaleString("en-US", { month: "long" });
}

/** The day a row's money came in: its paid-on / received date, else its own date. Count money
 *  taken in by this, never by the job's day (a deposit paid last week is last week's money). */
export function paidDay(row: unknown): unknown {
  if (!row || typeof row !== "object") return null;
  const r = row as Record<string, unknown>;
  const key = Object.keys(r).find((k) => {
    const l = k.toLowerCase();
    return /paid.?(on|date|at)|date.?paid|received.?(on|date)|deposit.?(on|date)/.test(l) && !!dayOf(r[k]);
  });
  return key ? r[key] : (r.date ?? null);
}

/** d is in this calendar month. */
export function inThisMonth(d: unknown): boolean {
  const day = dayOf(d);
  const now = new Date();
  return !!day && day.getFullYear() === now.getFullYear() && day.getMonth() === now.getMonth();
}

/** "17:00", "5pm" or "17:00:00" → "5:00 PM"; anything else as it was. */
export function timeText(v: unknown): string {
  const m = minutesOf(
    String(v ?? "")
      .trim()
      .replace(/^(\d{1,2}:\d{2}):\d{2}$/, "$1"),
  );
  return m == null ? String(v ?? "") : clockText(m);
}

/** d falls from today through `days` days ahead ("due this week" = dueWithin(d, 7)). */
export function dueWithin(d: unknown, days: number): boolean {
  const n = daysUntil(d);
  return n !== null && n >= 0 && n <= days;
}

// ── Data ─────────────────────────────────────────────────────────────────────
export type Item<T = Record<string, unknown>> = T & { id: string; createdAt: number };

/** A saved list (kept by Kestrel): add, update and remove items; each gets an id. */
export function useList<T extends Record<string, unknown> = Record<string, unknown>>(key: string) {
  const [items, setItems] = useAppStorage<Item<T>[]>(key, []);
  return {
    items,
    add: (item: T) => {
      const it = { ...item, id: Math.random().toString(36).slice(2, 10), createdAt: Date.now() } as Item<T>;
      setItems((l) => [it, ...l]);
      return it;
    },
    update: (id: string, patch: Partial<T>) => setItems((l) => l.map((x) => (x.id === id ? { ...x, ...patch } : x))),
    remove: (id: string) => setItems((l) => l.filter((x) => x.id !== id)),
    /** Put a removed item back where it was (Undo). */
    restore: (item: Item<T>, at: number) =>
      setItems((l) => (l.some((x) => x.id === item.id) ? l : [...l.slice(0, at), item, ...l.slice(at)])),
    clear: () => setItems([]),
    /** Also reads as `const [items, setItems] = useList(key)` (review 128: an app written that
     *  way crashed with "object is not iterable" on first open). */
    *[Symbol.iterator]() {
      yield items;
      yield setItems;
    },
  };
}

// ── Layout ───────────────────────────────────────────────────────────────────
/** The whole window: a header (title, subtitle, actions) and a scrolling body. */
export function App({
  title,
  subtitle,
  actions,
  children,
}: {
  title?: ReactNode;
  subtitle?: ReactNode;
  actions?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className="flex h-full min-h-0 flex-col text-ink">
      {(title || actions) && (
        <header className="flex shrink-0 flex-wrap items-end gap-3 px-5 pt-4 pb-3 max-sm:px-4">
          <div className="min-w-0 flex-1">
            {title && <h1 className="truncate text-[19px] font-semibold tracking-[-0.01em]">{title}</h1>}
            {subtitle && <p className="mt-0.5 text-[12.5px] text-mute">{subtitle}</p>}
          </div>
          {actions && <div className="flex shrink-0 flex-wrap gap-2">{actions}</div>}
        </header>
      )}
      <main className="min-h-0 flex-1 space-y-4 overflow-auto px-5 pb-5 [overflow-anchor:none] max-sm:px-4">{children}</main>
    </div>
  );
}

export function Section({
  title,
  action,
  children,
  className,
}: {
  title?: ReactNode;
  action?: ReactNode;
  children?: ReactNode;
  className?: string;
}) {
  return (
    <section className={cx("rounded-[14px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)] max-sm:p-3", className)}>
      {(title || action) && (
        <div className="mb-3 flex flex-wrap items-center gap-2">
          {title && <h2 className="flex-1 text-[11px] whitespace-nowrap font-semibold tracking-[0.07em] text-faint uppercase">{title}</h2>}
          {action}
        </div>
      )}
      {children}
    </section>
  );
}

/** Lay children out in a row that wraps (forms, toolbars). */
export function Row({ children, className }: { children?: ReactNode; className?: string }) {
  return <div className={cx("flex flex-wrap items-end gap-2", className)}>{children}</div>;
}

// ── Controls ─────────────────────────────────────────────────────────────────
export function Field({ label, children, className }: { label: ReactNode; children: ReactNode; className?: string }) {
  return (
    <label className={cx("flex min-w-[140px] flex-1 flex-col gap-1", className)}>
      <span className="text-[12px] text-mute">{label}</span>
      {children}
    </label>
  );
}

type InputProps = React.InputHTMLAttributes<HTMLInputElement>;
export function Input({ className, ...p }: InputProps) {
  return <input {...p} className={cx("k-input h-9 w-full min-w-0 [@media(pointer:coarse)]:h-11", className)} />;
}

export function TextArea({ className, ...p }: React.TextareaHTMLAttributes<HTMLTextAreaElement>) {
  return <textarea rows={3} {...p} className={cx("k-input w-full min-w-0 py-2", className)} />;
}

export function Select({
  options,
  value,
  onChange,
  className,
  placeholder,
  label,
}: {
  options: (string | { value: string; label: string })[];
  value: string;
  onChange: (v: string) => void;
  className?: string;
  placeholder?: string;
  label?: string;
}) {
  return (
    <select
      aria-label={label}
      value={value}
      onChange={(e) => onChange(e.target.value)}
      // Not chosen yet reads as not chosen: "Paid by" looked like a picked value (review 89).
      className={cx(
        "k-input h-9 w-full min-w-0 [@media(pointer:coarse)]:h-11",
        value === "" && placeholder !== undefined && "text-faint",
        className,
      )}
    >
      {placeholder !== undefined && <option value="">{placeholder}</option>}
      {options.map((o) => {
        const v = typeof o === "string" ? o : o.value;
        return (
          <option key={v} value={v} className="bg-surface text-ink">
            {plainHyphens(typeof o === "string" ? o : o.label)}
          </option>
        );
      })}
    </select>
  );
}

export function Button({
  variant = "plain",
  className,
  children,
  ...p
}: React.ButtonHTMLAttributes<HTMLButtonElement> & { variant?: "primary" | "plain" | "danger" | "ghost" }) {
  const look = {
    primary: "bg-accent text-accent-ink shadow-none hover:brightness-110",
    plain: "",
    danger: "text-danger",
    ghost: "bg-transparent shadow-none text-mute hover:text-ink",
  }[variant];
  return (
    <button
      type="button"
      {...p}
      className={cx(
        "inline-flex h-9 items-center justify-center gap-1.5 px-3.5 text-[12.5px] font-medium [@media(pointer:coarse)]:h-11",
        look,
        className,
      )}
    >
      {children}
    </button>
  );
}

export function Tabs({ value, onChange, options }: { value: string; onChange: (v: string) => void; options: string[] }) {
  return (
    <div className="inline-flex max-w-full flex-wrap gap-1 rounded-[10px] bg-white/[0.04] p-1">
      {options.map((o) => (
        <button
          key={o}
          type="button"
          onClick={() => onChange(o)}
          className={cx(
            "h-7 rounded-[7px] px-3 text-[12px] shadow-none [@media(pointer:coarse)]:h-11",
            o === value ? "bg-white/[0.1] text-ink" : "bg-transparent text-mute hover:text-ink",
          )}
        >
          {o}
        </button>
      ))}
    </div>
  );
}

// ── Display ──────────────────────────────────────────────────────────────────
export function Stat({
  label,
  value,
  hint,
  tone,
}: {
  label: ReactNode;
  value: ReactNode;
  hint?: ReactNode;
  tone?: "accent" | "good" | "bad";
}) {
  // A "good" total that's below zero (a loss) is shown as one, not in green.
  const negative = typeof value === "string" && /^[-−]/.test(value.trim());
  const color =
    tone === "accent"
      ? "text-accent"
      : tone === "good"
        ? negative
          ? "text-danger"
          : "text-ok"
        : tone === "bad"
          ? "text-danger"
          : "text-ink";
  return (
    <div className="min-w-[120px] flex-1 rounded-[12px] bg-white/[0.03] px-4 py-3 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]">
      <div className="text-[12px] text-mute">{label}</div>
      <div className={cx("mt-1 text-[22px] font-semibold tabular-nums tracking-[-0.01em]", color)}>{value}</div>
      {words(hint) && <div className="mt-0.5 text-[12px] text-faint">{hint}</div>}
    </div>
  );
}

/** A hint worth showing: not empty, and not a colour code passed by mistake (review 122:
 * "#FF5500" printed under every figure). */
export function words(hint: ReactNode): boolean {
  if (hint == null || hint === false || hint === "") return false;
  return !(typeof hint === "string" && /^\s*(#[0-9a-f]{3,8}|rgba?\([^)]*\)|var\(--[^)]*\))\s*$/i.test(hint));
}

/** A number is money unless it's a count (`count`, or a label like "How many to ship"):
 * live check, "Cards to ship · $0.00". */
// "To ship", "To pack" are things to do (live check: "To ship this week · $0.00"); "To bill" stays money.
const COUNT_LABEL = /\b(count|how many|number of|to (ship|pack|post|mail|send|deliver|print|make|bake|do|call|list|sort|grade))\b/i;
/** "No cards to ship", "Nothing due", "Nobody owes you": an empty-list line. A zero beside it
 * says nothing (live check: "No cards to ship · $0.00"). */
const COST_LABEL = /\b(fees?|costs?|spent|spending|expenses?|postage|shipping cost|supplies)\b/i;
const EMPTY_LINE = /^\s*(no|nothing|nobody|none)\b/i;
const zeroBesideEmpty = (label: ReactNode, value: ReactNode) =>
  typeof label === "string" && EMPTY_LINE.test(label) && (value === 0 || value === "0" || value === "$0.00");
const shown = (v: ReactNode, count = false): ReactNode =>
  typeof v === "number" ? (count ? Math.round(v).toLocaleString("en-US") : money(v)) : v;

/** "Home's Money This Week" → "Money This Week": the space's name isn't part of a title
 * (review 122). */
export function notRealmOwned(title: string, realm: string | undefined): string {
  const r = (realm ?? "").trim();
  if (!r) return title;
  const lower = title.toLowerCase();
  for (const p of [`${r}'s `, `${r}’s `, `${r} - `, `${r}: `, `${r} · `]) {
    if (lower.startsWith(p.toLowerCase()) && title.length > p.length) {
      const rest = title.slice(p.length);
      return rest.charAt(0).toUpperCase() + rest.slice(1);
    }
  }
  return title;
}

/** The widget's title as words, so the big number's label can leave out a repeat of it
 * (live check: "To ship" over "To ship · 0"). One widget runs per frame. */
let titleWords = "";
const titleListeners = new Set<() => void>();
const sameWords = (s: string) =>
  s
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
function setTitleWords(t: string) {
  if (t === titleWords) return;
  titleWords = t;
  titleListeners.forEach((f) => f());
}
function useTitleWords(): string {
  return useSyncExternalStore(
    (f) => {
      titleListeners.add(f);
      return () => titleListeners.delete(f);
    },
    () => titleWords,
    () => titleWords,
  );
}

/** A note beside the title that only says the title again, maybe with the space's name in
 * front (live check: "Cards to Ship" beside "Home's Cards to Ship"): left out. */
export function noteRepeatsTitle(note: unknown, title: unknown, realm: string | undefined): boolean {
  if (typeof note !== "string" || typeof title !== "string") return false;
  const n = sameWords(notRealmOwned(note.trim(), realm));
  return n !== "" && n === sameWords(notRealmOwned(title, realm));
}

/** A widget's one title, with an optional quiet note beside it ("Dec 7–13", "December"). */
export function WidgetTitle({ children, note }: { children: ReactNode; note?: ReactNode }) {
  const realm = useRealm();
  if (noteRepeatsTitle(note, children, realm?.name)) note = undefined;
  children = typeof children === "string" ? notRealmOwned(children, realm?.name) : children;
  const words = typeof children === "string" ? sameWords(children) : "";
  useEffect(() => {
    setTitleWords(words);
    return () => setTitleWords("");
  }, [words]);
  return (
    <div data-k-title className="mb-2 flex items-baseline justify-between gap-3">
      <div className="truncate text-[13px] font-semibold text-ink">{children}</div>
      {note != null && <div className="shrink-0 text-[11.5px] text-faint tabular-nums">{note}</div>}
    </div>
  );
}

/** The number the widget is about, large: "Profit · $111.00". A number is shown as money. */
export function Figure({
  label,
  value,
  hint,
  tone,
  count,
}: {
  label: ReactNode;
  value: ReactNode;
  hint?: ReactNode;
  tone?: "accent" | "good" | "bad";
  /** Show a number as a plain count ("3"), not money. */
  count?: boolean;
}) {
  const v = shown(value, count || (typeof label === "string" && COUNT_LABEL.test(label)));
  const title = useTitleWords();
  const repeatsTitle = typeof label === "string" && title !== "" && sameWords(label) === title;
  const negative = typeof v === "string" && /^[-−]/.test(v.trim());
  // Money going out is never shown as good news (live check: "Fees $0.00" in green).
  const cost = typeof label === "string" && COST_LABEL.test(label);
  const color =
    cost && tone !== "bad"
      ? "text-ink"
      : tone === "bad" || (tone === "good" && negative)
        ? "text-danger"
        : tone === "good"
          ? "text-ok"
          : tone === "accent"
            ? "text-accent"
            : "text-ink";
  // "No cards to ship" over a big 0 says the same thing twice (live check): the line alone.
  if (zeroBesideEmpty(label, value)) {
    return <div className="mb-2 text-[13px] text-mute">{label}</div>;
  }
  return (
    <div className="mb-2">
      {!repeatsTitle && <div className="k-label">{label}</div>}
      <div className={cx("text-[26px] leading-[1.15] font-semibold tracking-[-0.01em] tabular-nums", color)}>{v}</div>
      {words(hint) && <div className="mt-0.5 text-[11.5px] text-faint">{hint}</div>}
    </div>
  );
}

/** One line of figures under the main number: label left, amount right. */
export function FigureRow({
  label,
  value,
  tone,
  count,
  children,
}: {
  label: ReactNode;
  value?: ReactNode;
  tone?: "good" | "bad" | "mute";
  /** Show a number as a plain count ("3"), not money. */
  count?: boolean;
  children?: ReactNode;
}) {
  const asCount = count || (typeof label === "string" && COUNT_LABEL.test(label));
  const color = tone === "bad" ? "text-danger" : tone === "good" ? "text-ok" : tone === "mute" ? "text-mute" : "text-ink";
  const line = (
    <div className="flex items-baseline justify-between gap-3 border-t border-line/60 py-1.5 text-[12.5px] first:border-t-0">
      <span className="truncate text-mute">{label}</span>
      {value !== undefined && value !== "" && !zeroBesideEmpty(label, value) && (
        <span className={cx("shrink-0 font-medium tabular-nums", color)}>{shown(value, asCount)}</span>
      )}
    </div>
  );
  // Rows put inside it are a list under its label: shown, not dropped (review 162: "Due in 14
  // days" was an empty heading with Sam and the Nguyens inside it).
  const list = Array.isArray(children) ? children.filter((c) => c !== null && c !== undefined && c !== false) : children;
  if (list === undefined || list === null || list === false || (Array.isArray(list) && list.length === 0)) return line;
  return (
    <div className="border-t border-line/60 first:border-t-0">
      {line}
      <div className="pl-2">{list}</div>
    </div>
  );
}

/** One thing in a list: what or who first ("Biscuit's walk"), then its day or detail, an amount at the end. */
export function ItemRow({
  title,
  detail,
  value,
  tone,
}: {
  title: ReactNode;
  detail?: ReactNode;
  value?: ReactNode;
  tone?: "good" | "bad" | "mute";
}) {
  const color = tone === "bad" ? "text-danger" : tone === "good" ? "text-ok" : tone === "mute" ? "text-mute" : "text-ink";
  return (
    <div className="flex items-center justify-between gap-3 border-t border-line/60 py-1.5 first:border-t-0">
      <div className="min-w-0">
        <div className="truncate text-[12.5px] text-ink">{title}</div>
        {detail != null && <div className="truncate text-[12px] text-faint">{detail}</div>}
      </div>
      {value != null && !zeroBesideEmpty(title, value) && (
        <span className={cx("shrink-0 text-[12.5px] font-medium tabular-nums", color)}>{shown(value)}</span>
      )}
    </div>
  );
}

/** A list of FigureRow or ItemRow lines. Models write <FigureRows>…</FigureRows> after reading
 * "then FigureRows or ItemRows" (live check: "`FigureRows` isn't defined", four tries). */
export function FigureRows({ children }: { children?: ReactNode }) {
  return <div>{children}</div>;
}
export const ItemRows = FigureRows;

export function Stats({ children }: { children: ReactNode }) {
  return <div className="flex flex-wrap gap-3">{children}</div>;
}

export function Badge({ children, tone }: { children: ReactNode; tone?: "accent" | "good" | "bad" }) {
  const look =
    tone === "accent"
      ? "bg-accent/15 text-accent"
      : tone === "good"
        ? "bg-ok/15 text-ok"
        : tone === "bad"
          ? "bg-danger/15 text-danger"
          : "bg-white/[0.07] text-mute";
  return <span className={cx("inline-flex h-5 items-center rounded-full px-2 text-[11px] font-medium", look)}>{children}</span>;
}

export function Empty({ title, hint, action }: { title: ReactNode; hint?: ReactNode; action?: ReactNode }) {
  return (
    <div className="flex flex-col items-center gap-1.5 px-4 py-10 text-center">
      <div className="text-[14px] text-ink">{title}</div>
      {hint && <div className="max-w-[340px] text-[12.5px] text-mute">{hint}</div>}
      {action && <div className="mt-2">{action}</div>}
    </div>
  );
}

// ── Tracker: a whole app from a description of its fields ─────────────────────
export type FieldDef = {
  key: string;
  label: string;
  type?: "text" | "number" | "money" | "date" | "select" | "note" | "checkbox";
  /** Worked out from the other fields, never typed in: (row) => row.price - row.paid. */
  compute?: (row: Record<string, unknown>) => unknown;
  options?: string[];
  required?: boolean;
  placeholder?: string;
  default?: string | number | boolean;
};
export type TotalDef = {
  label: string;
  /** Add up this field (a number or money field)… */
  sum?: string;
  /** …or count items; `where` narrows either one: { status: "Sold" }. */
  count?: boolean;
  where?: Record<string, string | boolean>;
  tone?: "accent" | "good" | "bad";
};

/** A field where blank means none: a deposit, an amount paid, a discount, a tip. */
function zeroWhenBlank(f: { key: string; label: string }): boolean {
  return /deposit|paid|discount|tip|credit|adjust|extra|refund|fee|add.?on|cost|suppl|expense|labou?r|helper|hours|mileage|material|wage|custom|override|special|manual|taken|received|collected|payment/i.test(
    `${f.key} ${f.label}`,
  );
}

/** A tick box that's off, in words: "Final paid" → "Final not paid", "Deposit non-refundable" →
 * "Deposit refundable", "Waiver signed" → "Waiver signed: no". */
export function offLabel(label: string): string {
  if (/\bnon-?\s?/i.test(label)) return label.replace(/\bnon-?\s?/i, "");
  if (/\bpaid\b/i.test(label)) return label.replace(/\bpaid\b/i, (m) => (m[0] === "P" ? "Not paid" : "not paid"));
  return `${label}: no`;
}

/** Ticking "Paid" fills an empty "Date paid" with today (a paid bill with no date left the
 *  record half done); unticking leaves the date for them to clear. */
function stampFor(
  f: { key: string; label: string },
  on: boolean,
  row: Record<string, unknown>,
  fields: { key: string; label: string; type?: string }[],
): Record<string, string> {
  const word = `${f.key} ${f.label}`.match(/\b(paid|sent|done|completed|delivered|signed|shipped|returned)\b/i)?.[1]?.toLowerCase();
  if (!word) return {};
  const d = fields.find((g) => g.type === "date" && new RegExp(word, "i").test(`${g.key} ${g.label}`));
  if (!d) return {};
  const has = row[d.key] !== undefined && row[d.key] !== null && row[d.key] !== "";
  // Unticked: no longer paid, so no date paid either.
  if (!on) return has ? { [d.key]: "" } : {};
  if (has) return {};
  return { [d.key]: today() };
}

/** A row that shows nothing owed: its owed field reads $0, or every money field on it is $0
 *  or blank (a lesson a monthly plan already covers). */
/** A row with an Owed field at $0 that isn't an inquiry or quote: its price came in. Its row says
 *  "paid in full", not just "price" (review 170: a $2,400 booking paid off read "$2,400.00 price"). */
export function settledRow(row: Record<string, unknown>, owed: number): boolean {
  if (owed > 0) return false;
  return !Object.values(row).some((v) => typeof v === "string" && /^(inquiry|enquiry|quote|quoted|lead|cancell?ed)$/i.test(v.trim()));
}

export function owesNothingShown(
  x: Record<string, unknown>,
  fields: { key: string; label?: string; type?: string; compute?: unknown }[],
): boolean {
  const isBlank = (v: unknown) => v === "" || v === undefined || v === null;
  const num0 = (v: unknown) => (typeof v === "number" ? v : Number(String(v ?? "").replace(/[^0-9.-]/g, "")) || 0);
  const owed = fields.filter((f) => isOwedKey(`${f.key} ${f.label ?? ""}`) && (!!f.compute || f.type === "money"));
  if (owed.length) return owed.every((f) => !isBlank(x[f.key]) && num0(x[f.key]) <= 0);
  const money = fields.filter((f) => f.type === "money");
  return money.length > 0 && money.every((f) => num0(x[f.key]) === 0);
}

/** A "Billed" tick or "Invoiced on" date: work billed at month end owes nothing until it's on
 *  an invoice (review 100). Mirrors `appcalc::billed_key`. */
export function billedField<F extends { key: string; label?: string; type?: string; compute?: unknown }>(fields: F[]): F | undefined {
  return fields.find(
    (f) =>
      !f.compute &&
      (f.type === "checkbox" || f.type === "date") &&
      /billed|invoiced|invoice.?sent|sent.?invoice|bill.?sent/i.test(`${f.key} ${f.label ?? ""}`) &&
      !/unbilled|not.?billed/i.test(`${f.key} ${f.label ?? ""}`),
  );
}

/** Not on a bill yet: the billed tick is off or the billed date is empty. */
export function unbilled(x: Record<string, unknown>, key: string): boolean {
  const v = x[key];
  return v === undefined || v === null || v === false || v === 0 || /^(|no|false)$/i.test(String(v).trim());
}

/** Money already paid on a row (deposit, amount paid). An "Amount paid" that already holds
 *  the deposit (the balance is price − amount paid, no deposit in it) is the only one counted:
 *  adding the deposit again doubled money in (review 99). Mirrors `appcalc::fee_and_paid_keys`. */
export function paidFields<F extends { key: string; label?: string; compute?: unknown }>(money: F[], fees: F[], all: F[]): F[] {
  const text = (f: F) => `${f.key} ${f.label ?? ""}`.toLowerCase();
  // What the owner paid for stock ("What you paid", "Bought for") is a cost, not money in.
  const spent = (f: F) => /you paid|i paid|we paid|paid for|purchase|bought|buy.?price|cost/.test(text(f));
  const paid = money.filter((f) => !fees.includes(f) && /deposit|paid/.test(text(f)) && !text(f).includes("unpaid") && !spent(f));
  const deposits = paid.filter((f) => /deposit/.test(f.key.toLowerCase()));
  const others = paid.filter((f) => !/deposit/.test(f.key.toLowerCase()));
  if (!deposits.length || !others.length) return paid;
  const names = (body: string, k: string) => new RegExp(`\\b${k}\\b`).test(body);
  const cumulative = all.some((f) => {
    if (typeof f.compute !== "function" || !isOwedKey(text(f))) return false;
    const body = String(f.compute);
    return others.some((o) => names(body, o.key)) && !deposits.some((d) => names(body, d.key));
  });
  return cumulative ? others : paid;
}

/** A worked-out field meaning money still owed. */
export function isOwedKey(text: string): boolean {
  // "Balance paid" is money that came in, not owed (review 156: a paid $1,800 balance showed
  // as "$1,800.00 owed" on the row).
  if (/paid/i.test(text) && !/unpaid/i.test(text)) return false;
  return /owed|owing|balance|outstanding|remaining|amount ?due|unpaid/i.test(text);
}

/** A row nobody owes anything on: marked paid, only quoted, or called off. */
export function isCancelled(row: Record<string, unknown>): boolean {
  return Object.values(row).some((v) => typeof v === "string" && NOT_BOOKED.test(v.trim()));
}
/** Called off or never booked: a quote, a lost lead or a no-show isn't a job or money. */
const NOT_BOOKED = /^(cancell?ed|quote|quoted|quote sent|estimate|not booked|inquiry|enquiry|declined|lost|no-show|no show)$/i;
const NOT_BOOKED_ASK = /cancel|quote|estimate|declin|lost|no.?show|not booked/i;

export function owesNothing(row: Record<string, unknown>): boolean {
  // A part payment written down outweighs a Paid tick: the amount says what's left.
  const amountPaid = Object.entries(row).some(([k, v]) => /paid/i.test(k) && !/unpaid|date/i.test(k) && typeof v === "number" && v > 0);
  return Object.entries(row).some(([k, v]) =>
    typeof v === "string"
      ? /^(paid|paid in full|fully paid|cancell?ed|declined|quote|quoted|estimate|quote sent|not booked|inquiry|enquiry|lead|package|prepaid|package session|comp|free)$/i.test(
          v.trim(),
        )
      : v === true &&
        // Drawn from a prepaid pack: the pack's price is the money (appcalc::owes_nothing).
        ((!amountPaid && /paid/i.test(k) && !/deposit|part/i.test(k)) || /package|prepaid|bundle|frompack|from_pack|packsession/i.test(k)),
  );
}

/** "payEntry", "cost_entry", "PayEntries" → "pay entry", "cost entry", "pay entries". */
export function plainName(name: string): string {
  return (
    name
      .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
      .replace(/[_-]+/g, " ")
      .replace(/\s+/g, " ")
      .trim()
      .toLowerCase() || "item"
  );
}

/** "entry" → "entries", "box" → "boxes", "card" → "cards". */
function plural(w: string): string {
  if (/[^aeiou]y$/i.test(w)) return w.slice(0, -1) + "ies";
  if (/(s|x|z|ch|sh)$/i.test(w)) return w + "es";
  return w + "s";
}

/** A plain "Time" / "Start time" field: shown as 2:00 PM, picked with the device's time picker. */
function isTimeField(f: FieldDef): boolean {
  if (f.type && f.type !== "text") return false;
  const t = `${f.key} ${f.label ?? ""}`;
  return /(^|[^a-z])(time|start|slot)([^a-z]|$)/i.test(t) && !/times|timeline|lifetime|overtime|spent|hours/i.test(t);
}

/** "2:00 PM", "14:00", "9am" → minutes after midnight; null if it isn't a time. */
export function minutesOf(v: unknown): number | null {
  const m = String(v ?? "")
    .trim()
    .match(/^(\d{1,2})(?:[:.](\d{2}))?\s*(a\.?m\.?|p\.?m\.?)?$/i);
  if (!m) return null;
  let h = Number(m[1]);
  const min = Number(m[2] ?? 0);
  const ap = m[3]?.[0]?.toLowerCase();
  if (ap === "p" && h < 12) h += 12;
  if (ap === "a" && h === 12) h = 0;
  if (h > 23 || min > 59 || (!ap && !m[2])) return null;
  return h * 60 + min;
}

function clockText(mins: number): string {
  const h = Math.floor(mins / 60);
  return `${h % 12 || 12}:${String(mins % 60).padStart(2, "0")} ${h < 12 ? "AM" : "PM"}`;
}

function fieldValue(f: FieldDef, raw: unknown) {
  // Not worked out yet (a profit before it sells): a dash, not "$0.00".
  if (raw === undefined || raw === null || raw === "") return "—";
  // A date field holding a tick ("Sent false", review 108): not a date, so not shown as one.
  if (f.type === "date" && typeof raw === "boolean") return raw ? "Yes" : "—";
  if (f.type === "money" && !countLike(f)) return money(raw);
  if (f.type === "date") return shortDate(raw);
  if (f.type === "checkbox") return raw ? "Yes" : "No";
  if (isTimeField(f)) {
    const m = minutesOf(raw);
    if (m != null) return clockText(m);
  }
  return raw === undefined || raw === "" ? "—" : plainHyphens(String(raw));
}

/** A count typed as money ("Sessions left $4.00", review 95): it reads as a plain number. */
export function countLike(f: { key: string; label?: string }): boolean {
  const t = `${f.key} ${f.label ?? ""}`.replace(/([a-z])([A-Z])/g, "$1 $2");
  return (
    /\b(sessions?|lessons?|classes|visits|count|qty|quantity|hours|miles|days|weeks|students|kids|items|units|left)\b/i.test(t) &&
    !/\$|price|cost|fee|amount|pay|rate|total|owed|balance|value|spent|income|charge/i.test(t)
  );
}

/** Non-breaking and figure hyphens ("Tune\u2011up") fall back to another font: plain ones read the same (review 89). */
export function plainHyphens(t: string): string {
  return t.replace(/[\u2010\u2011\u2012]/g, "-").replace(/\u00a0/g, " ");
}

/** "No", "no", false and "" are the same answer: an agent and the form may write it differently. */
/** A new entry starts open: "Unpaid", not "Paid"; "To do", not "Done" — whatever order the options are in. */
/** A status starts open ("Inquiry", "Unpaid"); any other choice (a cake type) starts unchosen,
 *  so the form never looks filled in before they pick (review 90). */
export function startChoice(options: unknown[] | undefined): string {
  const done = /^(paid|done|complete[d]?|sold|shipped|closed|delivered|finished|cancel+ed|archived|yes)$/i;
  return options?.some((o) => done.test(optionText(o).trim())) ? openOption(options) : "";
}

export function openOption(options: unknown[] | undefined): string {
  const done = /^(paid|done|complete[d]?|sold|shipped|closed|delivered|finished|cancel+ed|archived|yes)$/i;
  const found = options?.find((o) => !done.test(optionText(o).trim())) ?? options?.[0];
  return found === undefined ? "" : optionText(found);
}

/** A choice as text: apps write options as strings, numbers or { value, label } (review 118: a
 *  Costs app with numeric options crashed the app runtime with "e.trim is not a function"). */
export function optionText(o: unknown): string {
  if (typeof o === "string") return o;
  if (o && typeof o === "object") {
    const r = o as { value?: unknown; label?: unknown };
    return String(r.value ?? r.label ?? "");
  }
  return o == null ? "" : String(o);
}

export function sameValue(a: unknown, b: unknown): boolean {
  const norm = (v: unknown) => {
    if (v === true) return "yes";
    if (v === false || v === null || v === undefined) return "no";
    const t = String(v).trim().toLowerCase();
    return t === "true" ? "yes" : t === "false" || t === "" ? "no" : t;
  };
  return norm(a) === norm(b);
}

/**
 * A complete tracker (inventory, expenses, clients, habits, orders…): an add form built
 * from `fields`, totals, filter tabs and a list where select fields can be changed in place.
 * Saved by Kestrel under `storageKey`.
 */
export function Tracker({
  storageKey,
  title,
  subtitle,
  fields: rawFields,
  totals = [],
  filterBy,
  itemName: rawItemName = "item",
  actions,
}: {
  storageKey: string;
  title: ReactNode;
  subtitle?: ReactNode;
  fields: FieldDef[];
  totals?: TotalDef[];
  filterBy?: string;
  itemName?: string;
  actions?: ReactNode;
}) {
  // "payEntry" → "pay entry": a code name isn't what they'd call it (review 125: "+ Add payEntry").
  const itemName = plainName(rawItemName);
  // Labels written as HTML ("Allergy &amp; diet notes") read as plain words.
  // A money field's "$" is on its amount already: "Card Sales $ $1,080.00" reads "Card Sales $1,080.00" (review 114).
  const fields = rawFields
    .map((f) => (/&\w+;|&#\d+;/.test(f.label ?? "") ? { ...f, label: unescapeText(f.label) } : f))
    .map((f) =>
      f.type === "money" && f.label && /\s*\(?\$\)?\s*$/.test(f.label) && f.label.replace(/\s*\(?\$\)?\s*$/, "")
        ? { ...f, label: f.label.replace(/\s*\(?\$\)?\s*$/, "") }
        : f,
    )
    // Choices as text, whatever the app wrote them as (numbers, { value, label }).
    .map((f) =>
      Array.isArray(f.options) && f.options.some((o) => typeof o !== "string")
        ? { ...f, options: (f.options as unknown[]).map(optionText) }
        : f,
    );
  const list = useList(storageKey);
  // The entry's own day starts at today (review 92: a blank mm/dd/yyyy on every new expense);
  // a paid, due or pickup date stays blank until it happens.
  const dayField = fields.find(
    (f) =>
      f.type === "date" &&
      !/paid|due|deadline|deposit|sent|done|complet|deliver|sign|ship|return|until|expir|pickup|birth|start|end/i.test(
        `${f.key} ${f.label ?? ""}`,
      ),
  )?.key;
  const blank = () =>
    Object.fromEntries(
      fields.map((f) => [
        f.key,
        f.default ??
          (f.type === "checkbox"
            ? false
            : f.type === "date"
              ? f.key === dayField
                ? isoToday()
                : ""
              : f.type === "select"
                ? startChoice(f.options)
                : ""),
      ]),
    );
  const [draft, setDraft] = useState<Record<string, unknown>>(blank);
  const [filter, setFilter] = useState("All");
  const [error, setError] = useState("");
  const filterField = fields.find((f) => f.key === filterBy && f.options?.length);
  const main = fields.find((f) => !f.type || f.type === "text") ?? fields[0]!;
  // Numbers a worked-out field is made from (hours and rate for an amount) must be filled in,
  // or the row saves with no amount and every total quietly leaves it out.
  const needed = useMemo(() => {
    const used = new Set<string>();
    for (const f of fields) {
      if (!f.compute) continue;
      try {
        f.compute(
          new Proxy({} as Record<string, unknown>, {
            get: (_t, k: string) => {
              used.add(k);
              return 0;
            },
          }),
        );
      } catch {
        /* a compute that throws on blanks still told us what it read */
      }
    }
    // A blank deposit, discount or amount paid means none: only the real inputs are needed.
    return fields.filter((f) => !f.compute && (f.type === "money" || f.type === "number") && used.has(f.key) && !zeroWhenBlank(f));
  }, [fields]);
  const isBlank = (v: unknown) => v === "" || v === undefined || v === null;
  // Only a row with no amount at all is stopped (a purchase with no price). One amount is
  // enough: a booking has its estimate long before the final price, and what's worked out
  // from the missing one just stays blank until then.
  const amounts = fields.filter((f) => !f.compute && (f.type === "money" || f.type === "number") && !zeroWhenBlank(f));
  const missingIn = (row: Record<string, unknown>) =>
    fields.find((f) => !f.compute && f.required && isBlank(row[f.key])) ??
    (amounts.length && amounts.every((f) => isBlank(row[f.key])) ? (needed[0] ?? amounts[0]) : undefined);
  const neededFor = (f: FieldDef) => {
    const by = fields.find((c) => c.compute && needed.includes(f));
    return by ? ` — ${rowLabel(by).toLowerCase()} is worked out from it` : "";
  };

  const num0 = (v: unknown) => (typeof v === "number" ? v : Number(String(v ?? "").replace(/[^0-9.-]/g, "")) || 0);
  // A no-show or late cancel owes its fee (less what was paid), never the visit's price: the
  // same rule Kestrel applies to the stored rows (`appcalc::fee_owed`).
  const feeOwed = useMemo(() => {
    const money = fields.filter((f) => !f.compute && (f.type === "money" || f.type === "number"));
    const text = (f: FieldDef) => `${f.key} ${f.label ?? ""}`.toLowerCase();
    const fees = money.filter((f) => text(f).includes("fee") && !text(f).includes("coffee"));
    const paid = paidFields(money, fees, fields);
    return (x: Record<string, unknown>): number | null => {
      if (!fees.length) return null;
      const off = Object.values(x).some((v) => typeof v === "string" && v.trim().length <= 30 && /cancel|no.?show|noshow/i.test(v));
      if (!off) return null;
      const marked = Object.entries(x).some(([k, v]) =>
        typeof v === "string"
          ? /^(paid|paid in full|fully paid)$/i.test(v.trim())
          : v === true && /paid/i.test(k) && !/deposit|part/i.test(k),
      );
      if (marked) return 0;
      const sum = (fs: FieldDef[]) => fs.reduce((a, f) => a + num0(x[f.key]), 0);
      return Math.max(0, sum(fees) - sum(paid));
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fields]);
  // Money that came in from one row ("Received", "Collected"): ticked paid, its price (called
  // off: its fee); otherwise what was paid toward it so far. Mirrors `appcalc::totals`. Null
  // when the app keeps no amount-paid field (a paid tick alone says it all).
  const paidIn = useMemo(() => {
    const money = fields.filter((f) => !f.compute && (f.type === "money" || f.type === "number"));
    const text = (f: FieldDef) => `${f.key} ${f.label ?? ""}`.toLowerCase();
    const fees = money.filter((f) => text(f).includes("fee") && !text(f).includes("coffee"));
    const paid = paidFields(money, fees, fields);
    if (!paid.length) return null;
    return (x: Record<string, unknown>, sumKey: string): number => {
      const sum = (fs: FieldDef[]) => fs.reduce((a, f) => a + num0(x[f.key]), 0);
      const part = sum(paid);
      const marked = Object.entries(x).some(([k, v]) =>
        typeof v === "string"
          ? /^(paid|paid in full|fully paid)$/i.test(v.trim())
          : v === true && /paid/i.test(k) && !/deposit|part/i.test(k),
      );
      if (!marked) return part;
      const off = Object.values(x).some((v) => typeof v === "string" && v.trim().length <= 30 && /cancel|no.?show|noshow/i.test(v));
      if (fees.length && off) return sum(fees);
      return Math.max(num0(x[sumKey]), part);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fields]);
  // What a cancelled or no-show row made: the deposit or fee kept, less materials already
  // bought. Null when the row wasn't called off, or nothing was kept or spent.
  const keptLessSpent = useMemo(() => {
    const money = fields.filter((f) => !f.compute && (f.type === "money" || f.type === "number"));
    const text = (f: FieldDef) => `${f.key} ${f.label ?? ""}`.toLowerCase();
    const fees = money.filter((f) => text(f).includes("fee") && !text(f).includes("coffee"));
    const paid = paidFields(money, fees, fields);
    const costs = money.filter((f) => /material|ingredient|cost|suppl|parts|expense|spent/.test(text(f)));
    return (x: Record<string, unknown>): number | null => {
      const off = Object.values(x).some((v) => typeof v === "string" && v.trim().length <= 30 && /cancel|no.?show|noshow/i.test(v));
      if (!off) return null;
      const sum = (fs: FieldDef[]) => fs.reduce((a, f) => a + num0(x[f.key]), 0);
      const marked = Object.entries(x).some(([k, v]) =>
        typeof v === "string"
          ? /^(paid|paid in full|fully paid)$/i.test(v.trim())
          : v === true && /paid/i.test(k) && !/deposit|part/i.test(k),
      );
      const kept = marked && fees.length ? Math.max(sum(fees), sum(paid)) : sum(paid);
      const spent = sum(costs);
      return kept > 0 || spent > 0 ? kept - spent : null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fields]);
  // Computed fields are filled in on every row (numbers treated as numbers, blanks as 0).
  // The day a visit or job happens (not a due date, not a paid-on stamp), and whether the app
  // takes deposits: both decide when a visit's balance is owed.
  const bookedOn = fields.some((f) => f.type === "date" && /due|deadline|ship|by\b|until|expires/i.test(`${f.key} ${f.label ?? ""}`))
    ? undefined
    : fields.find(
        (f) =>
          f.type === "date" &&
          !/due|deadline|ship|by\b|until|expires|paid|sent|done|completed|delivered|signed|shipped|returned/i.test(
            `${f.key} ${f.label ?? ""}`,
          ),
      );
  const hasDeposit = fields.some((f) => /deposit/i.test(`${f.key} ${f.label ?? ""}`));
  const billed = billedField(fields);
  // Money paid on the spot (not a deposit): a walk-up customer who paid part in cash isn't
  // waiting for a month-end bill, so the rest is owed now (review 106, `appcalc::part_paid`).
  const partPaid = useMemo(() => {
    const cash = fields.filter((f) => !f.compute && (f.type === "money" || f.type === "number"));
    const keys = paidFields(cash, [], fields).filter((f) => !/deposit/i.test(`${f.key} ${f.label ?? ""}`));
    return (x: Record<string, unknown>) => keys.some((f) => num0(x[f.key]) > 0);
  }, [fields]);
  // An order (a cake picked up Saturday) owes its balance once booked; only a visit waits for
  // its day (mirrors appcalc::is_order_date).
  const ordered = !!bookedOn && /pickup|pick.up|collection|deliver|order|ready/i.test(`${bookedOn.key} ${bookedOn.label ?? ""}`);
  const rows = useMemo(
    () =>
      list.items.map((x) => {
        const r: Record<string, unknown> = { ...x };
        const settled = owesNothing(x);
        const fee = feeOwed(x);
        for (const f of fields) {
          if (!f.compute) continue;
          if (fee !== null && isOwedKey(`${f.key} ${f.label}`)) {
            r[f.key] = fee;
            continue;
          }
          // A booked visit that hasn't happened yet owes nothing yet: its balance shows "—", as
          // the Owed total already leaves it out (review 77: future mows read "Balance owed $40").
          // Not when it takes a deposit: an order picked up next week owes its balance now.
          // Work paid on completion owes its balance from its day (or once done), deposit or
          // not (review 98: a painter's booked jobs read as owed the day the deposit came in).
          if (isOwedKey(`${f.key} ${f.label}`) && !ordered && bookedOn && !fee && !settled) {
            const d = String(x[bookedOn.key] ?? "");
            const dated = /^\d{4}-\d{2}-\d{2}/.test(d);
            const done = Object.values(x).some((v) => typeof v === "string" && /^(done|completed?|finished)$/i.test(v.trim()));
            if ((dated && d.slice(0, 10) > todayLocal()) || (hasDeposit && !dated && !done)) {
              r[f.key] = "";
              continue;
            }
          }
          // Billed at month end and not on an invoice yet: nothing owed yet (review 100).
          if (isOwedKey(`${f.key} ${f.label}`) && billed && !fee && !settled && unbilled(x, billed.key) && !partPaid(x)) {
            r[f.key] = "";
            continue;
          }
          // Paid, only quoted, or called off: nothing owed on it, whatever the arithmetic says
          // (the same rule Kestrel applies to the stored rows, so widgets and agents agree).
          if (settled && isOwedKey(`${f.key} ${f.label}`)) {
            r[f.key] = 0;
            continue;
          }
          // A called-off job made what was kept (deposit, fee) less what was already spent on
          // it (mirrors appcalc::kept_less_spent).
          if (/profit|margin|\bnet\b/i.test(f.key)) {
            const kept = keptLessSpent(x);
            if (kept !== null) {
              r[f.key] = kept;
              continue;
            }
          }
          // A quote hasn't made anything, and a cancelled job's price never came in: its profit
          // is blank, not price minus materials (mirrors appcalc::fill).
          if (
            /profit|margin|\bnet\b/i.test(f.key) &&
            Object.values(x).some(
              (v) =>
                typeof v === "string" &&
                /^(quote|quoted|quote sent|estimate|declined|lost|not booked|inquiry|enquiry|cancel+ed)$/i.test(v.trim()),
            )
          ) {
            r[f.key] = "";
            continue;
          }
          try {
            // A sum that needs a number nobody entered yet (profit before a sale price) is
            // blank, not "0 minus what you paid".
            let missing = false;
            const proxy = new Proxy(r, {
              get: (t, k: string) => {
                const def = fields.find((d) => d.key === k);
                if (def && (def.type === "money" || def.type === "number")) {
                  if (!zeroWhenBlank(def) && (t[k] === undefined || t[k] === null || String(t[k]).trim() === "")) missing = true;
                  return num0(t[k]);
                }
                return t[k];
              },
            });
            let value = f.compute(proxy);
            // "price − deposit − paid" on a row where paid is blank or a tick box gives NaN, and
            // the row showed no Owed at all (review 83: Dev's $25). Read those as 0 instead.
            if (typeof value === "number" && Number.isNaN(value))
              value = f.compute(
                new Proxy(proxy, {
                  get: (t, k: string) => {
                    const v = t[k];
                    return v === undefined || v === null || v === "" || typeof v === "boolean" ? 0 : v;
                  },
                }),
              );
            r[f.key] = missing && typeof value === "number" ? "" : value;
            // An Owed formula that leaves a booked, unpaid job blank (review 86): it owes its price
            // less what was paid, the same as Kestrel's Rust side works it out.
            const notWork = Object.values(r).some(
              (v) =>
                typeof v === "string" &&
                /^(quote|quoted|quote sent|estimate|declined|lost|not booked|inquiry|enquiry|cancel+ed|no.?show)$/i.test(v.trim()),
            );
            // Or $0 for it (review 87): unless something says it's paid, it owes the rest.
            const paidMark = Object.entries(r).some(
              ([k, v]) =>
                (v === true && /paid/i.test(k) && !/deposit|part/i.test(k)) ||
                (typeof v === "string" && /^(paid|paid in full|fully paid|package|prepaid|comp|free)$/i.test(v.trim())),
            );
            if (
              !notWork &&
              !paidMark &&
              isOwedKey(`${f.key} ${f.label ?? ""}`) &&
              (r[f.key] === "" || r[f.key] == null || r[f.key] === 0)
            ) {
              const priceDef = fields.find(
                (d) =>
                  !d.compute &&
                  (d.type === "money" || d.type === "number") &&
                  /price|rate|total|charge|amount|fee/i.test(`${d.key} ${d.label ?? ""}`) &&
                  !/paid|deposit|owed|balance|cost|profit|tip|taken/i.test(`${d.key} ${d.label ?? ""}`),
              );
              const price = priceDef ? num0(r[priceDef.key]) : 0;
              if (price > 0) {
                const paidIn = fields
                  .filter(
                    (d) =>
                      !d.compute &&
                      d.type === "money" &&
                      /deposit|paid|taken in|received|collected/i.test(`${d.key} ${d.label ?? ""}`) &&
                      !/unpaid/i.test(`${d.key} ${d.label ?? ""}`),
                  )
                  .reduce((a, d) => a + num0(r[d.key]), 0);
                if (paidIn < price) r[f.key] = price - paidIn;
              }
            }
          } catch {
            r[f.key] = "";
          }
        }
        return r as (typeof list.items)[number];
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [list.items, fields, feeOwed, keptLessSpent, partPaid],
  );
  // Late by itself: a due-type date (due, ship by, deadline) before today, and no status that
  // means it's finished (paid, done, shipped…). No setup needed in the app's code.
  const dueField = fields.find((f) => f.type === "date" && /due|deadline|ship|by\b|until|expires/i.test(`${f.key} ${f.label}`));
  const today = todayLocal();
  const finished = /^(paid|done|shipped|closed|complete|completed|cancel+ed|delivered|archived|no|sold out|returned)$/i;
  const isLate = (x: Record<string, unknown>) => {
    if (!dueField) return false;
    const d = String(x[dueField.key] ?? "");
    if (!/^\d{4}-\d{2}-\d{2}/.test(d) || d.slice(0, 10) >= today) return false;
    // Paid in full (or nothing left owing) is never late, whatever the due date says.
    if (owesNothing(x)) return false;
    if (
      fields.some((f) => isOwedKey(`${f.key} ${f.label}`) && (f.compute || f.type === "money") && !isBlank(x[f.key]) && num0(x[f.key]) <= 0)
    )
      return false;
    return !fields.some((f) => f.type === "select" && finished.test(String(x[f.key] ?? "").trim()));
  };
  const lateCount = rows.filter(isLate).length;
  // Booked dates (shoot, event, due) read soonest first; undated entries go last.
  const sortField =
    dueField ??
    fields.find(
      (f) => f.type === "date" && /shoot|event|wedding|appoint|session|start|book|visit|class|date of/i.test(`${f.key} ${f.label}`),
    ) ??
    // Any other dated list (lessons, visits logged) still reads in date order, never in typing order.
    // A date stamped by a tick ("Date paid") isn't the list's order: a student would jump to the
    // top each time they pay.
    fields.find((f) => f.type === "date" && !/paid|sent|done|completed|delivered|signed|shipped|returned/i.test(`${f.key} ${f.label}`));
  // A list of people with no date of its own reads by name.
  const nameField = sortField
    ? undefined
    : fields.find(
        (f) =>
          (!f.type || f.type === "text") &&
          /^(name|student|client|customer|full ?name|person|member|patient|contact)$/i.test(String(f.label ?? f.key).trim()),
      );
  const shown = useMemo(
    () => {
      const picked =
        filter === "Late"
          ? rows.filter(isLate)
          : filterField && filter !== "All"
            ? rows.filter((x) => sameValue(x[filterField.key], filter))
            : rows;
      if (!sortField)
        return nameField
          ? [...picked].sort((p, q) =>
              String(p[nameField.key] ?? "").localeCompare(String(q[nameField.key] ?? ""), undefined, { sensitivity: "base" }),
            )
          : picked;
      const key = (x: Record<string, unknown>) => {
        const d = String(x[sortField.key] ?? "");
        return /^\d{4}-\d{2}-\d{2}/.test(d) ? d.slice(0, 10) : "9999";
      };
      // Settled entries in the past (paid, done, picked up) sink below the open ones; upcoming
      // ones stay in date order even when paid ahead.
      // Only for lists ordered by a due date (invoices): bookings stay in date order, paid or not.
      const settled = (x: Record<string, unknown>) =>
        sortField === dueField &&
        key(x) < today &&
        fields.some(
          (f) =>
            (f.type === "select" && finished.test(String(x[f.key] ?? "").trim())) ||
            (f.type === "checkbox" &&
              /paid|done|complete|shipped|delivered|closed/i.test(`${f.key} ${f.label}`) &&
              sameValue(x[f.key], true)),
        )
          ? 1
          : 0;
      // A plain "Date" on a log (shopping trips, sessions held) where nothing is ahead: newest
      // first, so what was just added is on top. Anything booked ahead reads soonest first.
      const isLog =
        sortField === fields.find((f) => f.type === "date") &&
        sortField !== dueField &&
        !/shoot|event|wedding|appoint|session|start|book|visit|class|date of|deliver/i.test(`${sortField.key} ${sortField.label}`) &&
        !rows.some((x) => {
          const k = key(x);
          return k !== "9999" && k > today;
        });
      if (isLog) {
        const dated = (x: Record<string, unknown>) => (key(x) === "9999" ? "0000" : key(x));
        return [...picked].sort((p, q) => dated(q).localeCompare(dated(p)));
      }
      // Same day: by time of day (2:00 PM, 4:30 PM, 6:00 PM), never in typing order.
      const timeField = fields.find(isTimeField);
      const at = (x: Record<string, unknown>) => (timeField ? (minutesOf(x[timeField.key]) ?? 24 * 60) : 0);
      return [...picked].sort((p, q) => settled(p) - settled(q) || key(p).localeCompare(key(q)) || at(p) - at(q));
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [rows, filter, filterField, today, sortField, nameField],
  );
  const num = (v: unknown) => (typeof v === "number" ? v : Number(String(v ?? "").replace(/[^0-9.-]/g, "")) || 0);
  const totalValue = (t: TotalDef) => {
    // "This week's taken", "Earned today", or a `where` of "this week": a period, never a value
    // to match (review 116: both headers stayed $0.00 while the rows held $90 and $72).
    const span = periodOfTotal(t);
    const where = Object.fromEntries(Object.entries(t.where ?? {}).filter(([, v]) => !isPeriodWord(v)));
    const dateField = sortField ?? fields.find((f) => f.type === "date");
    const inSpan = (x: Record<string, unknown>, paidFirst: boolean) =>
      !span || span(paidFirst ? (paidDay(x) ?? x[dateField?.key ?? ""]) : (x[dateField?.key ?? ""] ?? paidDay(x)));
    t = { ...t, where };
    // "Late", "Overdue", "Past due": only rows really past their date, whatever `where` says.
    const lateOnly = /\b(late|overdue|past due)\b/i.test(t.label);
    // "Revenue", "Earned", "Collected": money that came in. With a paid tick, unpaid jobs aren't it.
    const paidBox = fields.find(
      (f) => f.type === "checkbox" && /paid/i.test(`${f.key} ${f.label}`) && !/unpaid/i.test(`${f.key} ${f.label}`),
    );
    // A sum of the deposits or amounts paid is money in already: the paid tick isn't its filter.
    const sumsPaid = !!t.sum && /deposit|paid/i.test(`${t.sum} ${fields.find((f) => f.key === t.sum)?.label ?? ""}`);
    const inOnly =
      !!paidBox &&
      !sumsPaid &&
      !t.where?.[paidBox.key] &&
      /\b(revenue|income|earned|collected|received|takings|taken in|cash in)\b/i.test(t.label);
    // "Owed", "Unpaid", "Outstanding" on bookings: only visits that already happened. A dog
    // booked for next week doesn't owe anything yet.
    // Not when it's a balance after a deposit (an order picked up next week owes its balance
    // now): only a price billed per visit waits for the visit.
    const deposits = fields.some((f) => /deposit/i.test(`${f.key} ${f.label ?? ""}`));
    const owedOnly = /\b(owed|owing|unpaid|outstanding|to collect)\b/i.test(t.label) && !!sortField && sortField !== dueField;
    const happened = (x: Record<string, unknown>) => {
      // A deposit paid: the balance is owed now, whatever the pickup date.
      if (deposits && Object.entries(x).some(([k, v]) => /deposit/i.test(k) && num(v) > 0)) return true;
      if (/pickup|pick.up|collection|deliver|order|ready/i.test(`${sortField?.key ?? ""} ${sortField?.label ?? ""}`)) return true;
      // A late cancellation or a no-show fee is owed now, whatever the lesson's date was.
      if (Object.values(x).some((v) => typeof v === "string" && /cancel|no.?show|\bfee\b/i.test(v))) return true;
      const d = String(x[sortField?.key ?? ""] ?? "");
      return !/^\d{4}-\d{2}-\d{2}/.test(d) || d.slice(0, 10) <= today;
    };
    // Profit is for work done: a job booked for next week hasn't earned anything yet.
    const profitOnly = (/profit/i.test(t.label) || (!!t.sum && /profit|margin/i.test(t.sum))) && !!sortField && sortField !== dueField;
    const notAhead = (x: Record<string, unknown>) => {
      const d = String(x[sortField?.key ?? ""] ?? "");
      return !/^\d{4}-\d{2}-\d{2}/.test(d) || d.slice(0, 10) <= today;
    };
    // A cancelled booking isn't counted (not a shoot, not money) unless this total asks for it.
    const wantsCancelled = Object.values(t.where ?? {}).some((v) => NOT_BOOKED_ASK.test(String(v))) || NOT_BOOKED_ASK.test(t.label);
    // "Owed" counts a no-show's fee too, even when the total only asks for done visits.
    const sumDef = t.sum ? fields.find((f) => f.key === t.sum) : undefined;
    const owedTotal =
      /\b(owed|owing|unpaid|outstanding|to collect)\b/i.test(t.label) || (!!sumDef && isOwedKey(`${sumDef.key} ${sumDef.label ?? ""}`));
    const feeRow = (x: Record<string, unknown>) => owedTotal && !lateOnly && (feeOwed(x) ?? 0) > 0;
    // Money in counts part payments too (Brooks paid $100 of $140): the paid tick isn't the filter.
    const paidKeyed = (k: string, v: unknown) => /paid/i.test(k) || typeof v === "boolean" || /^paid$/i.test(String(v));
    // Summing "Amount paid" alone would leave the deposits out: money in is both.
    const depositField = fields.some((f) => !f.compute && f.type === "money" && /deposit/i.test(`${f.key} ${f.label ?? ""}`));
    // A bare "Paid" total beside a deposit field is money in too (review 83: "Paid $145" left
    // $70 of deposits out, so the app, chat and widget showed three numbers).
    const moneyIn =
      /\b(received|collected|taken in|takings|cash in)\b/i.test(t.label) ||
      (depositField && /^(total |amount )?paid( so far| to date)?$/i.test(t.label.trim()));
    const sumText = sumDef ? `${sumDef.key} ${sumDef.label ?? ""}` : "";
    if (moneyIn && paidIn && t.sum && sumDef && (!/deposit|paid/i.test(sumText) || (depositField && !/deposit/i.test(sumText)))) {
      const s = rows
        .filter((x) => inSpan(x, true))
        .filter((x) => Object.entries(t.where ?? {}).every(([k, v]) => paidKeyed(k, v) || sameValue(x[k], v)))
        .reduce((a, x) => a + paidIn(x, t.sum!), 0);
      return money(s);
    }
    // "To bill": done work not on an invoice yet, less anything paid on it (appcalc::totals).
    if (billed && /\b(to bill|unbilled|not billed|to invoice|not invoiced|uninvoiced)\b/i.test(t.label)) {
      const cash = fields.filter((f) => !f.compute && (f.type === "money" || f.type === "number"));
      const label = (f: FieldDef) => `${f.key} ${f.label ?? ""}`;
      const price = cash.find(
        (f) => /price|rate|total|charge|amount|fee/i.test(label(f)) && !/paid|deposit|owed|balance|cost|profit|tip|taken/i.test(label(f)),
      );
      const paid = paidFields(cash, [], fields);
      const s = list.items
        .filter((x) => unbilled(x, billed.key) && !owesNothing(x) && happened(x) && !isCancelled(x))
        .reduce((a, x) => a + Math.max(0, num(price ? x[price.key] : 0) - paid.reduce((p, f) => p + num(x[f.key]), 0)), 0);
      return money(s);
    }
    const picked = rows.filter(
      (x) =>
        (wantsCancelled ||
          feeRow(x) ||
          !isCancelled(x) ||
          // A cancelled order's kept deposit came in; a quote's never did.
          (moneyIn &&
            sumsPaid &&
            Object.values(x).some((v) => typeof v === "string" && v.trim().length <= 30 && /cancel|no.?show/i.test(v)))) &&
        Object.entries(t.where ?? {}).every(
          ([k, v]) => sameValue(x[k], v) || (feeRow(x) && fields.find((f) => f.key === k)?.type === "select"),
        ) &&
        (!lateOnly || isLate(x)) &&
        (!owedOnly || happened(x)) &&
        (!profitOnly || notAhead(x)) &&
        (!inOnly || sameValue(x[paidBox.key], true)) &&
        inSpan(x, moneyIn || inOnly),
    );
    if (t.sum) {
      const f = fields.find((x) => x.key === t.sum);
      const s = picked.reduce((a, x) => a + num(x[t.sum!]), 0);
      return moneyTotal(t, f) ? money(s) : s.toLocaleString();
    }
    return picked.length.toLocaleString();
  };

  // Picking a choice in the form ("60-minute walk") fills the money fields still empty from the
  // last entry with that choice: its price and fee are known (review 109 retyped $35 and $4).
  const fillFrom = (d: Record<string, unknown>, k: string, v: unknown): Record<string, unknown> => {
    const next = { ...d, [k]: v };
    const f = fields.find((x) => x.key === k);
    if (f?.type !== "select" || v === "" || v == null) return next;
    const last = [...rows].filter((r) => sameValue(r[k], v)).sort((a, b) => num(b.createdAt) - num(a.createdAt))[0];
    if (!last) return next;
    for (const m of fields) {
      if (m.compute || (m.type !== "money" && m.type !== "number")) continue;
      // What was paid differs per visit; only what it costs carries over.
      if (/paid|deposit|tip|owed|balance|taken/i.test(`${m.key} ${m.label}`)) continue;
      if (next[m.key] !== "" && next[m.key] != null) continue;
      if (last[m.key] === "" || last[m.key] == null || num(last[m.key]) === 0) continue;
      next[m.key] = String(last[m.key]);
    }
    return next;
  };
  // An amount paid that covers the price ticks Paid (review 109: $35 of $35 saved "not paid").
  const paidInFull = (clean: Record<string, unknown>) => {
    const box = fields.find(
      (f) => f.type === "checkbox" && /\bpaid\b/i.test(`${f.key} ${f.label}`) && !/unpaid|pack/i.test(`${f.key} ${f.label}`),
    );
    const amount = fields.find(
      (f) => !f.compute && f.type === "money" && /paid/i.test(`${f.key} ${f.label}`) && !/deposit|unpaid/i.test(`${f.key} ${f.label}`),
    );
    const price = fields.find(
      (f) =>
        !f.compute &&
        f.type === "money" &&
        /price|rate|charge|total|cost of/i.test(`${f.key} ${f.label}`) &&
        !/paid|deposit|fee/i.test(`${f.key} ${f.label}`),
    );
    if (!box || !amount || !price || clean[box.key] === true) return;
    const p = num(clean[price.key]);
    if (p > 0 && num(clean[amount.key]) >= p) {
      clean[box.key] = true;
      Object.assign(clean, stampFor(box, true, clean, fields));
    }
  };

  // The list first, the form behind "+ Add" (open by itself only while the list is empty).
  const [adding, setAdding] = useState(() => list.items.length === 0);
  const add = () => {
    const missing = missingIn(draft);
    if (missing) return setError(`Add the ${rowLabel(missing).toLowerCase()} first${neededFor(missing)}.`);
    const clean = Object.fromEntries(
      fields.map((f) => [f.key, f.type === "money" || f.type === "number" ? (draft[f.key] === "" ? "" : num(draft[f.key])) : draft[f.key]]),
    );
    for (const f of fields) if (f.type === "checkbox" && clean[f.key] === true) Object.assign(clean, stampFor(f, true, clean, fields));
    paidInFull(clean);
    list.add(clean);
    setDraft(blank());
    setError("");
    setAdding(false);
  };

  // Editing a row in place: the same fields as adding, saved over that row.
  const [editing, setEditing] = useState<string | null>(null);
  const [edit, setEdit] = useState<Record<string, unknown>>({});
  // The last change made right on a row, for a few seconds, with a way back: Remove used to
  // delete with no undo (review 106), and a status or price picked by a stray tap saved silently
  // (review 108).
  const [undo, setUndo] = useState<{ text: string; run: () => void } | null>(null);
  useEffect(() => {
    if (!undo) return;
    const t = setTimeout(() => setUndo(null), 8000);
    return () => clearTimeout(t);
  }, [undo]);
  const changeRow = (x: Item, patch: Record<string, unknown>, what: string) => {
    const before: Record<string, unknown> = {};
    for (const k of Object.keys(patch)) before[k] = x[k];
    list.update(x.id, patch);
    const who = String(x[main.key] ?? "") || `the ${itemName}`;
    setUndo({ text: `${who}: ${what}.`, run: () => list.update(x.id, before) });
  };
  const save = () => {
    if (!editing) return;
    const missing = missingIn(edit);
    if (missing) return setError(`Add the ${rowLabel(missing).toLowerCase()} first${neededFor(missing)}.`);
    const clean = Object.fromEntries(
      fields
        .filter((f) => !f.compute)
        .map((f) => [
          f.key,
          f.type === "money" || f.type === "number"
            ? edit[f.key] === "" || edit[f.key] === undefined
              ? ""
              : num(edit[f.key])
            : edit[f.key],
        ]),
    );
    // Ticked or unticked in the form: the matching date follows, as it does from the card.
    const before: Record<string, unknown> = rows.find((r) => r.id === editing) ?? {};
    for (const f of fields)
      if (f.type === "checkbox" && !!clean[f.key] !== !!before[f.key])
        Object.assign(clean, stampFor(f, !!clean[f.key], { ...before, ...clean }, fields));
    paidInFull(clean);
    list.update(editing, clean);
    setEditing(null);
    setError("");
  };

  // "Date paid" beside a "Paid" tick fills itself in: adding a row never asks for it.
  const stampDate = (f: FieldDef) =>
    f.type === "date" &&
    fields.some((c) => {
      if (c.type !== "checkbox") return false;
      const w = /paid|sent|done|completed|delivered|signed|shipped|returned/i.exec(`${c.key} ${c.label}`)?.[0];
      return !!w && new RegExp(w, "i").test(`${f.key} ${f.label}`);
    });
  // One form layout for adding and editing: an even grid, ticks beside their label.
  const formFields = (value: Record<string, unknown>, set: (k: string, v: unknown) => void, onEnter: () => void, skipStamps: boolean) => (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] items-end gap-x-2.5 gap-y-3">
      {fields
        .filter((f) => !f.compute && !(skipStamps && stampDate(f)))
        .map((f) =>
          f.type === "checkbox" ? (
            <label key={f.key} className="flex h-9 cursor-pointer items-center gap-2 text-[13px] text-ink [@media(pointer:coarse)]:h-11">
              <input
                type="checkbox"
                className="size-5 accent-[var(--k-accent)]"
                checked={!!value[f.key]}
                onChange={(e) => set(f.key, e.target.checked)}
              />
              {f.label}
            </label>
          ) : (
            <Field key={f.key} label={f.label} className={f.type === "note" ? "col-span-full" : "min-w-0"}>
              {control(f, value[f.key], (v) => set(f.key, v), onEnter)}
            </Field>
          ),
        )}
    </div>
  );

  const control = (f: FieldDef, value: unknown, set: (v: unknown) => void, onEnter: () => void = add) => {
    if (f.type === "select")
      return <Select options={f.options ?? []} label={f.label ?? f.key} value={String(value ?? "")} placeholder="Choose…" onChange={set} />;
    if (f.type === "checkbox")
      return <input type="checkbox" className="size-5" checked={!!value} onChange={(e) => set(e.target.checked)} />;
    if (f.type === "note")
      return <TextArea value={String(value ?? "")} placeholder={f.placeholder} onChange={(e) => set(e.target.value)} />;
    if (isTimeField(f)) {
      const m = minutesOf(value);
      const v = m == null ? "" : `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
      return <Input type="time" value={v} onChange={(e) => set(e.target.value)} onKeyDown={(e) => e.key === "Enter" && onEnter()} />;
    }
    return (
      <Input
        type={f.type === "date" ? "date" : "text"}
        inputMode={f.type === "number" || f.type === "money" ? "decimal" : undefined}
        placeholder={f.placeholder ?? (f.type === "money" ? "0.00" : "")}
        value={String(value ?? "")}
        onChange={(e) => set(e.target.value)}
        onKeyDown={(e) => e.key === "Enter" && onEnter()}
      />
    );
  };

  // An app that tracks money and whether it's paid always shows what's still unpaid,
  // even when it was built without totals.
  const shownTotals = useMemo((): TotalDef[] => {
    if (totals.length > 0) return totals;
    const amount =
      fields.find((f) => f.type === "money" && f.compute) ??
      fields.find((f) => f.type === "money" && /amount|total|price|fee|owed|due/i.test(`${f.key} ${f.label}`));
    const paidBox = fields.find((f) => f.type === "checkbox" && /paid/i.test(`${f.key} ${f.label}`));
    if (!amount || !paidBox) return [];
    return [{ label: "Unpaid", sum: amount.key, where: { [paidBox.key]: false }, tone: "accent" }];
  }, [totals, fields]);

  // A money total over entries from more than one month says so: "Taken in $410" beside a
  // this-month widget showing $360 read as a mistake. Owed and late are always "now".
  const months = useMemo(() => {
    const d = fields.find((f) => f.type === "date");
    if (!d) return 0;
    return new Set(rows.map((x) => String(x[d.key] ?? "").slice(0, 7)).filter((m) => /^\d{4}-\d{2}$/.test(m))).size;
  }, [rows, fields]);
  const periodHint = (t: TotalDef) =>
    months > 1 &&
    t.sum &&
    fields.find((f) => f.key === t.sum)?.type === "money" &&
    !/\b(owed|owing|unpaid|outstanding|to collect|late|overdue|past due|month|week|year|today|all.?time)\b|\d{4}/i.test(t.label)
      ? "All time"
      : undefined;
  // A row's one number on the right, as a list on iPad shows it: what's still owed, in the
  // accent, or else what the entry comes to (review 110: a wall of 12 grey pairs, no total).
  const owedField = fields.find((f) => (f.type === "money" || !!f.compute) && isOwedKey(`${f.key} ${f.label ?? ""}`));
  const totalField =
    fields.find(
      (f) => f.type === "money" && /\b(total|grand total|amount due|job total|order total)\b/i.test(`${f.key} ${f.label ?? ""}`),
    ) ??
    fields.find(
      (f) =>
        f.type === "money" &&
        !f.compute &&
        /price|rate|charge|amount/i.test(`${f.key} ${f.label ?? ""}`) &&
        !/paid|deposit|fee|cost|tip|owed|balance|profit/i.test(`${f.key} ${f.label ?? ""}`),
    );
  const headline = (x: Record<string, unknown>) => {
    const owed = owedField ? num(x[owedField.key]) : 0;
    if (owedField && owed > 0 && !isCancelled(x)) return { value: owed, label: "owed", owed: true };
    if (totalField && x[totalField.key] !== "" && x[totalField.key] != null && num(x[totalField.key]) > 0)
      return {
        value: num(x[totalField.key]),
        label: owedField && !isCancelled(x) && settledRow(x, owed) ? "paid in full" : rowLabel(totalField).toLowerCase(),
        owed: false,
      };
    return null;
  };
  // "Paid by" with nothing picked on a row not paid yet is not a missing value: it's hidden.
  const paidHow = (f: FieldDef) => /paid by|payment method|method|paid with|how (they )?paid/i.test(`${f.key} ${f.label ?? ""}`);
  // The details under a row's name: dates first, then words, then numbers and money; $0 and
  // the headline amount left out.
  const rowDetails = (x: Record<string, unknown>) => {
    const rank = (f: FieldDef) => (f.type === "date" ? 0 : f.type === "money" ? 3 : f.type === "number" ? 2 : 1);
    return fields
      .filter(
        (f) =>
          f !== main &&
          f.type !== "select" &&
          f.type !== "checkbox" &&
          x[f.key] !== "" &&
          x[f.key] !== undefined &&
          x[f.key] !== null &&
          !(f.type === "money" && num(x[f.key]) === 0) &&
          !(headline(x) && (f === owedField || (f === totalField && !headline(x)?.owed))),
      )
      .sort((a, b) => rank(a) - rank(b));
  };
  // A Profit total that counts work not paid for yet says so: beside "Taken in" it read as a
  // mistake (review 110: Profit $345 with $225 taken in, and two other profits elsewhere).
  const profitHint = (t: TotalDef) =>
    /profit|margin/i.test(`${t.label} ${t.sum ?? ""}`) && rows.some((x) => !isCancelled(x) && !owesNothingShown(x, fields))
      ? "Includes unpaid work"
      : undefined;
  return (
    <App title={title} subtitle={subtitle} actions={actions}>
      {shownTotals.length > 0 && (
        <Stats>
          {shownTotals.map((t) => (
            <Stat
              key={t.label}
              label={t.label}
              value={totalValue(t)}
              // Nothing late reads calm, not alarm-orange "$0.00".
              tone={/^\$?0(\.00)?$/.test(totalValue(t)) ? undefined : t.tone}
              hint={periodHint(t) ?? profitHint(t)}
            />
          ))}
        </Stats>
      )}
      {!adding ? (
        <div className="mb-3">
          <Button variant="primary" onClick={() => setAdding(true)}>
            + Add {itemName}
          </Button>
        </div>
      ) : (
        <Section title={`Add ${itemName}`}>
          {formFields(draft, (k, v) => setDraft((d) => fillFrom(d, k, v)), add, true)}
          {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
          <div className="mt-3 flex justify-end gap-2">
            {list.items.length > 0 && (
              <Button
                variant="ghost"
                onClick={() => {
                  setAdding(false);
                  setError("");
                }}
              >
                Cancel
              </Button>
            )}
            <Button variant="primary" onClick={add}>
              Add {itemName}
            </Button>
          </div>
        </Section>
      )}
      <Section
        title={`${shown.length} ${shown.length === 1 ? itemName : plural(itemName)}`}
        action={
          filterField || lateCount > 0 ? (
            <Tabs
              value={filter}
              onChange={setFilter}
              options={["All", ...(lateCount > 0 ? ["Late"] : []), ...(filterField?.options ?? [])]}
            />
          ) : undefined
        }
      >
        {undo && (
          // Pinned to the bottom of the window, so it shows wherever the change was made
          // (review 109: it sat at the top of a long list, out of sight).
          <div
            role="status"
            className="fixed inset-x-4 bottom-4 z-50 mx-auto flex max-w-md items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2 text-[13px] text-ink shadow-[0_8px_30px_rgb(0_0_0/0.35)]"
          >
            <span className="min-w-0 flex-1 truncate">{undo.text}</span>
            <Button
              variant="ghost"
              onClick={() => {
                undo.run();
                setUndo(null);
              }}
            >
              Undo
            </Button>
          </div>
        )}
        {shown.length === 0 ? (
          <Empty
            title={list.items.length ? `Nothing ${filter.toLowerCase()} yet` : `No ${plural(itemName)} yet`}
            hint={list.items.length ? undefined : `Add your first ${itemName} above.`}
          />
        ) : (
          // Room under the last row while the Undo bar is up, so it never covers it (review 111).
          <ul className={`divide-y divide-white/[0.06] ${undo ? "pb-16" : ""}`}>
            {shown.map((x) =>
              editing === x.id ? (
                <li key={x.id} className="py-3" aria-label={`Edit ${String(x[main.key] ?? itemName)}`}>
                  {formFields(edit, (k, v) => setEdit((d) => ({ ...d, [k]: v })), save, false)}
                  {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
                  <div className="mt-3 flex justify-end gap-2">
                    <Button
                      variant="ghost"
                      onClick={() => {
                        setEditing(null);
                        setError("");
                      }}
                    >
                      Cancel
                    </Button>
                    <Button variant="primary" onClick={save}>
                      Save
                    </Button>
                  </div>
                </li>
              ) : (
                <li key={x.id} className="flex flex-wrap items-center gap-x-4 gap-y-1.5 py-2.5">
                  <div className="min-w-[160px] flex-1">
                    <div className="flex items-center gap-2 text-[14px] text-ink">
                      {fieldValue(main, x[main.key])}
                      {isLate(x) && <span className="rounded-full bg-danger/15 px-2 py-px text-[11px] font-medium text-danger">Late</span>}
                    </div>
                    <div className="mt-0.5 flex flex-wrap gap-x-3 text-[12px] text-mute">
                      {(() => {
                        const details = rowDetails(x);
                        return (
                          <>
                            {details.slice(0, 6).map((f) => (
                              <span key={f.key}>
                                <span className="text-faint">{rowLabel(f)}</span> {fieldValue(f, x[f.key])}
                              </span>
                            ))}
                            {details.length > 6 && <span className="text-faint">+{details.length - 6} more in Edit</span>}
                          </>
                        );
                      })()}
                    </div>
                  </div>
                  {(() => {
                    const h = headline(x);
                    return h ? (
                      <div className="shrink-0 text-right tabular-nums">
                        <div className={`text-[15px] font-medium ${h.owed ? "text-accent" : "text-ink"}`}>{money(h.value)}</div>
                        <div className="text-[12px] text-faint">{h.label}</div>
                      </div>
                    ) : null;
                  })()}
                  {fields
                    .filter((f) => f.type === "select" && !(paidHow(f) && String(x[f.key] ?? "") === "" && !owesNothingShown(x, fields)))
                    .map((f) => (
                      // Wide enough for its longest choice ("Whiteboard subscription" was cut off, review 88).
                      <div
                        key={f.key}
                        className="w-[140px] max-w-full shrink-0"
                        style={{ width: `${Math.min(30, Math.max(12, ...(f.options ?? []).map((o) => String(o).length + 6)))}ch` }}
                      >
                        <Select
                          options={f.options ?? []}
                          label={f.label ?? f.key}
                          value={String(x[f.key] ?? "")}
                          // Not set yet shows as not set, never as the first choice.
                          placeholder={String(x[f.key] ?? "") === "" ? f.label : undefined}
                          onChange={(v) => changeRow(x, { [f.key]: v }, `${f.label ?? f.key} set to ${v}`)}
                        />
                      </div>
                    ))}
                  {fields
                    .filter((f) => f.type === "checkbox")
                    .map((f) => {
                      const on = x[f.key] === true || sameValue(x[f.key], true);
                      // "Amount paid $25 · Owed $0" under a "Not paid" badge, or a $0 lesson a
                      // monthly plan covers marked "Not paid" (review 95): nothing is owed on it.
                      const nothingOwed = !on && /\bpaid\b/i.test(rowLabel(f)) && owesNothingShown(x, fields);
                      return (
                        <button
                          key={f.key}
                          type="button"
                          aria-pressed={on}
                          onClick={() =>
                            changeRow(
                              x,
                              { [f.key]: !on, ...stampFor(f, !on, x, fields) },
                              on ? `marked ${offLabel(rowLabel(f)).toLowerCase()}` : `marked ${rowLabel(f).toLowerCase()}`,
                            )
                          }
                          // Same width on or off, so rows line up (review 88).
                          style={{ minWidth: `${Math.max(rowLabel(f).length, offLabel(rowLabel(f)).length) + 4}ch` }}
                          className={`rounded-full px-2.5 py-1 text-center text-[12px] font-medium transition-colors ${
                            on ? "bg-accent/15 text-accent" : "bg-white/[0.06] text-mute hover:text-ink"
                          }`}
                        >
                          {on ? rowLabel(f) : nothingOwed ? "Nothing owed" : offLabel(rowLabel(f))}
                        </button>
                      );
                    })}
                  <div className="ml-auto flex shrink-0 items-center gap-1">
                    <Button
                      variant="ghost"
                      aria-label="Edit"
                      onClick={() => {
                        setEdit({ ...list.items.find((i) => i.id === x.id) });
                        setEditing(x.id);
                      }}
                    >
                      Edit
                    </Button>
                    <Button
                      variant="ghost"
                      aria-label="Remove"
                      onClick={() => {
                        const at = list.items.findIndex((i) => i.id === x.id);
                        if (at >= 0) {
                          const item = list.items[at]!;
                          const who = String(item[main.key] ?? "") || `the ${itemName}`;
                          setUndo({ text: `Removed ${who}.`, run: () => list.restore(item, at) });
                        }
                        list.remove(x.id);
                      }}
                    >
                      Remove
                    </Button>
                  </div>
                </li>
              ),
            )}
          </ul>
        )}
      </Section>
    </App>
  );
}
