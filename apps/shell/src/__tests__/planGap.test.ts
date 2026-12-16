import { describe, expect, it } from "vitest";
import { builtSteps, planGap, setupFinished, setupProgress } from "../lib/planGap";

const plan = {
  role: "assistant",
  content:
    "1. Bookings app with price, deposit, paid\n2. Expenses app\n3. Taken in widget\n4. Owed widget\n5. Weekly routine Friday 9 AM\n\n**Build it?**",
};
const did = (names: string[]) => ({ role: "assistant", content: "Built.", tools: names.map((name) => ({ name, status: "done" })) });

describe("planGap (review 164: 'ready' with 1 of 4 widgets)", () => {
  it("counts the widgets and routines still to build", () => {
    expect(planGap([plan, did(["create_app", "create_app", "create_widget"])])).toEqual({ widgets: 1, routines: 1 });
  });
  it("is empty once everything in the plan is built", () => {
    expect(planGap([plan, did(["create_app", "create_widget", "create_widget", "schedule_routine"])])).toEqual({ widgets: 0, routines: 0 });
  });
  it("is empty with no plan", () => {
    expect(planGap([did(["create_widget"])])).toEqual({ widgets: 0, routines: 0 });
  });
});

describe("setupProgress (the partial-setup card reads as progress, not a failure)", () => {
  const zapier = "https://mcp.zapier.com/authorize?response_type=code&client_id=k_1&redirect_uri=https%3A%2F%2Fkestrel.sh%2Fcb&state=a_b";
  const plan4 = {
    role: "assistant",
    content:
      "1. **Card Inventory** app\n2. Profit widget on Home\n3. Friday routine: weekly recap\n4. Connect Zapier for eBay orders\n\nBuild it?",
  };
  it("counts what's built and names what's left, with the service waiting on a sign-in", async () => {
    const { setupProgress } = await import("../lib/planGap");
    const p = setupProgress([
      plan4,
      did(["create_app", "create_widget", "schedule_routine"]),
      { role: "assistant", content: `Zapier needs you to sign in: [Connect Zapier](${zapier})` },
    ]);
    expect(p.total).toBe(4);
    expect(p.done).toBe(3);
    expect(p.left).toEqual(["Connect Zapier for eBay orders"]);
    expect(p.signIn).toEqual({ name: "Zapier", url: zapier });
  });
  it("reads a step by its name, not by an app mentioned in its description", async () => {
    const { setupProgress } = await import("../lib/planGap");
    const plan = {
      role: "assistant",
      content:
        "1. **TCG Shop space** — holds the app, widget and routine\n2. **Card Inventory app** — fields for name and status\n3. **To-ship widget** — count of Sold cards\n4. **Ship-day routine** — reads the Inventory app\n\nBuild it?",
    };
    const p = setupProgress([plan, did(["create_realm", "create_app", "create_widget", "schedule_routine"])]);
    expect(p).toMatchObject({ total: 4, done: 4, left: [] });
  });
  it("leaves an optional step out, but not a step with an optional field", async () => {
    const { setupProgress } = await import("../lib/planGap");
    const plan = {
      role: "assistant",
      content:
        "1. **Card Inventory app** — fields: name, notes (optional)\n2. **Stats widget** — counts\n3. **Zapier connector** — optional; connects eBay\n4. Slack (optional) for alerts\n\nBuild it?",
    };
    expect(setupProgress([plan, did(["create_app", "create_widget"])])).toMatchObject({ total: 2, done: 2, left: [] });
    expect(setupProgress([plan, did(["create_widget"])])).toMatchObject({ total: 2, done: 1 });
  });
  it("lists every step not built yet, in plan order", async () => {
    const { setupProgress } = await import("../lib/planGap");
    const p = setupProgress([plan4, did(["create_app"])]);
    expect(p).toMatchObject({ total: 4, done: 1, signIn: null });
    expect(p.left).toEqual(["Profit widget on Home", "Friday routine: weekly recap", "Connect Zapier for eBay orders"]);
  });
  it("drops the sign-in once the service is connected", async () => {
    const { setupProgress } = await import("../lib/planGap");
    const p = setupProgress([
      plan4,
      { role: "assistant", content: `Sign in: ${zapier}` },
      did(["create_app", "create_widget", "schedule_routine", "connect_service"]),
    ]);
    expect(p).toMatchObject({ total: 4, done: 4, left: [], signIn: null });
  });
  it("counts a step named twice once, and skips optional and already-applied steps", async () => {
    const { setupProgress } = await import("../lib/planGap");
    const twice = {
      role: "assistant",
      content: [
        "1. Appearance: Dark theme with green accent (#008000) — already applied.",
        "2. Optional: Connect eBay/Whatnot via Zapier later to import orders",
        "3. Card Inventory app: track cards",
        "4. To Ship widget: count of sold cards",
        "5. Ship day routine: Mon, Wed, Fri at 9:00",
        "6. Appearance: Dark theme with green accent (#008000)",
        "7. Card Inventory app: Track Pokemon cards with fields",
        "8. To Ship widget: Shows count of cards with status Sold",
        "9. Optional: Connect eBay/Whatnot via Zapier later for order imports",
      ].join("\n"),
    };
    const p = setupProgress([twice, did(["set_appearance", "create_app", "create_widget", "schedule_routine"])]);
    expect(p).toMatchObject({ total: 3, done: 3, left: [] });
  });
  it("still lists a look the plan calls already set when nothing set it", async () => {
    const { setupProgress } = await import("../lib/planGap");
    const plan = {
      role: "assistant",
      content: "1. Inventory app: track cards\n2. Dark look with green accent — Already set.",
    };
    const p = setupProgress([plan, did(["create_app"])]);
    expect(p).toMatchObject({ total: 2, done: 1, left: ["Dark look with green accent."] });
  });
  it("counts one sign-in and one routine once, however the plan words them (live check)", async () => {
    const { setupProgress } = await import("../lib/planGap");
    const plan = {
      role: "assistant",
      content: [
        "1. Appearance \u2014 Dark forest look with green accent",
        "2. App \u2014 Card Inventory: card name, platform, status",
        "3. Widget \u2014 To Ship: count of cards to ship",
        "4. Connector \u2013 eBay/Whatnot order import: connects via Zapier so you can import new orders",
        "5. Routine \u2014 Ship-day reminder (Mon, Wed, Fri at 10:00 AM)",
        "6. Routine \u2013 Ship-day reminder: runs Mon, Wed and Fri at 10:00 AM",
        "7. Connector \u2013 eBay/Whatnot import: via Zapier so new orders can be added",
      ].join("\n"),
    };
    const zapier = { role: "assistant", content: "Zapier: [Sign in](https://mcp.zapier.com/oauth/authorize?client_id=a&redirect_uri=b)" };
    const p = setupProgress([plan, did(["set_appearance", "create_app", "create_widget", "schedule_routine"]), zapier]);
    expect(p).toMatchObject({ total: 5, done: 4 });
    expect(p.left).toEqual(["Connector \u2013 eBay/Whatnot order import: connects via Zapier so you can import new orders"]);
  });
  it("counts a Remember line as a memory step, not a second routine (live check)", async () => {
    const { setupProgress } = await import("../lib/planGap");
    const plan = {
      role: "assistant",
      content:
        "1. Schedule a routine \u2014 ship reminder Mon, Wed, Fri\n2. Remember your ship days \u2014 Mon, Wed, Fri (saved so the routine can reference them)",
    };
    expect(setupProgress([plan, did(["schedule_routine", "remember"])])).toMatchObject({ total: 2, done: 2, left: [] });
  });
  it("leaves out a space Kestrel refused to make (live check)", async () => {
    const { setupProgress } = await import("../lib/planGap");
    const plan = {
      role: "assistant",
      content: '1. Create realm "TCG Seller" \u2014 a separate space\n2. Card Inventory app \u2014 cards',
    };
    const refused = { role: "assistant", content: "", tools: [{ name: "create_realm", status: "error" }] };
    expect(setupProgress([plan, refused, did(["create_app"])])).toMatchObject({ total: 1, done: 1, left: [] });
  });

  it("counts one app named with and without the word app", async () => {
    const { setupProgress } = await import("../lib/planGap");
    const plan = {
      role: "assistant",
      content:
        "1. **Card Inventory** — tracker for your cards\n2. To Ship widget — what ships next\n3. **Card Inventory app**: Tracker with fields: Card name, Price",
    };
    expect(setupProgress([plan, did(["create_app", "create_widget"])])).toMatchObject({ total: 2, done: 2, left: [] });
  });
});

