import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/obsidian.css";
import { Desktop } from "./Desktop";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { SafeMode } from "./components/SafeMode";
import { beginBoot } from "./lib/bootGuard";

beginBoot();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary fallback={(error) => <SafeMode error={error} />}>
      <Desktop />
    </ErrorBoundary>
  </StrictMode>,
);
