// Must run before `cargo build`: rust-embed bakes `dist/` into dashboard_api.
import { rm } from "node:fs/promises";
import tailwind from "bun-plugin-tailwind";

import { headersFile } from "./security-headers";

const outdir = "./dist";

// Opt-in: the map is embedded into the binary too, and is several times larger
// than the bundle.
const sourcemap = process.env.SOURCEMAP === "1";

// Must be absolute, and that API's `AllowedOrigins` must list this site.
const apiBaseUrl = process.env.API_BASE_URL ?? "https://api.battlecrab.com/api/v1";

// Public. The default is Cloudflare's always-passing test key.
const turnstileSiteKey = process.env.TURNSTILE_SITE_KEY ?? "1x00000000000000000000AA";

await rm(outdir, { recursive: true, force: true });

const result = await Bun.build({
  entrypoints: ["./index.html"],
  outdir,
  target: "browser",
  minify: true,
  // Keeps three.js, loaded by `import()`, out of what every page loads.
  splitting: true,
  sourcemap: sourcemap ? "linked" : "none",
  // Without this React bundles its development build.
  define: {
    "process.env.NODE_ENV": JSON.stringify("production"),
    // A bare identifier, not process.env.* — see the comment in src/lib/api.ts.
    __API_BASE__: JSON.stringify(apiBaseUrl),
    __TURNSTILE_SITE_KEY__: JSON.stringify(turnstileSiteKey),
  },
  // The cache headers rely on content-hashed names. Relative asset URLs, Bun's
  // default, give a blank page on a hard refresh of a nested route.
  publicPath: "/",
  naming: {
    entry: "[dir]/[name].[ext]",
    chunk: "[name]-[hash].[ext]",
    asset: "[name]-[hash].[ext]",
  },
  plugins: [tailwind],
});

if (!result.success) {
  console.error("build failed");
  for (const log of result.logs) console.error(log);
  process.exit(1);
}

// Copied, not imported: index.html and crawlers' caches need this exact name.
const OG_IMAGE = "og-image.jpg";
const ogImage = Bun.file(`./assets/${OG_IMAGE}`);

if (!(await ogImage.exists())) {
  console.error(`build failed: assets/${OG_IMAGE} is missing — run \`bun run og-image\``);
  process.exit(1);
}
await Bun.write(`${outdir}/${OG_IMAGE}`, ogImage);

const html = await Bun.file(`${outdir}/index.html`).text();
await Bun.write(`${outdir}/_headers`, headersFile(html, apiBaseUrl));

const total = result.outputs.reduce((sum, output) => sum + output.size, 0);
console.log(`built ${result.outputs.length} files (${(total / 1024).toFixed(1)} KiB) -> ${outdir}`);
console.log(`copied ${OG_IMAGE} (${(ogImage.size / 1024).toFixed(1)} KiB)`);
