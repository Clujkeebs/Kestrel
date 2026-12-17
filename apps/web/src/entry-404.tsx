import { StrictMode } from "react";
import { createRoot, hydrateRoot } from "react-dom/client";
import { NotFound } from "./NotFound";
import "./styles.css";

const root = document.getElementById("root")!;
const app = (
  <StrictMode>
    <NotFound />
  </StrictMode>
);

if (root.hasChildNodes()) hydrateRoot(root, app);
else createRoot(root).render(app);
