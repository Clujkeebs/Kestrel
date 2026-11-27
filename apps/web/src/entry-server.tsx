import { StrictMode } from "react";
import { renderToString } from "react-dom/server";
import { App } from "./App";
import { NotFound } from "./NotFound";

/** Build-time only (scripts/prerender.mjs): renders each page to static HTML for hydration. */
export function render(page: "home" | "404"): string {
  return renderToString(<StrictMode>{page === "home" ? <App /> : <NotFound />}</StrictMode>);
}
