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
export function speak(text: string) {
  if (!canSpeak()) return;
  const plain = text
    .replace(/```[\s\S]*?```/g, " (code) ")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/[*_#>|]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  if (!plain) return;
  window.speechSynthesis.cancel();
  const u = new SpeechSynthesisUtterance(plain.slice(0, 4000));
  u.lang = navigator.language || "en-US";
  window.speechSynthesis.speak(u);
}

export function stopSpeaking() {
  if (canSpeak()) window.speechSynthesis.cancel();
}
