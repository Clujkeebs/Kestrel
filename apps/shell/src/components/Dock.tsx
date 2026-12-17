import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { DOCK_LABEL_FITS, shortLabel } from "../lib/dockLabel";
import { createPortal } from "react-dom";
import { House, LayoutGrid } from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { APPS, DOCK_ORDER, DOCK_SYSTEM } from "../apps/registry";
import type { AppId } from "../apps/types";
import { openApp } from "../lib/actions";
import { appAllowed } from "../lib/server";

const shown = appAllowed;
import { anchorRef } from "../lib/anchors";
import { useShell } from "../stores/shellStore";
import { PINNED_CHAT_W, useAppearance } from "../stores/appearanceStore";
import { useDocs } from "../stores/docsStore";
import { useWindows } from "../stores/windowStore";
import { lastOpened, openForged, useForge } from "../stores/forgeStore";
import { AppMark } from "../lib/appMark";
import { PopMenu, type MenuItem } from "./PopMenu";

/** A dock tile's menu: its open windows, a new one where the app allows several, and Quit. */
function dockMenu(id: AppId): MenuItem[] {
  const app = APPS[id];
  const store = useWindows.getState();
  const wins = Object.values(store.windows)
    .filter((w) => w.appId === id && !w.closing)
    .sort((a, b) => a.openedAt - b.openedAt);
  const top = wins.reduce<string | null>((best, w) => (!best || w.z > store.windows[best]!.z ? w.id : best), null);
  // One window of a one-window app is just "Show <app>" below: no list of one.
  const listed = app.singleton && wins.length === 1 ? [] : wins;
  const items: MenuItem[] = listed.map((w) => ({
    label: `${w.title || app.name}${w.minimized ? " (minimized)" : ""}`,
    checked: w.id === top && !w.minimized,
    run: () => useWindows.getState().focus(w.id),
  }));
  if (items.length) items.push(null);
  // Docs: start a new one, or jump straight to a recent one.
  if (id === "docs") {
    items.push({
      label: "New Doc",
      run: () => {
        useDocs.getState().create();
        openApp("docs");
      },
    });
    const recent = [...useDocs.getState().docs].sort((a, b) => b.updatedAt - a.updatedAt).slice(0, 3);
    for (const d of recent)
      items.push({
        label: d.title || "Untitled",
        run: () => {
          useDocs.getState().setActive(d.id);
          openApp("docs");
        },
      });
    items.push(null);
  }
  items.push({
    label: wins.length && !app.singleton ? "New window" : wins.length ? `Show ${app.name}` : `Open ${app.name}`,
    run: () => {
      if (wins.length && app.singleton) useWindows.getState().focus(top!);
      else openApp(id);
    },
  });
  if (wins.length) {
    items.push({ label: "Hide", run: () => wins.forEach((w) => useWindows.getState().minimize(w.id)) });
    items.push(null);
    items.push({
      label: wins.length > 1 ? `Close ${wins.length} windows` : "Quit",
      run: () => wins.forEach((w) => useWindows.getState().close(w.id)),
    });
  }
  return items;
}

/** Built apps you took out of the Dock (a per-device choice, like icon order). */
const HIDDEN_KEY = "kestrel.dock.hidden";
function readHidden(): string[] {
  try {
    return JSON.parse(localStorage.getItem(HIDDEN_KEY) ?? "[]") as string[];
  } catch {
    return [];
  }
}
function writeHidden(names: string[]) {
  try {
    localStorage.setItem(HIDDEN_KEY, JSON.stringify(names));
  } catch {
    /* private window: it just won't be remembered */
  }
}

const forgedWins = (name: string) =>
  Object.values(useWindows.getState().windows).filter((w) => w.appId === "forged" && w.props.name === name && !w.closing);

