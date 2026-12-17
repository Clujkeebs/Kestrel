import type { WalletEntry } from "@kestrel/protocols";

/**
 * The grey line under a saved card's name. Skips the brand and last 4 when the name already
 * says them ("Visa 4242" over "Visa •••• 4242" reads twice), and leaves out empty parts.
 */
export function cardLine(e: Pick<WalletEntry, "label" | "brand" | "last4" | "exp">): string {
  const brand = e.brand ?? "Card";
  const label = e.label.toLowerCase();
  const named = !!e.last4 && label.includes(e.last4) && label.includes(brand.toLowerCase());
  const parts = [named ? "" : `${brand}${e.last4 ? ` •••• ${e.last4}` : ""}`, e.exp ? `Expires ${e.exp}` : ""];
  return parts.filter(Boolean).join(" · ");
}
