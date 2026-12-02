import { useEffect, useState } from "react";
import { MessageSquare, Sparkles, Trash2, UsersRound } from "lucide-react";
import type { TeamAgent, ToolGroup } from "@kestrel/protocols";
import { hasHost, teamApi } from "../lib/host";
import { useShell } from "../stores/shellStore";
import { useTeam } from "../stores/teamStore";

const GROUPS: { id: ToolGroup; label: string; hint: string }[] = [
  { id: "web", label: "Web", hint: "Browse pages, run background tabs" },
  { id: "files", label: "Files", hint: "Read and write your files" },
  { id: "memory", label: "Memory", hint: "Remember and recall" },
  { id: "connectors", label: "Connectors", hint: "Your MCP servers" },
  { id: "build", label: "Build", hint: "Widgets and apps" },
  { id: "routines", label: "Routines", hint: "Schedule work" },
  { id: "rules", label: "Rules", hint: "Draft rule cards" },
  { id: "look", label: "Look", hint: "Change the appearance" },
  { id: "shell", label: "Shell", hint: "Run commands" },
];

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The operator's Kestrel team: specialists with a role and only the tools they need. */
export function TeamPane() {
  const { agents, load } = useTeam();
  const [editing, setEditing] = useState<Partial<TeamAgent> | null>(null);
  const [ask, setAsk] = useState("");
  const [error, setError] = useState<string | null>(null);
  const host = hasHost();

  useEffect(() => {
    void load();
  }, [load]);

  const save = async () => {
    if (!editing) return;
    try {
      await teamApi.save(editing.name ?? "", editing.role ?? "", (editing.tools ?? []) as ToolGroup[]);
      setEditing(null);
      setError(null);
      await load();
    } catch (e) {
      setError(msg(e));
    }
  };

  const talk = (a: TeamAgent) => {
    useTeam.getState().setActive(a.id);
    useShell.getState().setDrawer(true);
  };

  return (
    <div data-testid="team-pane">
      <h2 className="text-[18px] font-semibold tracking-[-0.015em] text-ink">Team</h2>
      <p className="mt-1 mb-5 max-w-[560px] text-[12.5px] text-mute">
        Specialists for the jobs you do, each with a role and only the tools it needs. Pick one from the chat's agent menu. They follow your
        rules and each space's Safety setting, and can't give themselves more power.
      </p>

      <form
        className="mb-6 flex items-center gap-2 rounded-[12px] bg-accent/[0.07] p-2 pl-3.5 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--k-accent)_22%,transparent)]"
        onSubmit={(e) => {
          e.preventDefault();
          if (!ask.trim()) return;
          useTeam.getState().setActive(null);
          useShell.getState().askDrawer(`Set me up with a team of agents for: ${ask.trim()}`, true);
          setAsk("");
        }}
      >
        <Sparkles className="size-4 shrink-0 text-accent" strokeWidth={1.75} />
        <input
          className="min-w-0 flex-1 bg-transparent text-[13px] text-ink outline-none placeholder:text-faint"
          placeholder="Describe your work: “I resell trading cards on eBay and TCGplayer”"
          value={ask}
          onChange={(e) => setAsk(e.target.value)}
          aria-label="Describe your work for a team"
          disabled={!host}
        />
        <button type="submit" className="k-btn k-btn-accent !h-8" disabled={!ask.trim() || !host}>
          Build my team
        </button>
      </form>

      {error && <p className="mb-4 rounded-[8px] bg-danger/12 px-3 py-2 text-[12px] text-danger">{error}</p>}

      <div className="mb-3 flex items-center justify-between">
        <div className="k-label">Your agents</div>
        <button className="k-btn !h-7" disabled={!host} onClick={() => setEditing({ name: "", role: "", tools: [] })}>
          Add an agent
        </button>
      </div>

      {editing && (
        <div className="mb-4 space-y-2.5 rounded-[12px] bg-white/[0.03] p-3.5 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.08)]">
          <input
            className="k-input"
            placeholder="Name, e.g. Lister"
            aria-label="Agent name"
            value={editing.name ?? ""}
            onChange={(e) => setEditing({ ...editing, name: e.target.value })}
          />
          <textarea
            className="k-input !h-24 py-2"
            placeholder="Its role: what it does, how, and what to avoid"
            aria-label="Agent role"
            value={editing.role ?? ""}
            onChange={(e) => setEditing({ ...editing, role: e.target.value })}
          />
          <div className="flex flex-wrap gap-1.5" role="group" aria-label="Tools">
            {GROUPS.map((g) => {
              const on = (editing.tools ?? []).includes(g.id);
              return (
                <button
                  key={g.id}
                  type="button"
                  title={g.hint}
                  aria-pressed={on}
                  onClick={() =>
                    setEditing({
                      ...editing,
                      tools: on ? (editing.tools ?? []).filter((t) => t !== g.id) : [...(editing.tools ?? []), g.id],
                    })
                  }
                  className={`h-7 rounded-[7px] px-2.5 text-[12px] ${on ? "bg-accent text-accent-ink" : "bg-black/25 text-mute hover:text-ink"}`}
                >
                  {g.label}
                </button>
              );
            })}
          </div>
          <div className="flex gap-2">
            <button className="k-btn k-btn-accent !h-8" onClick={() => void save()}>
              Save agent
            </button>
            <button className="k-btn !h-8" onClick={() => setEditing(null)}>
              Cancel
            </button>
          </div>
        </div>
      )}

      {agents.length === 0 ? (
        <p className="text-[12.5px] text-faint">
          No specialists yet. Describe your work above and Kestrel builds a team, or add one yourself.
        </p>
      ) : (
        <div className="divide-y divide-white/[0.05] overflow-hidden rounded-[12px] bg-black/20 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.06)]">
          {agents.map((a) => (
            <div key={a.id} className="flex items-start gap-3 px-3.5 py-3">
              <UsersRound className="mt-0.5 size-4 shrink-0 text-accent" strokeWidth={1.75} />
              <div className="min-w-0 flex-1">
                <div className="text-[13px] font-medium text-ink">{a.name}</div>
                <p className="mt-0.5 line-clamp-2 text-[11.5px] text-mute">{a.role}</p>
                <div className="mt-1.5 flex flex-wrap gap-1">
                  {a.tools.length ? (
                    a.tools.map((t) => (
                      <span key={t} className="rounded-full bg-white/[0.05] px-2 py-0.5 font-mono text-[10.5px] text-faint">
                        {t}
                      </span>
                    ))
                  ) : (
                    <span className="text-[11px] text-faint">No tools: answers only</span>
                  )}
                </div>
              </div>
              <button className="k-btn !h-7 shrink-0" aria-label={`Talk to ${a.name}`} onClick={() => talk(a)}>
                <MessageSquare className="size-3.5" /> Talk
              </button>
              <button className="k-btn !h-7 shrink-0" aria-label={`Edit ${a.name}`} onClick={() => setEditing(a)}>
                Edit
              </button>
              <button
                className="grid size-7 shrink-0 place-items-center rounded-[7px] text-faint hover:bg-danger/10 hover:text-danger"
                aria-label={`Remove ${a.name}`}
                onClick={() =>
                  void teamApi
                    .remove(a.id)
                    .then(load)
                    .catch((e) => setError(msg(e)))
                }
              >
                <Trash2 className="size-3.5" />
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
