import {
  BookOpen,
  CalendarDays,
  ChefHat,
  ShoppingBasket,
  Dumbbell,
  Hash,
  ListChecks,
  NotebookPen,
  Package,
  Receipt,
  Repeat,
  ShoppingBag,
  Truck,
  Users,
  Wallet,
  Wheat,
  Store,
  Coffee,
  Camera,
  Scissors,
  SprayCan,
  Home,
  PawPrint,
  Car,
  Wrench,
  Heart,
  PartyPopper,
  Briefcase,
  Brush,
  GraduationCap,
  Clock,
  Stethoscope,
  Hammer,
  Leaf,
  Flower2,
  Repeat2,
  type LucideIcon,
} from "lucide-react";

import { useShallow } from "zustand/react/shallow";
import { useForge } from "../stores/forgeStore";

/** Built apps wear their own look's color (the one accent), each a different depth of it. */
const DEPTHS = [82, 64, 92, 72, 56, 76];

const GLYPHS: [RegExp, LucideIcon][] = [
  [/ingredient|flour|bake|bakery|bread|pastr/i, Wheat],
  [/market|stall|fair|booth/i, Store],
  [/caf[eé]|coffee|wholesale/i, Coffee],
  [/wedding|bride|couple|engage/i, Heart],
  [/event|party|venue/i, PartyPopper],
  [/project|deadline|milestone|design/i, Briefcase],
  [/shoot|photo|gallery|gear|camera|lens|equipment/i, Camera],
  [/salon|groom|hair|barber/i, Scissors],
  [/student|pupil|tutor|school/i, GraduationCap],
  [/lesson|class|course/i, BookOpen],
  [/patient|clinic|therap|health/i, Stethoscope],
  [/flower|floral|florist|bouquet|bloom/i, Flower2],
  [/subscri|membership|recurring|retainer/i, Repeat2],
  [/garden|lawn|plant|landscap/i, Leaf],
  [/build|construct|contractor|renovat/i, Hammer],
  [/suppl|spray|chemical/i, SprayCan],
  [/clean|mop|maid/i, Brush],
  [/session|hours?\b|timesheet|time log/i, Clock],
  [/pet|dog|cat\b|walk/i, PawPrint],
  [/house|home|propert|rental/i, Home],
  [/grocer|shopping|market run|food shop/i, ShoppingBasket],
  [/car\b|vehicle|mileage|trip/i, Car],
  [/repair|job|maintenance|fix/i, Wrench],
  [/inventor|stock|items?\b|products?/i, Package],
  [/invoice|bill|receipt/i, Receipt],
  [/order|sale|shop|store/i, ShoppingBag],
  [/ship|deliver|parcel/i, Truck],
  [/budget|expense|money|spend|finance|wallet/i, Wallet],
  [/client|lead|contact|customer|crm|people/i, Users],
  [/calendar|schedule|plan|booking|appointment/i, CalendarDays],
  [/recipe|meal|cook|food/i, ChefHat],
  [/habit|streak|routine/i, Repeat],
  [/workout|fitness|gym|run\b/i, Dumbbell],
  [/book|read/i, BookOpen],
  [/note|journal|diary/i, NotebookPen],
  [/count|tally|score/i, Hash],
  [/task|todo|to-do|track|list|check/i, ListChecks],
];

function hash(s: string): number {
  let h = 0;
  for (const c of s) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return h;
}

/** An app you built gets its own mark: a glyph that fits its name (or its initials) on its own color. */
/** Glyphs that fit this name, best first. */
function fits(name: string, title: string): LucideIcon[] {
  return GLYPHS.filter(([re]) => re.test(`${title} ${name}`)).map(([, g]) => g);
}

/** Each app its own glyph: when two apps would share one (Lessons and Students), the one later
 *  by name takes its next fit, or its initials. */
function glyphFor(name: string, title: string, others: { name: string; title: string }[]): LucideIcon | undefined {
  const taken = new Set<LucideIcon>();
  for (const o of [...others].sort((a, b) => a.name.localeCompare(b.name))) {
    if (o.name === name) break;
    const g = fits(o.name, o.title).find((x) => !taken.has(x));
    if (g) taken.add(g);
  }
  return fits(name, title).find((x) => !taken.has(x));
}

export function AppMark({ name, title, size }: { name: string; title: string; size: number }) {
  const apps = useForge(useShallow((s) => s.apps.map((a) => `${a.name}\u0000${a.title}`)));
  const Icon = glyphFor(
    name,
    title,
    apps.map((k) => {
      const [n, t] = k.split("\u0000") as [string, string];
      return { name: n, title: t };
    }),
  );
  const bg = `color-mix(in oklab, var(--k-accent) ${DEPTHS[hash(name) % DEPTHS.length]}%, #141418)`;
  return (
    <span
      aria-hidden
      className="grid shrink-0 place-items-center rounded-[26%] text-white shadow-[inset_0_0_0_1px_rgb(255_255_255/0.14),inset_0_1px_0_rgb(255_255_255/0.18)]"
      style={{ width: size, height: size, background: bg }}
    >
      {Icon ? (
        <Icon style={{ width: size * 0.56, height: size * 0.56 }} strokeWidth={1.9} />
      ) : (
        <span className="font-semibold tracking-[-0.02em]" style={{ fontSize: size * 0.42 }}>
          {title
            .split(/\s+/)
            .slice(0, 2)
            .map((x) => x.charAt(0).toUpperCase())
            .join("")}
        </span>
      )}
    </span>
  );
}
