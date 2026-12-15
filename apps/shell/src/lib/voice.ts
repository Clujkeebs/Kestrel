/**
 * Talk to Kestrel: the device's own speech recognition (Safari/Chrome Web Speech API) turns
 * what you say into text in the message box, and the device's own voice can read replies
 * aloud. No audio is sent to Kestrel or to any model — only the text you send.
 */

interface Rec {
  lang: string;
  interimResults: boolean;
  continuous: boolean;
  onresult: ((e: { resultIndex: number; results: ArrayLike<ArrayLike<{ transcript: string }> & { isFinal: boolean }> }) => void) | null;
  onerror: ((e: { error: string }) => void) | null;
  onend: (() => void) | null;
  start(): void;
  stop(): void;
}

type RecCtor = new () => Rec;

function ctor(): RecCtor | null {
  const w = window as unknown as { SpeechRecognition?: RecCtor; webkitSpeechRecognition?: RecCtor };
  return w.SpeechRecognition ?? w.webkitSpeechRecognition ?? null;
}

export const canListen = (): boolean => typeof window !== "undefined" && !!ctor();
export const canSpeak = (): boolean => typeof window !== "undefined" && "speechSynthesis" in window;

const ERRORS: Record<string, string> = {
  "not-allowed": "Kestrel isn't allowed to use the microphone. Allow it in this device's settings for this site, then try again.",
  "service-not-allowed":
    "Speech recognition is turned off on this device (Settings → General → Keyboard → Enable Dictation on iPad/iPhone).",
  "no-speech": "Didn't hear anything — tap the mic and talk.",
  "audio-capture": "No microphone was found.",
  network: "Speech recognition needs an internet connection right now.",
};

/**
 * Start listening. `onText` gets the running transcript (final + current words);
 * `onEnd` fires when listening stops (you paused, or `stop()` was called).
 * Returns a stop function.
 */
export function listen(onText: (text: string) => void, onEnd: (error?: string) => void): () => void {
  const C = ctor();
  if (!C) {
    onEnd("This browser can't turn speech into text. Safari on iPad/iPhone and Chrome can.");
    return () => {};
  }
  const r = new C();
  r.lang = navigator.language || "en-US";
  r.interimResults = true;
  r.continuous = false;
  let finalText = "";
  let error: string | undefined;
  r.onresult = (e) => {
    let current = "";
    for (let i = e.resultIndex; i < e.results.length; i++) {
      const res = e.results[i]!;
      const t = res[0]?.transcript ?? "";
      if (res.isFinal) finalText += t;
      else current += t;
    }
    onText((finalText + current).trim());
  };
  r.onerror = (e) => {
    if (e.error !== "aborted") error = ERRORS[e.error] ?? `Speech recognition stopped (${e.error}).`;
  };
  r.onend = () => onEnd(error);
  try {
    r.start();
  } catch {
    onEnd("Couldn't start the microphone. Try again.");
  }
  return () => {
    try {
      r.stop();
    } catch {
      /* already stopped */
    }
  };
}

/** Read text aloud with the device's voice (Markdown symbols and code are skipped). */
/** The first sentence or two of a reply, for Talk mode: the rest is on screen. */
export function spokenGist(text: string): string {
  const plain = text
    .replace(/```[\s\S]*?```/g, " ")
    .split("\n")
    .filter((l) => l.trim() && !/^\s*(_|\||#|-{3})/.test(l))
    .join(" ")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/[*_#>|]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  const sentences = plain.match(/[^.!?]+[.!?]+(\s|$)/g) ?? [plain];
  let out = "";
  for (const s of sentences) {
    if (out && (out + s).length > 220) break;
    out += s;
  }
  return out.trim() || plain.slice(0, 220);
}

export function speak(text: string, onEnd?: () => void) {
  if (!canSpeak()) return onEnd?.();
  const plain = text
    .replace(/```[\s\S]*?```/g, " (code) ")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/[*_#>|]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  if (!plain) return onEnd?.();
  window.speechSynthesis.cancel();
  const u = new SpeechSynthesisUtterance(plain.slice(0, 4000));
  u.lang = navigator.language || "en-US";
  if (onEnd) {
    let done = false;
    const end = () => {
      if (!done) {
        done = true;
        onEnd();
      }
    };
    u.onend = end;
    u.onerror = end;
  }
  window.speechSynthesis.speak(u);
}

export function stopSpeaking() {
  if (canSpeak()) window.speechSynthesis.cancel();
}

/**
 * Keep listening until stopped (meetings). Each finished phrase goes to `onLine`; the words
 * being said right now go to `onLive`. Safari and Chrome end recognition after a pause or
 * about a minute, so it restarts itself while recording. Returns a stop function.
 */
export function record(onLine: (text: string) => void, onLive: (text: string) => void, onStop: (error?: string) => void): () => void {
  const C = ctor();
  if (!C) {
    onStop("This browser can't turn speech into text. Safari on iPad/iPhone and Chrome can.");
    return () => {};
  }
  let active = true;
  let fatal: string | undefined;
  let r: Rec | null = null;
  let quickEnds = 0;
  let started = 0;
  const begin = () => {
    const rec = new C();
    r = rec;
    rec.lang = navigator.language || "en-US";
    rec.interimResults = true;
    rec.continuous = true;
    rec.onresult = (e) => {
      let live = "";
      for (let i = e.resultIndex; i < e.results.length; i++) {
        const res = e.results[i]!;
        const t = (res[0]?.transcript ?? "").trim();
        if (res.isFinal) {
          if (t) onLine(t);
        } else live += (live ? " " : "") + t;
      }
      onLive(live);
    };
    rec.onerror = (e) => {
      if (e.error === "no-speech" || e.error === "aborted") return;
      if (e.error === "not-allowed" || e.error === "service-not-allowed" || e.error === "audio-capture") {
        fatal = ERRORS[e.error];
        active = false;
      }
    };
    rec.onend = () => {
      onLive("");
      // An end within a second of starting, several times in a row, means the device refused.
      quickEnds = Date.now() - started < 1000 ? quickEnds + 1 : 0;
      if (active && quickEnds < 5) {
        started = Date.now();
        try {
          begin();
          return;
        } catch {
          fatal = "The microphone stopped. Tap Record to go on.";
        }
      } else if (active) fatal = "The microphone keeps stopping. Tap Record to go on.";
      active = false;
      onStop(fatal);
    };
    started = Date.now();
    rec.start();
  };
  try {
    begin();
  } catch {
    onStop("Couldn't start the microphone. Try again.");
    return () => {};
  }
  return () => {
    active = false;
    try {
      r?.stop();
    } catch {
      /* already stopped */
    }
  };
}
