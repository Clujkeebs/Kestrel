import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Builds the widget sandbox runtime as ONE classic IIFE script into public/__generated__/.
// It is loaded by public/widget-host.html inside <iframe sandbox="allow-scripts">.
export default defineConfig({
  plugins: [react()],
  publicDir: false,
  define: { "process.env.NODE_ENV": JSON.stringify("production") },
  build: {
    outDir: "public/__generated__",
    emptyOutDir: true,
    target: "es2022",
    lib: { entry: "src/widget-host/main.tsx", name: "KestrelWidgetHost", formats: ["iife"], fileName: () => "widget-host.js" },
    rollupOptions: { output: { inlineDynamicImports: true } },
  },
});
