import { StrictMode } from "react";
import { createRoot, hydrateRoot } from "react-dom/client";
import { Legal } from "./Legal";
import "./styles.css";

const page = document.body.dataset.page === "privacy" ? "privacy" : "terms";
const root = document.getElementById("root")!;
const app = (
  <StrictMode>
    <Legal page={page} />
  </StrictMode>
);

if (root.hasChildNodes()) hydrateRoot(root, app);
else createRoot(root).render(app);
