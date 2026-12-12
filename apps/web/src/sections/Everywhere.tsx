import type { ReactNode } from "react";
import { Car, Monitor, Smartphone, type LucideIcon } from "lucide-react";
import { Contours } from "../components/Contours";
import { SectionHeader, StatusPill, type Status } from "../components/ui";

type Surface = { icon: LucideIcon; name: string; title: string; body: string; status: Status; tag: string; art: ReactNode };

const SURFACES: Surface[] = [
  {
    icon: Monitor,
    name: "Browser",
    title: "iPad, Mac, Windows, Chromebook",
    body: "The whole Kestrel runs in Safari or Chrome, nothing to install. Your agents keep working on the server when you close the tab.",
    status: "shipped",
    tag: "Available now",
    art: <DesktopArt />,
  },
  {
    icon: Smartphone,
    name: "Phone",
    title: "Android launcher",
    body: "Kestrel as your home screen: your spaces, your widgets and your models in your pocket, in step with the browser.",
    status: "dev",
    tag: "In development",
    art: <PhoneArt />,
  },
  {
    icon: Car,
    name: "Car",
    title: "Car Mode",
    body: "A glanceable, voice-first layout for the wireless CarPlay and Android Auto AI boxes that plug into your dashboard.",
    status: "dev",
    tag: "In development",
    art: <CarArt />,
  },
];

