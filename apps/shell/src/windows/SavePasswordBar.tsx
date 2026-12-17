import { useEffect, useState } from "react";
import { KeyRound } from "lucide-react";
import type { WalletLoginOffer } from "@kestrel/protocols";
import { wallet } from "../lib/host";
import { useGhostTabs } from "../stores/ghostTabStore";

const host = (site: string) => {
  try {
    return new URL(site).hostname.replace(/^www\./, "");
  } catch {
    return site;
  }
};

/**
 * "Save password?" after you sign in to a site in the Browser. The password itself stays in
 * Rust: this bar only sees the site and username, and never shows for a login already saved.
 */
export function SavePasswordBar({ realmId, remote, onDone }: { realmId: string; remote: boolean; onDone: (note: string) => void }) {
  const at = useGhostTabs((s) => s.offers[realmId]);
  const [offer, setOffer] = useState<WalletLoginOffer | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!at) return;
    let live = true;
    wallet
      .loginOffer(realmId)
      .then((o) => live && setOffer(o))
      .catch(() => live && setOffer(null));
    return () => {
      live = false;
    };
  }, [at, realmId]);

  if (!offer) return null;
  const answer = async (save: boolean) => {
    setBusy(true);
    try {
      const said = await wallet.answerLoginOffer(realmId, save);
      if (save) onDone(said);
    } catch (e) {
      onDone(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
      setOffer(null);
    }
  };
  const who = offer.username ? <span className="font-medium">{offer.username}</span> : "this login";
  return (
    <div
      role="dialog"
      aria-label="Save password"
      className={`flex flex-wrap items-center gap-2 bg-accent/10 px-3 py-2 text-[12px] text-ink ${remote ? "order-1" : "rounded-[8px]"}`}
    >
      <KeyRound className="size-4 shrink-0 text-accent" />
      <span className="min-w-0 flex-1">
        {offer.state === "changed" ? "Update the saved password for " : "Save the password for "}
        {who} on {host(offer.site)}? It's encrypted in Passwords &amp; cards.
      </span>
      <button className="k-btn !h-7 shrink-0 !text-[11.5px]" disabled={busy} onClick={() => void answer(false)}>
        Not now
      </button>
      <button className="k-btn k-btn-accent !h-7 shrink-0 !text-[11.5px]" disabled={busy} onClick={() => void answer(true)}>
        {offer.state === "changed" ? "Update" : "Save"}
      </button>
    </div>
  );
}
