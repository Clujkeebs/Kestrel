// Inlines server-rendered markup into dist/*.html so the static site ships real content
// (crawlers, link previews, no-JS readers) and the client hydrates instead of painting from empty.
import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { fileURLToPath, pathToFileURL } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const ssrDir = join(root, ".ssr");
const { render } = await import(pathToFileURL(join(ssrDir, "entry-server.js")).href);

const pages = [
  ["index.html", "home"],
  ["features/index.html", "features"],
  ["agents/index.html", "agents"],
  ["pricing/index.html", "pricing"],
  ["about/index.html", "about"],
  ["404.html", "404"],
  ["terms.html", "terms"],
  ["privacy.html", "privacy"],
];
for (const [file, page] of pages) {
  const path = join(root, "dist", file);
  const html = await readFile(path, "utf8");
  const marker = '<div id="root"></div>';
  if (!html.includes(marker)) throw new Error(`prerender: no empty #root in ${file}`);
  await writeFile(path, html.replace(marker, `<div id="root">${render(page)}</div>`));
  console.log(`prerendered dist/${file}`);
}
// /privacy and /terms (no .html) work too: the same page as privacy/index.html.
for (const name of ["privacy", "terms"]) {
  await mkdir(join(root, "dist", name), { recursive: true });
  await writeFile(join(root, "dist", name, "index.html"), await readFile(join(root, "dist", `${name}.html`), "utf8"));
  console.log(`copied dist/${name}/index.html`);
}
await rm(ssrDir, { recursive: true, force: true });