/** A built app's tile menu: show or open it, hide or close its windows, or take it out of the Dock. */
function builtMenu(name: string, title: string, unpin: () => void): MenuItem[] {
  const wins = forgedWins(name);
  const items: MenuItem[] = [{ label: wins.length ? `Show ${title}` : `Open ${title}`, run: () => void openForged(name) }];
  if (wins.length) {
    items.push({ label: "Hide", run: () => wins.forEach((w) => useWindows.getState().minimize(w.id)) });
    items.push({ label: "Quit", run: () => wins.forEach((w) => useWindows.getState().close(w.id)) });
  }
  items.push(null, { label: "Remove from Dock", run: unpin });
  return items;
}

/** Home's menu: the home screen, every window at a glance, or tidy them all away. */
function homeMenu(): MenuItem[] {
  const wins = Object.values(useWindows.getState().windows).filter((w) => !w.closing);
  const items: MenuItem[] = [
    {
      label: "Show Home",
      run: () => {
        useShell.getState().setDrawer(false);
        useWindows.getState().showHome();
      },
    },
  ];
  if (wins.length) {
    items.push({ label: "Show all windows", run: () => useShell.getState().setExpose(true) });
    items.push(null, {
      label: wins.length > 1 ? `Close ${wins.length} windows` : "Close the window",
      run: () => wins.forEach((w) => useWindows.getState().close(w.id)),
    });
  }
  return items;
}

/** Phones keep a short dock (Home, your newest apps, Browser, Files, All apps) at a size a thumb can hit. */
const PHONE = typeof window !== "undefined" && window.innerWidth < 500;
const BASE_SIZE = 46;
/** Built-in apps that keep a tile on a phone's dock; the rest live under All apps. */
const PHONE_DOCK: AppId[] = ["browser", "files"];
const MAG = 0.42;
const REACH = BASE_SIZE * 2.6;

function Tile({
  id,
  size,
  label,
  running,
  dim,
  onClick,
  onMenu,
  children,
  anchorKey,
  tileRef,
  shortLabel,
  base: BASE = BASE_SIZE,
}: {
  id: string;
  size: number;
  label: string;
  running: boolean;
  dim?: boolean;
  onClick: () => void;
  /** Right-click (or long-press on touch): the tile's menu, opened at this point. */
  onMenu?: (at: { x: number; y: number }) => void;
  children: ReactNode;
  anchorKey: string;
  tileRef: (el: HTMLElement | null) => void;
  /** The word under the icon (defaults to the full label). */
  shortLabel?: string;
  /** Tile size at rest (phones shrink it so every tile fits on the screen). */
  base?: number;
}) {
  const [hover, setHover] = useState(false);
  const [bounce, setBounce] = useState(0);
  const short = shortLabel ?? label;
  const reg = anchorRef(anchorKey);
  return (
    <div className="relative flex flex-col items-center" data-tile={id}>
      {hover && (short !== label || label.length > DOCK_LABEL_FITS) && (
        <div className="k-glass-strong k-shadow-pop pointer-events-none absolute bottom-full mb-3 animate-k-fade rounded-[7px] px-2.5 py-1 text-[12px] font-medium whitespace-nowrap text-ink">
          {label}
        </div>
      )}
      <button
        ref={(el) => {
          reg(el);
          tileRef(el);
        }}
        aria-label={label}
        onMouseEnter={() => setHover(true)}
        onMouseLeave={() => setHover(false)}
        onClick={() => {
          setBounce((b) => b + 1);
          onClick();
        }}
        onContextMenu={(e) => {
          if (!onMenu) return;
          e.preventDefault();
          setHover(false);
          const r = e.currentTarget.getBoundingClientRect();
          onMenu({ x: r.left + r.width / 2, y: r.top - 10 });
        }}
        className="relative grid place-items-center rounded-[28%] before:absolute before:-inset-[6px] before:content-[''] bg-gradient-to-b from-[var(--k-tile-hi)] to-[var(--k-tile-lo)] shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.09),inset_0_1px_0_rgb(var(--k-hi)/0.08),0_6px_16px_rgb(0_0_0/0.45)] transition-transform duration-[110ms] ease-out will-change-transform active:brightness-90"
        // Magnify with a transform (no layout, no re-blur of the dock), growing upward.
        style={{ width: BASE, height: BASE, transform: size === BASE ? undefined : `scale(${size / BASE})`, transformOrigin: "50% 100%" }}
      >
        <span
          key={bounce}
          className={`grid place-items-center ${dim ? "text-ink/45" : "text-ink/90"}`}
          style={{ animation: bounce ? "k-dock-bounce 520ms var(--ease-out-quint)" : undefined }}
        >
          {children}
        </span>
      </button>
      {/* Phones get a small name too: an app the agent built has a generic icon, so the name is how you tell them apart. */}
      <span
        className={`tracking-[0.01em] transition-colors ${
          PHONE
            ? "mt-[2px] block truncate text-center text-[9.5px] leading-[11px]"
            : "mt-[3px] block max-w-[74px] truncate text-center text-[11.5px] leading-[14px]"
        } ${running ? "text-ink" : "text-mute"} cursor-default`}
        style={PHONE ? { maxWidth: BASE + 6 } : undefined}
        aria-hidden
        // The name is part of the tile: clicking it opens the app too.
        onClick={(e) => (e.currentTarget.parentElement?.querySelector("button") as HTMLButtonElement | null)?.click()}
      >
        {short}
      </span>
      <span
        className={`absolute ${PHONE ? "-top-[6px]" : "-bottom-[4px]"} size-[4px] rounded-full bg-accent shadow-[0_0_6px_var(--k-accent)] transition-opacity duration-300 ${
          running ? "opacity-100" : "opacity-0"
        }`}
      />
    </div>
  );
}

