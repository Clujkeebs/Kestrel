/**
 * ⚠️  MUTATION ZONE — the Live Mutation Engine (Sprint 3) is the only writer
 * of this directory besides humans. Widgets here may import ONLY from
 * `../widget-sdk` and React. Every generated widget is appended to `widgets`.
 */
import type { WidgetDefinition } from "../widget-sdk";
import { DeskClock } from "./DeskClock";
import { KestrelPulse } from "./KestrelPulse";

export const widgets: WidgetDefinition[] = [
  {
    id: "desk-clock",
    name: "Desk Clock",
    component: DeskClock,
    defaultPosition: (_vw, vh) => ({ x: 56, y: Math.max(120, vh - 270) }),
  },
  {
    id: "kestrel-pulse",
    name: "Kestrel Pulse",
    component: KestrelPulse,
    defaultPosition: (vw) => ({ x: vw - 272 - 28, y: 52 }),
  },
];
