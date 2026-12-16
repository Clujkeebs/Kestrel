import { describe, expect, it } from "vitest";
import { asYou, planForDisplay, withoutColorCodes, withoutContextNote } from "../lib/plainText";

describe("finished setup summary", () => {
  it("drops a leftover next-step line and talks to the person", () => {
    const text =
      "**Now create the ship-day widget:**\n\n**All built. Here's what's now on their Home:**\n\n- App\n\nThey can ask next: \"List my cards\"";
    const out = planForDisplay(text);
    expect(out).not.toContain("Now create");
    expect(out).toContain("now on your Home");
    expect(out).toContain("You can ask next");
  });

  it("drops stacked 'Now creating' lines above plain sentences", () => {
    const text =
      '**Now creating the Card Inventory app:**\n\n**Now creating the "To ship" widget:**\n\nChanged the look.\nBuilt Card Inventory.';
    const out = planForDisplay(text);
    expect(out).not.toContain("Now creating");
    expect(out).toContain("Changed the look.");
  });

  it("drops a step it meant to take, left above the question", () => {
    const out = planForDisplay("Built Card Inventory.\n\n**Now offer to connect Stripe or import orders from an export:**\n\nBuild it?");
    expect(out).not.toContain("Now offer");
    expect(out).toContain("Build it?");
  });

  it("drops an aside about them copied from its notes", () => {
    const out = asYou(
      "Zapier: tap to sign in → [Sign in at mcp.zapier.com](https://mcp.zapier.com/x)?... (they sign in; after signing in they choose which apps' actions Kestrel may use at mcp.zapier.com — e.g. Gmail Find Email).",
    );
    expect(out).not.toContain("they sign in");
    expect(out).not.toContain("?...");
    expect(out).toContain("Zapier: tap to sign in");
    expect(asYou("Use promo code SAVE10 (they expire Friday)")).toBe("Use promo code SAVE10 (they expire Friday)");
  });

  it("drops why its own step was turned back", () => {
    expect(
      asYou(
        "Not built yet: the Taken in total (kept being refused — it adds up price, not paid; need a paid money field first). The app is live.",
      ),
    ).toBe("Not built yet: the Taken in total. The app is live.");
  });

  it("names a color it only gave as a code", () => {
    expect(withoutColorCodes("forest look, #059669 accent")).toBe("forest look, green accent");
    expect(withoutColorCodes("a `#FF5500` accent")).toBe("a orange accent");
    expect(withoutColorCodes("green accent (#008000)")).toBe("green accent");
  });

  it("drops a widget reading left after the summary", () => {
    const out = planForDisplay('You can ask: "Run ship day reminder".\n\nTo ship — $0.00');
    expect(out).toBe('You can ask: "Run ship day reminder".');
    expect(planForDisplay("Taken in this week:\n\n- Etsy — $40.00")).toContain("Etsy — $40.00");
  });

  it("leaves out setting names in the look line", () => {
    const out = planForDisplay("- **Appearance** — forest palette (dark look) with green accent, kestrel font, chat drawer.");
    expect(out).toContain("with green accent.");
    expect(out).not.toMatch(/kestrel font|chat drawer/);
  });

  it("keeps a sum but not the word compute", () => {
    expect(planForDisplay("buyer, profit (compute: price minus cost).")).toContain("profit (price minus cost).");
  });

  it("drops a second recap after the finished summary", () => {
    const text =
      'All set.\n\n- Created **Card Inventory** app\n- Created **To ship** widget\n\n**Here\'s your setup:**\n\n1. Card Inventory app\n2. To ship widget\n\nAsk me for: "Add a card".';
    const out = planForDisplay(text);
    expect(out).not.toContain("Here's your setup");
    expect(out).toContain("Ask me for");
    expect(out).toContain("All set.");
  });

  it("keeps a plan that is only a plan", () => {
    const text = "Here's your setup:\n\n1. App\n2. Widget\n\nBuild it?";
    expect(planForDisplay(text)).toContain("Here's your setup");
  });

  it("keeps a next-step line that has a list under it", () => {
    const text = "Now create these:\n\n- A widget\n- A routine";
    expect(planForDisplay(text)).toContain("Now create these:");
  });

  it("talks to them, not about them", () => {
    const out = planForDisplay(
      "All set.\n\nThree things they can ask for next:\n\n- Add a card\n\nA payments widget if they take payments; I'll email buyers when they pay.",
    );
    expect(out).toContain("Three things you can ask for next:");
    expect(out).toContain("if you take payments");
    expect(out).toContain("when they pay");
  });

  it("drops an idle 'what else' question after everything was built", async () => {
    const { withoutIdleAsk } = await import("../lib/plainText");
    const done = "Here's what's set up:\n\n- **App**: Card Inventory\n\nWhat else from the plan would you like built next?";
    expect(planForDisplay(done)).not.toContain("What else");
    expect(withoutIdleAsk(done)).not.toMatch(/\?/);
    const plan = "Here's the plan:\n\n1. App\n\nWhat else would you like me to add?";
    expect(withoutIdleAsk(plan)).toContain("What else");
  });

  it("drops 'Now the X — …:' lines with nothing under them", () => {
    const out = planForDisplay(
      "Now the To ship widget — shows Sold cards:\n\nNow the ship-day routine — runs each ship morning:\n\n**All set. Here's what's built:**\n\n- App",
    );
    expect(out).not.toContain("Now the");
    expect(out).toContain("All set");
  });

  it("says 'you're listing' for their own cards", () => {
    expect(planForDisplay("All set.\n\n- Price a card they're listing")).toContain("a card you're listing");
  });

  it("drops setting names in brackets and says 'prompts you'", () => {
    const out = planForDisplay(
      "All set.\n\n- Appearance: dark look with green accent (palette dark, accent)\n- Routine: prompts them to review Sold cards",
    );
    expect(out).toContain("dark look with green accent\n");
    expect(out).toContain("prompts you to review");
  });

  it("drops 'isn't built yet' for a widget whose step finished, keeps it for one that failed", async () => {
    const { withoutFalseNotBuilt } = await import("../lib/plainText");
    const text = "All set. The To ship widget isn't built yet — you can ask for it again. Enjoy.";
    const done = [{ name: "create_widget", summary: "Build desktop widget ToShip", status: "done" }];
    expect(withoutFalseNotBuilt(text, done)).toBe("All set. Enjoy.");
    const failed = [{ name: "create_widget", summary: "Build desktop widget ToShip", status: "error" }];
    expect(withoutFalseNotBuilt(text, failed)).toBe(text);
    const other = [{ name: "create_widget", summary: "Build desktop widget Profit", status: "done" }];
    expect(withoutFalseNotBuilt(text, other)).toBe(text);
  });
  it("drops a 'Name app — Not yet built' line once that app saved", async () => {
    const { withoutFalseNotBuilt } = await import("../lib/plainText");
    const text = "Done:\n- **Card Inventory app** — Not yet built (the totals keep being refused)\n- Routine set\n";
    const done = [{ name: "create_app", summary: "Build app CardInventory", status: "done" }];
    expect(withoutFalseNotBuilt(text, done)).toBe("Done:\n- Routine set\n");
    expect(withoutFalseNotBuilt(text, [])).toBe(text);
  });
  it("says you can finish sign-in", () => {
    expect(planForDisplay("They can finish sign-in later.")).toContain("You can finish sign-in");
    expect(planForDisplay("After signing in they'll turn on eBay actions.")).toContain("you'll turn on");
    expect(planForDisplay("4. **Dark look with green accent** — obsidian palette, accent")).not.toContain("palette");
  });
  it("cleans the live-check setup summary of Dec 16", () => {
    const out = planForDisplay(
      'All set.\n\n- **"To ship" widget** — shows how many sold cards wait (count from the app). - **Dark look with green accent** (dark palette, accent).\n\n**In their words:** "On your Home: Card Inventory app."\n\nThey can start adding cards right away. Each card they enter shows up; you can add entries as they list cards. Applied dark look (obsidian palette,).',
    );
    expect(out).not.toMatch(/palette|In their words|they/i);
    expect(out).toContain("\n- **Dark look with green accent**");
    expect(out).toContain("You can start adding cards");
    expect(out).toContain("Each card you enter");
    expect(out).toContain("as you list cards");
  });
  it("shows one plan heading and no empty brackets", () => {
    const out = planForDisplay(
      "**Here's your setup plan for TCG Shipper:**\n\n**Here's your complete setup plan for TCG Shipper:**\n\n1. **Appearance**: Dark look with green accent (`#008000`).\n\nBuild it?",
    );
    expect(out.match(/Here's your/g)).toHaveLength(1);
    expect(out).toContain("complete setup plan");
    expect(out).toContain("Dark look with green accent.");
  });
  it("talks to the owner in the side chat too", () => {
    const out = asYou("The app is ready for them to start adding cards. They can ask to add the total. If they want it, they can say so.");
    expect(out).toContain("ready for you to start");
    expect(out).toContain("You can ask to add");
    expect(out).toContain("If you want it, you can say so");
    expect(asYou("Buyers pay when they get the card.")).toContain("when they get");
    expect(asYou("Zapier import waits until they sign in.")).toContain("until you sign in");
    expect(asYou("- **Dark look with green accent** — palette obsidian, accent")).toBe("- **Dark look with green accent**");
  });
  it("talks to the owner about their screen", () => {
    const out = planForDisplay("All built.\n\n**On their screen now**: Dark look.\n\nWhat to ask for next: add some cards.");
    expect(out).toContain("On your screen now");
    expect(out).toContain("What you can ask for next:");
  });
  it("drops a setting name after a dash", () => {
    expect(planForDisplay("All set.\n\n1. **Dark look with green accent** — palette dark, accent (live)")).not.toContain("palette");
  });
  it("keeps one item per line and drops the prompt's words and tool arguments (live check)", () => {
    const raw =
      'Here\'s your setup plan, one short item per line:\n\n1. 2. **Inventory app** \u2014 Card Inventory\n2. **To ship widget** \u2014 Shows sold cards (next 7 days). 4. **Ship-day routine** \u2014 Runs Mon, Wed and Fri. Routine name: "Ship day", schedule: "days:mon,wed,fri:10:00".\n\nBuild it?';
    const out = asYou(raw);
    expect(out).toContain("Here's your setup plan:");
    expect(asYou('Not built yet: The "To ship" widget (the TSX code had import/render issues). Ask again later.')).toBe(
      'Not built yet: The "To ship" widget. Ask again later.',
    );
    expect(asYou("Use the coupon (promo code SAVE10) at checkout.")).toBe("Use the coupon (promo code SAVE10) at checkout.");
    expect(asYou("**Plan (one short list, specific to you):**\n\n1. Look")).toBe("**Plan:**\n\n1. Look");
    expect(out).toContain("\n2. **Inventory app**");
    expect(out).toContain("(next 7 days).\n4. **Ship-day routine**");
    expect(out).not.toContain("days:mon");
    expect(out).not.toContain("Routine name");
    expect(out).toContain("Runs Mon, Wed and Fri.");
  });
  it("names the look plainly and asks a plain question (live check Dec 16)", () => {
    const out = asYou("- **Appearance**: Dark forest palette with green accent\n\nAsk: anything else for your card selling setup?");
    expect(out).toContain("Dark forest look with green accent");
    expect(out).not.toContain("palette");
    expect(out).toContain("\n\nAnything else for your card selling setup?");
    expect(asYou("You can ask: add a card")).toBe("You can ask: add a card");
    expect(asYou("**Set up your TCG Shipper space. Here's the plan:**\n\n1. Look: dark")).toBe("**Here's the plan:**\n\n1. Look: dark");
    expect(asYou("- **Appearance** \u2013 Dark look with forest palette and green accent.")).toContain(
      "Dark forest look and green accent.",
    );
  });
  it("says On your Home once (live check Dec 16)", () => {
    const out = asYou("**All done. Here's what's on your Home:**\n\n**On your Home:**\n\n- **Card Inventory app**");
    expect(out).toBe("**All done. Here's what's on your Home:**\n\n- **Card Inventory app**");
    expect(asYou("Done.\n\n**On your Home:**\n- app")).toContain("On your Home:");
  });
  it("names one look, not two (live check Dec 16)", () => {
    expect(asYou("- **Appearance**: dark look, forest palette, green accent")).toBe("- **Appearance**: dark look, green accent");
  });
  it("talks to you about sign-in and what is left (live check Dec 16)", () => {
    const out = asYou(
      "Sign-in link ready — they tap it to connect eBay.\n\nCouldn't build it yet — the code keeps being rejected.\n\nAsk me or anything else they want to change.",
    );
    expect(out).toContain("you tap it to connect");
    expect(out).toContain("it keeps failing Kestrel's checks");
    expect(out).toContain("anything else you want to change");
    expect(out).not.toMatch(/\bthey\b/);
  });
});

describe("plan heading", () => {
  it("shows a heading said twice in a row once", () => {
    const out = planForDisplay("**Your setup plan:**\n\n**Your setup plan:**\n\n1. Look — Dark\n2. Card Inventory app\n\nBuild it?");
    expect(out.match(/Your setup plan:/g)).toHaveLength(1);
    expect(out).toContain("1. Look");
  });
});

describe("already, in a sentence", () => {
  it("keeps what's already set up", () => {
    expect(planForDisplay("Each of these works with what's already set up — no new connections needed.")).toContain(
      "what's already set up",
    );
    expect(planForDisplay("It uses what's already in place.")).toContain("what's already in place");
  });
  it("still drops a status note on a step", () => {
    expect(planForDisplay("1. Look — Dark, already set\n2. Card Inventory app")).not.toContain("already");
  });
});

describe("ask list", () => {
  it("says 'You can ask' once and words each item as a request", () => {
    const out = planForDisplay(
      "On your Home: Card Inventory.\n\nThree things to ask for next:\nYou can ask:\n\n1. To add a card to the Card Inventory\n2. To change a card's status\n3. To see the To Ship widget update",
    );
    expect(out).not.toContain("You can ask:");
    expect(out).toContain("1. Add a card to the Card Inventory");
    expect(out).toContain("3. See the To Ship widget update");
  });
  it("leaves other lists that start with To alone", () => {
    const out = planForDisplay("Your plan:\n\n1. To ship widget on Home");
    expect(out).toContain("1. To ship widget on Home");
  });
});

describe("sign-in link line", () => {
  it("drops a line that only repeats the Sign in link", () => {
    const out = planForDisplay(
      "Set up so far:\n\n- Card Inventory app\n\n**Zapier sign-in**: [Sign in at mcp.zapier.com](https://mcp.zapier.com/x/oauth)\n\nOnce you sign in, switch on the actions you want.",
    );
    expect(out).not.toContain("mcp.zapier.com/x");
    expect(out).not.toContain("Zapier sign-in");
    expect(out).toContain("Once you sign in, switch on the actions you want.");
    const aside = planForDisplay(
      "Zapier sign-in: [Sign in at mcp.zapier.com](https://mcp.zapier.com/a)?\u2026 (opens Zapier's page; they tap Sign in and come back here). After signing in, at mcp.zapier.com they choose which actions to switch on.\n\nOn your Home: Card Inventory app.",
    );
    expect(aside).not.toContain("Zapier sign-in");
    expect(aside).not.toContain("opens Zapier's page");
    expect(aside).toContain("After signing in, at mcp.zapier.com you choose which actions to switch on.");
    expect(aside).toContain("On your Home: Card Inventory app.");
  });
  it("keeps a sentence that has a link in it", () => {
    const out = planForDisplay("Connect eBay later from [Connectors](https://example.com/c) if you want order lookups.");
    expect(out).toContain("if you want order lookups");
    const built = planForDisplay("Built them. Zapier needs you to sign in: [Connect Zapier](https://mcp.zapier.com/a)");
    expect(built).toContain("[Connect Zapier](https://mcp.zapier.com/a)");
  });
});

describe("suggestions aren't questions", () => {
  it("drops the closing You can ask list and quoted questions", async () => {
    const { withoutAskSuggestions } = await import("../lib/plainText");
    const done = "On your Home: Card Inventory app.\n\n**You can ask:**\n\n- Who owes me? (shows Owed)\n- What's due today?";
    expect(withoutAskSuggestions(done)).not.toContain("?");
    expect(withoutAskSuggestions('All built. You can ask "Who owes me?" any time.')).not.toContain("?");
    expect(withoutAskSuggestions("Built it. What should I call you?")).toContain("?");
  });
});

describe("a quoted paragraph", () => {
  it("loses its quote marks", () => {
    expect(planForDisplay('Done.\n\n"You can ask: Who owes me? or Show me my profit."')).toBe(
      "Done.\n\nYou can ask: Who owes me? or Show me my profit.",
    );
  });
  it("keeps quotes inside a sentence", () => {
    expect(planForDisplay('Say "ship it" when ready.')).toBe('Say "ship it" when ready.');
  });
});

describe("context note", () => {
  it("is hidden from their own message", () => {
    expect(withoutContextNote("I sell cards.\n\n(A file about me in Context: prices.txt)")).toBe("I sell cards.");
    expect(withoutContextNote("I sell cards (eBay).")).toBe("I sell cards (eBay).");
  });
});

describe("a lead-in over the plan", () => {
  it("is dropped", () => {
    expect(
      planForDisplay(
        "I'll set up Kestrel for your card business.\nFirst, I'll set your dark look:\n\n**Here's your setup plan:**\n\n1. App",
      ),
    ).toBe("I'll set up Kestrel for your card business.\n\n**Here's your setup plan:**\n\n1. App");
  });
});
