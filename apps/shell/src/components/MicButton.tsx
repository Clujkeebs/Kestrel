import { useEffect, useRef, useState } from "react";
import { Mic, Square } from "lucide-react";
import { canListen, listen } from "../lib/voice";

/**
 * Tap, talk, and it sends when you stop. The words appear in the box as you speak.
 * Hidden on browsers without speech recognition.
 */
const coarse = typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;

export function MicButton({
  onText,
  onDone,
  onError,
  className = "",
  size = 26,
}: {
  onText: (text: string) => void;
  /** Called with the final words when listening ends (send them). */
  onDone: (text: string) => void;
  onError?: (msg: string) => void;
  className?: string;
  size?: number;
}) {
  const [on, setOn] = useState(false);
  const stop = useRef<(() => void) | null>(null);
  const last = useRef("");
  useEffect(() => () => stop.current?.(), []);
  if (!canListen()) return null;

  const toggle = () => {
    if (on) return stop.current?.();
    last.current = "";
    setOn(true);
    stop.current = listen(
      (t) => {
        last.current = t;
        onText(t);
      },
      (err) => {
        setOn(false);
        stop.current = null;
        if (err && !last.current) onError?.(err);
        else if (last.current) onDone(last.current);
      },
    );
  };

  return (
    <button
      type="button"
      onClick={toggle}
      aria-label={on ? "Stop listening" : "Talk"}
      aria-pressed={on}
      title={on ? "Listening — tap to stop" : "Talk instead of typing"}
      style={{ width: size, height: size, minWidth: coarse ? 44 : undefined, minHeight: coarse ? 44 : undefined }}
      className={`grid shrink-0 place-items-center rounded-[8px] transition-[background,transform] active:scale-95 ${
        on ? "animate-k-pulse bg-danger text-[#fff]" : "bg-white/[0.08] text-ink hover:bg-white/[0.14]"
      } ${className}`}
    >
      {on ? <Square className="size-3" fill="currentColor" /> : <Mic className="size-3.5" />}
    </button>
  );
}
