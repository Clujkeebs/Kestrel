import { useClock, useClock24, useRealm } from "../widget-sdk";

/** Editorial desktop clock. Seed widget — lives in the mutation zone. */
export function DeskClock() {
  const now = useClock(1000);
  const clock24 = useClock24();
  const realm = useRealm();
  const time = now.toLocaleTimeString(undefined, { hour: clock24 ? "2-digit" : "numeric", minute: "2-digit", hour12: !clock24 });
  const [hm, suffix] = clock24 ? [time, ""] : [time.replace(/\s?[AP]M$/i, ""), time.match(/[AP]M$/i)?.[0] ?? ""];
  const date = now.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
  return (
    <div className="px-1 select-none">
      <div className="flex items-start gap-2">
        <span className="text-[88px] leading-[0.9] font-[200] tracking-[-0.055em] text-ink/90 tabular-nums">{hm}</span>
        {suffix && <span className="mt-2 text-[15px] font-medium tracking-wide text-faint">{suffix}</span>}
      </div>
      <div className="mt-3 flex items-center gap-2.5 text-[13px] text-mute">
        <span>{date}</span>
        <span className="h-3 w-px bg-white/15" />
        <span className="flex items-center gap-1.5">
          <span className="size-[6px] rounded-full" style={{ background: realm.color }} />
          {realm.name}
        </span>
      </div>
    </div>
  );
}