describe("builtSteps", () => {
  it("leaves out a finished look-only step", () => {
    const steps = builtSteps([
      { name: "create_app", risk: "create", status: "done" },
      { name: "read_app", risk: "read", status: "done" },
      { name: "read_app", risk: "read", status: "error" },
      { name: "propose_rule", risk: "read", status: "done" },
    ]);
    expect(steps?.map((t) => `${t.name}:${t.status}`)).toEqual(["create_app:done", "propose_rule:done"]);
  });
});

describe("setupProgress reworded steps", () => {
  it("counts a step said again with a verb, a hyphen or other look words once", () => {
    const content = [
      "1. Look — Dark look, green accent",
      "2. Card Inventory app — fields: name, price",
      "3. Ship-day routine — Mon/Wed/Fri at 9:00",
      "4. Create Card Inventory app — Track each card",
      "5. Schedule ship-day routine — Runs every Mon",
      "6. Look — Dark palette, green accent",
    ].join("\n");
    const p = setupProgress([
      { role: "assistant", content },
      {
        role: "assistant",
        tools: [
          { name: "set_appearance", status: "done" },
          { name: "create_app", status: "done" },
          { name: "schedule_routine", status: "done" },
        ],
      },
    ]);
    expect(p).toMatchObject({ total: 3, done: 3, left: [] });
  });
});

describe("setupFinished", () => {
  it("is finished when every plan step matched a build", () => {
    expect(setupFinished({ total: 4, done: 4, left: [], signIn: null })).toBe(true);
    expect(setupFinished({ total: 4, done: 3, left: ["To ship widget"], signIn: null })).toBe(false);
    expect(setupFinished({ total: 0, done: 0, left: [], signIn: null })).toBe(false);
  });
});

describe("a step still to do", () => {
  it("doesn't say it's already applied", () => {
    const p = setupProgress([
      {
        role: "assistant",
        content:
          "1. **Card Inventory** app\n2. **Appearance**: Dark mode with forest palette and green accent — already applied\n\nBuild it?",
      },
      { role: "assistant", content: "Built.", tools: [{ name: "create_app", status: "done" }] },
    ]);
    expect(p.left).toEqual(["Appearance: Dark mode with forest palette and green accent"]);
  });
});