export function Everywhere() {
  return (
    <section id="everywhere" aria-labelledby="everywhere-title" className="relative py-16 sm:py-28 lg:py-36">
      <div className="k-container">
        <SectionHeader
          id="everywhere-title"
          eyebrow="Your OS, everywhere"
          title="One shell. Desk, pocket, dashboard."
          lede="The same spaces and the same models wherever you are. The browser version is live today; phone and car are being built now, and we will say so until they ship."
        />

        <ul className="mt-16 grid gap-5 lg:grid-cols-3">
          {SURFACES.map((s, i) => (
            <li
              key={s.name}
              className={`k-reveal k-card flex flex-col overflow-hidden ${i === 1 ? "[--k-delay:90ms]" : i === 2 ? "[--k-delay:180ms]" : ""}`}
            >
              <div className="relative h-[230px] overflow-hidden border-b border-white/[0.06] bg-wall">
                <Contours
                  width={600}
                  height={300}
                  fields={[{ cx: 300 + (i - 1) * 140, cy: 160, rings: 12, step: 26, seed: 0.7 + i }]}
                  focus={{ x: "50%", y: "55%" }}
                  strength={0.9}
                />
                <div className="absolute inset-0 grid place-items-center">{s.art}</div>
              </div>
              <div className="flex flex-1 flex-col p-7">
                <div className="flex items-center justify-between gap-3">
                  <span className="inline-flex items-center gap-2 font-mono text-[11.5px] tracking-[0.12em] text-mute uppercase">
                    <s.icon size={14} strokeWidth={1.8} aria-hidden="true" />
                    {s.name}
                  </span>
                  <StatusPill status={s.status}>{s.tag}</StatusPill>
                </div>
                <h3 className="mt-5 text-[20px] font-semibold tracking-[-0.025em] text-ink">{s.title}</h3>
                <p className="mt-2 text-[15px] leading-[1.6] text-mute">{s.body}</p>
              </div>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

function DesktopArt() {
  return (
    <div className="w-[78%] max-w-[330px] rounded-[9px] bg-gradient-to-b from-white/[0.14] to-white/[0.03] p-[3px] shadow-[0_18px_50px_-10px_rgb(0_0_0/0.9),0_0_60px_-10px_rgb(255_85_0/0.25)]">
      <img
        src="/shot-home.webp"
        width={1440}
        height={900}
        alt=""
        loading="lazy"
        decoding="async"
        className="block h-auto w-full rounded-[6px] ring-1 ring-black"
      />
    </div>
  );
}

function PhoneArt() {
  return (
    <svg viewBox="0 0 120 200" className="h-[190px] w-auto drop-shadow-[0_18px_40px_rgb(0_0_0/0.8)]" aria-hidden="true" focusable="false">
      <rect x="1" y="1" width="118" height="198" rx="20" fill="#0b0b0e" stroke="rgb(255 255 255 / 0.18)" />
      <rect x="47" y="8" width="26" height="5" rx="2.5" fill="rgb(255 255 255 / 0.08)" />
      <text x="16" y="44" fill="#ececef" fontFamily="system-ui, -apple-system, Segoe UI, sans-serif" fontSize="22" fontWeight="300" letterSpacing="-0.5">
        9:41
      </text>
      <circle cx="18" cy="56" r="2" fill="#ff5500" />
      <text x="24" y="58.5" fill="#9a9aa6" fontFamily="system-ui, -apple-system, Segoe UI, sans-serif" fontSize="7">
        SaaS Dev
      </text>
      <rect x="14" y="70" width="92" height="40" rx="9" fill="rgb(255 255 255 / 0.04)" stroke="rgb(255 255 255 / 0.08)" />
      <path d="M22 96 L40 96 L46 84 L52 104 L57 92 L98 92" fill="none" stroke="#ff5500" strokeWidth="1.4" strokeLinejoin="round" />
      {[0, 1, 2, 3].map((c) => (
        <rect
          key={c}
          x={14 + c * 24}
          y={122}
          width="20"
          height="20"
          rx="6"
          fill="rgb(255 255 255 / 0.05)"
          stroke="rgb(255 255 255 / 0.08)"
        />
      ))}
      <rect x="10" y="164" width="100" height="26" rx="11" fill="rgb(255 255 255 / 0.05)" stroke="rgb(255 255 255 / 0.08)" />
      {[0, 1, 2, 3].map((c) => (
        <rect key={c} x={19 + c * 23} y={169} width="16" height="16" rx="5" fill={c === 0 ? "#ff5500" : "rgb(255 255 255 / 0.1)"} />
      ))}
    </svg>
  );
}

const BARS = [4, 8, 13, 9, 16, 11, 6, 12, 8, 5, 3];

function CarArt() {
  return (
    <svg
      viewBox="0 0 300 130"
      className="h-auto w-[300px] max-w-[82vw] drop-shadow-[0_18px_40px_rgb(0_0_0/0.8)]"
      aria-hidden="true"
      focusable="false"
    >
      <rect x="1" y="1" width="298" height="128" rx="14" fill="#0b0b0e" stroke="rgb(255 255 255 / 0.18)" />
      {/* Map pane */}
      <rect x="10" y="10" width="168" height="110" rx="8" fill="rgb(255 255 255 / 0.03)" stroke="rgb(255 255 255 / 0.07)" />
      {[18, 30, 42, 54].map((r) => (
        <ellipse key={r} cx="96" cy="70" rx={r * 1.5} ry={r} fill="none" stroke="rgb(255 255 255 / 0.07)" />
      ))}
      <path d="M24 108 C 60 100, 70 70, 100 66 S 150 40, 166 22" fill="none" stroke="#ff5500" strokeWidth="2" strokeLinecap="round" />
      <circle cx="100" cy="66" r="4" fill="#ff5500" />
      <circle cx="100" cy="66" r="9" fill="none" stroke="#ff5500" strokeOpacity="0.35" />
      {/* Voice tile */}
      <rect x="186" y="10" width="104" height="52" rx="8" fill="rgb(255 255 255 / 0.04)" stroke="rgb(255 255 255 / 0.08)" />
      <text x="196" y="27" fill="#9a9aa6" fontFamily="Kestrel Mono, monospace" fontSize="7" letterSpacing="0.8">
        ASK KESTREL
      </text>
      {BARS.map((h, k) => (
        <rect key={k} x={197 + k * 8} y={52 - h} width="3" height={h} rx="1.5" fill="#ff5500" fillOpacity={k < 6 ? 1 : 0.35} />
      ))}
      {/* Home tile with the glyph, and a mic tile */}
      <rect x="186" y="68" width="50" height="52" rx="8" fill="rgb(255 255 255 / 0.04)" stroke="rgb(255 255 255 / 0.08)" />
      <g transform="translate(202.6 85.6) scale(0.7)" fill="#ececef">
        <path d="M12 3.2 13.15 5.6 12 6.7 10.85 5.6Z" />
        <path d="M1.4 8.2 12 10.8 22.6 8.2 16.6 12 18 12.3 14.2 13.7 12 21.4 9.8 13.7 6 12.3 7.4 12Z" />
      </g>
      <rect x="240" y="68" width="50" height="52" rx="8" fill="rgb(255 255 255 / 0.04)" stroke="rgb(255 255 255 / 0.08)" />
      <g fill="none" stroke="#9a9aa6" strokeWidth="1.4" strokeLinecap="round">
        <rect x="260.5" y="82" width="9" height="15" rx="4.5" />
        <path d="M256 92 a9 9 0 0 0 18 0 M265 101 v5" />
      </g>
    </svg>
  );
}
