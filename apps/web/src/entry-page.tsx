import { StrictMode } from "react";
import { createRoot, hydrateRoot } from "react-dom/client";
import { Page } from "./App";
import type { PageName } from "./site";
import "./styles.css";

// Reveal animations only hide content once JS is known to run.
document.documentElement.classList.add("js");

const page = (document.body.dataset.page ?? "home") as PageName;
const root = document.getElementById("root")!;
const app = (
  <StrictMode>
    <Page page={page} />
  </StrictMode>
);

if (root.hasChildNodes()) hydrateRoot(root, app);
else createRoot(root).render(app);
