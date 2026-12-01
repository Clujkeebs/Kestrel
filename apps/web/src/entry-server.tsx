import { StrictMode } from "react";
import { renderToString } from "react-dom/server";
import { Page } from "./App";
import { NotFound } from "./NotFound";
import { Legal } from "./Legal";

/** Build-time only (scripts/prerender.mjs): renders each page to static HTML for hydration. */
export function render(page: "home" | "features" | "agents" | "pricing" | "about" | "404" | "terms" | "privacy"): string {
  const body =
    page === "terms" || page === "privacy" ? <Legal page={page} /> : page === "404" ? <NotFound /> : <Page page={page} />;
  return renderToString(<StrictMode>{body}</StrictMode>);
}
