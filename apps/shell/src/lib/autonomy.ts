import type { Autonomy } from "@kestrel/protocols";

/** The autonomy dial. Enforcement lives in kestrel-core::risk — this is only the UI copy. */
export const AUTONOMY: { id: Autonomy; label: string; blurb: string }[] = [
  { id: "ask_always", label: "Ask every time", blurb: "Every action needs your tap — even reading a file." },
  { id: "ask_risky", label: "Ask for risky", blurb: "Reads and new files just happen. Commands, deletes and changes ask once." },
  { id: "autopilot", label: "Autopilot", blurb: "Everything runs. Catastrophic commands are still blocked by the risk engine." },
];