export function Dock() {
  const [menu, setMenu] = useState<{ label: string; items: MenuItem[]; at: { x: number; y: number } } | null>(null);
  const [hidden, setHidden] = useState(readHidden);
  const built = useForge((s) => s.apps);
  const openBuilt = useWindows(
    useShallow((s) =>
      Object.values(s.windows)
        .filter((w) => w.appId === "forged" && !w.closing)
        .map((w) => `${w.props.name as string}\u0000${w.title}\u0000${w.minimized ? 1 : 0}`)
        .sort(),
    ),
  );
  const closeMenu = useCallback(() => setMenu(null), []);
  const tiles = useRef(new Map<string, HTMLElement>());
  const [scales, setScales] = useState<Record<string, number>>({});
  const running = useWindows(
    useShallow((s) =>
      [
        ...new Set(
          Object.values(s.windows)
            .filter((w) => !w.closing)
            .map((w) => w.appId),
        ),
      ].sort(),
    ),
  );
  const exposeOpen = useShell((s) => s.exposeOpen);
  // The chat beside the desktop takes its strip: the Dock fits in what's left (an iPad with the
  // chat open cut off "Home" and "All apps").
  const chatOpen = useShell((s) => s.drawerOpen);
  const chatPinned = useAppearance((s) => s.appearance.chat === "pinned");
  const chatBeside = chatOpen || chatPinned;
  const anyVisible = useWindows((s) => Object.values(s.windows).some((w) => !w.minimized && !w.closing));
  const coarse = typeof window !== "undefined" && window.matchMedia?.("(pointer: coarse)").matches;

  const frame = useRef<number | null>(null);
  const onMove = (x: number) => {
    // Touch screens never hover: no magnification there. Elsewhere, one update per frame.
    if (coarse || frame.current !== null) return;
    frame.current = requestAnimationFrame(() => {
      frame.current = null;
      magnify(x);
    });
  };
  const magnify = (x: number) => {
    const next: Record<string, number> = {};
    tiles.current.forEach((el, key) => {
      const r = el.getBoundingClientRect();
      const d = Math.abs(x - (r.left + r.width / 2));
      const f = Math.max(0, 1 - (d / REACH) ** 2);
      next[key] = 1 + MAG * f;
    });
    setScales(next);
  };

  // mouseleave doesn't always fire (a window opening under the pointer, a menu taking
  // focus): any move outside the dock settles the icons back.
  const navRef = useRef<HTMLElement | null>(null);
  const magnified = Object.keys(scales).length > 0;
  useEffect(() => {
    if (!magnified) return;
    const off = (e: PointerEvent) => {
      if (navRef.current && !navRef.current.contains(e.target as Node)) {
        if (frame.current !== null) cancelAnimationFrame(frame.current);
        frame.current = null;
        setScales({});
      }
    };
    const blur = () => setScales({});
    window.addEventListener("pointermove", off, { passive: true });
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("pointermove", off);
      window.removeEventListener("blur", blur);
    };
  }, [magnified]);

  const refFor = (key: string) => (el: HTMLElement | null) => {
    if (el) tiles.current.set(key, el);
    else tiles.current.delete(key);
  };

  // Apps you built keep a tile, open or not (newest first; on a phone the newest four sit right
  // after Home, where a thumb reaches them, and the built-in apps scroll after), and
  // any built app that's open shows too. A minimized built-in app comes back from its own icon.
  const openNames = new Map<string, { title: string; visible: boolean }>();
  for (const k of openBuilt) {
    const [name, title, min] = k.split("\u0000") as [string, string, string];
    const prev = openNames.get(name);
    openNames.set(name, { title, visible: (prev?.visible ?? false) || min === "0" });
  }
  const pinned = [...built]
    .filter((a) => !hidden.includes(a.name))
    .sort((a, b) => (PHONE ? lastOpened(b.name) - lastOpened(a.name) : 0) || b.updatedAt - a.updatedAt)
    .slice(0, PHONE ? 3 : 6)
    // The phone picks its three by last use, but keeps them in a steady order so icons don't swap places.
    .sort((a, b) => (PHONE ? a.title.localeCompare(b.title) : 0))
    .map((a) => ({ name: a.name, title: a.title }));
  // On a phone, apps beyond the newest three open from All apps.
  if (!PHONE) for (const [name, o] of openNames) if (!pinned.some((p) => p.name === name)) pinned.push({ name, title: o.title });
  const [library, setLibrary] = useState(false);
  const dockApps = PHONE ? PHONE_DOCK.filter(shown) : DOCK_ORDER.filter(shown);
  // Phones: every tile fits across the screen (a dock wider than the phone cut off Settings).
  const tileCount = 1 + pinned.length + dockApps.length + (PHONE ? 1 : DOCK_SYSTEM.length);
  // The estimate misses tile padding and separators: measure, and shrink until nothing is cut off.
  const [squeeze, setSqueeze] = useState(0);
  const BASE = PHONE
    ? Math.max(22, Math.min(BASE_SIZE, Math.floor((window.innerWidth - 16 - 12 - 12 - 4 * (tileCount + 1)) / tileCount)) - squeeze)
    : Math.max(
        30,
        Math.min(
          BASE_SIZE,
          Math.floor(
            (window.innerWidth - (chatBeside && window.innerWidth >= 1100 ? PINNED_CHAT_W : 0) - 40 - 12 * (tileCount + 1)) / tileCount,
          ),
        ),
      );
  useLayoutEffect(() => {
    const el = navRef.current;
    if (!PHONE || !el || squeeze > 16) return;
    const over = el.scrollWidth - el.clientWidth;
    if (over > 1) setSqueeze((q) => q + Math.max(1, Math.ceil(over / tileCount)));
  }, [tileCount, squeeze]);
  const unpin = (name: string) => {
    const next = [...new Set([...hidden, name])];
    writeHidden(next);
    setHidden(next);
  };
  const openMenu = (label: string, items: () => MenuItem[]) => (at: { x: number; y: number }) => {
    setScales({});
    setMenu({ label, items: items(), at });
  };
  const launchApp = (id: AppId) => {
    const app = APPS[id];
    // Clicking a running app with only minimized windows restores the most recent one.
    const wins = Object.values(useWindows.getState().windows).filter((w) => w.appId === id && !w.closing);
    const visible = wins.filter((w) => !w.minimized);
    if (wins.length && !visible.length && !app.launch) {
      const last = wins.sort((a, b) => b.z - a.z)[0]!;
      useWindows.getState().focus(last.id);
    } else if (visible.length && !app.singleton) {
      useWindows.getState().focus(visible.sort((a, b) => b.z - a.z)[0]!.id);
    } else openApp(id);
  };
  const appTile = (id: AppId) => {
    const app = APPS[id];
    const Icon = app.icon;
    const size = BASE * (scales[id] ?? 1);
    const isRunning = id === "mission-control" ? exposeOpen : running.includes(id);
    return (
      <Tile
        key={id}
        base={BASE}
        id={id}
        size={size}
        label={app.arrivesIn ? `${app.name} · ${app.arrivesIn}` : app.name}
        running={isRunning}
        dim={!!app.arrivesIn}
        anchorKey={`app:${id}`}
        tileRef={refFor(id)}
        onMenu={app.launch || app.arrivesIn ? undefined : openMenu(`${app.name} menu`, () => dockMenu(id))}
        onClick={() => launchApp(id)}
      >
        <Icon style={{ width: BASE * 0.44, height: BASE * 0.44 }} strokeWidth={1.6} />
      </Tile>
    );
  };

  const builtTile = ({ name, title }: { name: string; title: string }) => {
    const key = `built:${name}`;
    const size = BASE * (scales[key] ?? 1);
    return (
      <Tile
        key={key}
        base={BASE}
        id={key}
        size={size}
        label={title}
        // Long names end in an ellipsis under the icon ("Card Invent…"); hover has it all.
        shortLabel={shortLabel(
          title,
          pinned.map((p) => p.title),
        )}
        // Open counts minimized too, like every other app: the dot says it's still there.
        running={openNames.has(name)}
        anchorKey={key}
        tileRef={refFor(key)}
        onMenu={openMenu(`${title} menu`, () => builtMenu(name, title, () => unpin(name)))}
        onClick={() => void openForged(name)}
      >
        <AppMark name={name} title={title} size={BASE * 0.62} />
      </Tile>
    );
  };

  return (
    <nav
      ref={navRef}
      aria-label="Dock"
      onMouseMove={(e) => onMove(e.clientX)}
      onMouseLeave={() => {
        if (frame.current !== null) cancelAnimationFrame(frame.current);
        frame.current = null;
        setScales({});
      }}
      // Centered in the window area: a pinned side chat takes the right edge.
      className="k-glass k-shadow-pop absolute bottom-3 left-[calc((100vw-var(--k-right-inset,0px))/2)] z-[9000] flex max-w-[calc(100vw-var(--k-right-inset,0px)-16px)] items-end gap-[10px] rounded-[22px] max-sm:overflow-x-auto px-[12px] pt-[8px] pb-[6px] [scrollbar-width:none] max-sm:gap-[6px] max-sm:px-[8px] max-[499px]:gap-[4px] max-[499px]:px-[6px] max-[499px]:pt-[10px] max-[499px]:pb-[10px]"
      style={{ animation: "k-slide-up 620ms var(--ease-out-quint) 440ms both" }}
    >
      <Tile
        base={BASE}
        id="home"
        size={BASE * (scales.home ?? 1)}
        label="Home"
        running={!anyVisible}
        anchorKey="app:home"
        tileRef={refFor("home")}
        onMenu={openMenu("Home menu", homeMenu)}
        onClick={() => {
          useShell.getState().setDrawer(false);
          useShell.getState().setExpose(false);
          useWindows.getState().showHome();
        }}
      >
        <House style={{ width: BASE * 0.44, height: BASE * 0.44 }} strokeWidth={1.6} />
      </Tile>
      {/* Their own apps sit next to Home, on every screen size. */}
      {pinned.map(builtTile)}
      {pinned.length > 0 && (
        <div className="mx-[3px] mb-[6px] h-[34px] w-px self-end bg-white/[0.1] max-[499px]:mx-px max-[499px]:h-[24px]" />
      )}
      {dockApps.map(appTile)}
      {menu && <PopMenu above center at={menu.at} label={menu.label} onClose={closeMenu} items={menu.items} />}
      {PHONE ? (
        <Tile
          base={BASE}
          id="library"
          size={BASE}
          label="All apps"
          running={false}
          anchorKey="app:library"
          tileRef={refFor("library")}
          onClick={() => setLibrary(true)}
        >
          <LayoutGrid style={{ width: BASE * 0.44, height: BASE * 0.44 }} strokeWidth={1.6} />
        </Tile>
      ) : (
        <>
          <div className="mx-[3px] mb-[6px] h-[34px] w-px self-end bg-white/[0.1] max-[499px]:mx-px max-[499px]:h-[24px]" />
          {DOCK_SYSTEM.map(appTile)}
          {/* Every app, one tap away on an iPad with no keyboard for Spotlight. */}
          <Tile
            base={BASE}
            id="library"
            size={BASE}
            label="All apps"
            running={false}
            anchorKey="app:library"
            tileRef={refFor("library")}
            onClick={() => setLibrary(true)}
          >
            <LayoutGrid style={{ width: BASE * 0.44, height: BASE * 0.44 }} strokeWidth={1.6} />
          </Tile>
        </>
      )}
      {library && (
        <AppLibrary
          built={[...built]
            .sort((a, b) => b.updatedAt - a.updatedAt)
            .map((a) => ({ name: a.name, title: a.title, open: openNames.has(a.name) }))}
          apps={[...DOCK_ORDER, ...DOCK_SYSTEM].filter(shown)}
          running={running}
          onClose={() => setLibrary(false)}
          onApp={(id) => {
            setLibrary(false);
            launchApp(id);
          }}
          onBuilt={(name) => {
            setLibrary(false);
            void openForged(name);
          }}
        />
      )}
    </nav>
  );
}

