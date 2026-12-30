/**
 * The site's security headers, written into `dist/_headers` by build.ts.
 *
 * Two servers send them: Cloudflare, which reads that file itself, and
 * dashboard_api, which embeds dist/ and reads the `/*` rule from it
 * (crates/dashboard_api/src/headers.rs).
 *
 * To use something new from another host, or a new kind of thing (a worker,
 * WebAssembly, a web font), allow it here. tests/security-headers.test.ts opens
 * the pages under this policy.
 */
import { createHash } from "node:crypto";

/** Loads and runs the Turnstile widget: a script, which then opens a frame. */
const TURNSTILE = "https://challenges.cloudflare.com";

/** Inline scripts are allowed one by one, by the hash of their exact text. */
function inlineScriptHashes(html: string): string[] {
  return [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map(
    ([, code = ""]) => `'sha256-${createHash("sha256").update(code).digest("base64")}'`,
  );
}

/** Another origin the site calls; nothing for an API on the site's own. */
function apiOrigin(apiBaseUrl: string): string[] {
  return /^https?:/.test(apiBaseUrl) ? [new URL(apiBaseUrl).origin] : [];
}

/** `html` is the built index.html: the policy names its inline scripts. */
export function contentSecurityPolicy(html: string, apiBaseUrl: string): string {
  const directives: Record<string, string[]> = {
    "default-src": ["'self'"],
    "script-src": ["'self'", ...inlineScriptHashes(html), TURNSTILE],
    "frame-src": [TURNSTILE],
    // blob: the 3D crab unpacks its textures from the model into blobs, and
    // reads them back with fetch() or as images. data: its glow pictures.
    "connect-src": ["'self'", ...apiOrigin(apiBaseUrl), "blob:", "data:"],
    "img-src": ["'self'", "blob:", "data:"],
    "object-src": ["'none'"],
    "base-uri": ["'none'"],
    "form-action": ["'self'"],
    "frame-ancestors": ["'none'"],
  };
  return Object.entries(directives)
    .map(([name, sources]) => `${name} ${sources.join(" ")}`)
    .join("; ");
}

/**
 * A Cloudflare `_headers` file. dashboard_api reads only the first rule and has
 * cache times of its own (crates/dashboard_api/src/web.rs).
 *
 * Bun puts a hash of the content in every file name except index.html, so the
 * rest can be cached for good. index.html must not be, or a deploy leaves
 * clients on an old page that asks for deleted files.
 *
 * HSTS is without includeSubDomains: that would decide for every other host
 * under the domain too.
 */
export function headersFile(html: string, apiBaseUrl: string): string {
  const forever = "Cache-Control: public, max-age=31536000, immutable";
  const rules: Record<string, string[]> = {
    "/*": [
      `Content-Security-Policy: ${contentSecurityPolicy(html, apiBaseUrl)}`,
      "Strict-Transport-Security: max-age=31536000",
      "X-Content-Type-Options: nosniff",
      "X-Frame-Options: DENY",
      "Referrer-Policy: strict-origin-when-cross-origin",
      "Cross-Origin-Opener-Policy: same-origin",
      "Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=(), usb=()",
    ],
    "/index.html": ["Cache-Control: public, max-age=0, must-revalidate"],
    "/*.js": [forever],
    "/*.css": [forever],
    "/*.webp": [forever],
    "/*.svg": [forever],
    "/*.png": [forever],
  };
  return Object.entries(rules)
    .map(([path, headers]) => `${path}\n${headers.map((h) => `  ${h}\n`).join("")}`)
    .join("\n");
}
