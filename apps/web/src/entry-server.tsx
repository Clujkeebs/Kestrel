import { StrictMode } from "react";
import { renderToString } from "react-dom/server";
import { App } from "./App";
import { NotFound } from "./NotFound";
import { Legal } from "./Legal";

/** Build-time only (scripts/prerender.mjs): renders each page to static HTML for hydration. */
export function render(page: "home" | "404" | "terms" | "privacy"): string {
  const body = page === "home" ? <App /> : page === "terms" || page === "privacy" ? <Legal page={page} /> : <NotFound />;
  return renderToString(<StrictMode>{body}</StrictMode>);
}
