import { readFileSync } from "node:fs";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// `vite preview` serves dist/ under the same CSP as production (single source: public/_headers),
// so a policy violation shows up locally as a console error instead of after deploy.
const csp = /Content-Security-Policy:\s*(.+)/
  .exec(readFileSync(new URL("./public/_headers", import.meta.url), "utf8"))?.[1]
  ?.trim()
  // Local preview is plain http.
  .replace("; upgrade-insecure-requests", "");

const previewCsp: Plugin = {
  name: "kestrel-preview-csp",
  configurePreviewServer(server) {
    server.middlewares.use((_req, res, next) => {
      if (csp) res.setHeader("Content-Security-Policy", csp);
      next();
    });
  },
};

// Prerendered HTML entries for every page; server.mjs serves them and the small /api.
export default defineConfig({
  plugins: [react(), tailwindcss(), previewCsp],
  server: { port: 1430, strictPort: true },
  preview: { port: 4173 },
  build: {
    target: "es2022",
    // Keep fonts and images as files rather than data: URIs.
    assetsInlineLimit: 0,
    rollupOptions: {
      input: {
        main: "index.html",
        features: "features/index.html",
        agents: "agents/index.html",
        pricing: "pricing/index.html",
        about: "about/index.html",
        "use-cases": "use-cases/index.html",
        "download": "download/index.html",
        "guide": "guide/index.html",
        "changelog": "changelog/index.html",
        "security": "security/index.html",
        "status": "status/index.html",
        "contact": "contact/index.html",
        notFound: "404.html",
        terms: "terms.html",
        privacy: "privacy.html",
      },
    },
  },
});