/** The full app list (phones, iPads, anyone without Spotlight to hand): every app with its name, four across, like a phone's home screen. */
function AppLibrary({
  built,
  apps,
  running,
  onClose,
  onApp,
  onBuilt,
}: {
  built: { name: string; title: string; open: boolean }[];
  apps: AppId[];
  running: string[];
  onClose: () => void;
  onApp: (id: AppId) => void;
  onBuilt: (name: string) => void;
}) {
  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [onClose]);
  const cell = (key: string, label: string, open: boolean, icon: ReactNode, run: () => void) => (
    <button
      key={key}
      aria-label={label}
      onClick={run}
      className="flex min-w-0 flex-col items-center gap-1.5 rounded-[14px] py-2 active:bg-white/[0.06]"
    >
      <span className="relative grid size-[56px] place-items-center rounded-[28%] bg-gradient-to-b from-[var(--k-tile-hi)] to-[var(--k-tile-lo)] text-ink/90 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.09),0_6px_16px_rgb(0_0_0/0.35)]">
        {icon}
        {open && <span className="absolute -bottom-[6px] size-[4px] rounded-full bg-accent" />}
      </span>
      <span className="w-full truncate text-center text-[11.5px] leading-[14px] text-ink/85">{label}</span>
    </button>
  );
  // On the body: the dock's own slide-in transform would pin a fixed sheet to the dock.
  return createPortal(
    <div className="fixed inset-0 z-[9001]" onClick={onClose}>
      <div
        role="dialog"
        aria-label="All apps"
        onClick={(e) => e.stopPropagation()}
        className="k-glass-strong k-shadow-pop absolute right-2 bottom-[88px] left-2 max-h-[70vh] sm:mx-auto sm:w-[560px] animate-k-fade overflow-y-auto rounded-[22px] p-3 [scrollbar-width:none]"
      >
        {built.length > 0 && (
          <>
            <div className="k-label mb-1 px-1">Your apps</div>
            <div className="mb-3 grid grid-cols-4 gap-1">
              {built.map((b) =>
                cell(`built:${b.name}`, b.title, b.open, <AppMark name={b.name} title={b.title} size={30} />, () => onBuilt(b.name)),
              )}
            </div>
          </>
        )}
        <div className="k-label mb-1 px-1">Kestrel</div>
        <div className="grid grid-cols-4 gap-1">
          {apps.map((id) => {
            const app = APPS[id];
            const Icon = app.icon;
            return cell(id, app.name, running.includes(id), <Icon className="size-[25px]" strokeWidth={1.6} />, () => onApp(id));
          })}
        </div>
      </div>
    </div>,
    document.body,
  );
}
