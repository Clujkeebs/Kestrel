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
