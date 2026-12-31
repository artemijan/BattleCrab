// build.ts writes these into `dist/_headers`, which Cloudflare and
// dashboard_api (headers.rs) both read. A new host or a new kind of resource
// must be allowed here.
import { createHash } from "node:crypto";

const TURNSTILE = "https://challenges.cloudflare.com";

function inlineScriptHashes(html: string): string[] {
  return [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map(
    ([, code = ""]) => `'sha256-${createHash("sha256").update(code).digest("base64")}'`,
  );
}

/** Another origin the site calls; nothing for an API on the site's own. */
function apiOrigin(apiBaseUrl: string): string[] {
  return /^https?:/.test(apiBaseUrl) ? [new URL(apiBaseUrl).origin] : [];
}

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
 * dashboard_api reads only the first rule. index.html must not be cached, or
 * after a deploy old pages ask for deleted files. HSTS has no
 * includeSubDomains, which would decide for every other host of the domain.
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
