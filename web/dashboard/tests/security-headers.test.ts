/**
 * The pages under the Content-Security-Policy they are served with.
 *
 * A policy that forgets something breaks the site only where the headers are
 * sent, which is not the dev server: a missing widget or a missing crab would
 * first be seen in production. So these open the built site with its headers
 * and ask the browser what it refused.
 *
 * Requires a built frontend (`bun run build`) and Google Chrome. Skips with a
 * clear message rather than failing when either is missing.
 */
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import type { Browser } from "playwright";

import { contentSecurityPolicy, headersFile } from "../security-headers";
import { stubTurnstile } from "./turnstile-stub";

const API_BASE = "https://api.battlecrab.com/api/v1";
const DIST = new URL("../dist", import.meta.url).pathname;
const distBuilt = await Bun.file(`${DIST}/index.html`).exists();

let browser: Browser | null = null;
let server: ReturnType<typeof Bun.serve> | null = null;

/** The headers of the `/*` rule, as both servers read them. */
function pageHeaders(file: string): Record<string, string> {
  const rule = file.split("\n\n")[0]!.split("\n").slice(1);
  return Object.fromEntries(
    rule
      .filter((line) => line.startsWith("  "))
      .map((line) => {
        const at = line.indexOf(": ");
        return [line.slice(2, at), line.slice(at + 2)];
      }),
  );
}

beforeAll(async () => {
  if (!distBuilt) return;
  const { chromium } = await import("playwright");
  try {
    browser = await chromium.launch({ channel: "chrome" });
  } catch {
    browser = null;
    return;
  }
  // Made here rather than read from dist/_headers, so that a change to the
  // policy is tested without another build.
  const html = await Bun.file(`${DIST}/index.html`).text();
  const headers = pageHeaders(headersFile(html, API_BASE));
  server = Bun.serve({
    port: 0,
    async fetch(request) {
      const { pathname } = new URL(request.url);
      const file = Bun.file(DIST + (pathname === "/" ? "/index.html" : pathname));
      const body = (await file.exists()) ? file : Bun.file(`${DIST}/index.html`);
      return new Response(body, { headers });
    },
  });
});

afterAll(async () => {
  await browser?.close();
  server?.stop();
});

function skip(): boolean {
  if (!distBuilt) {
    console.warn("skipped: run `bun run build` first");
    return true;
  }
  if (!browser || !server) {
    console.warn("skipped: Google Chrome not available");
    return true;
  }
  return false;
}

/** Opens `path` as an admin and returns the page with everything refused. */
async function open(path: string, signedIn: boolean) {
  const page = await browser!.newPage({ viewport: { width: 1200, height: 900 } });
  await stubTurnstile(page);
  await page.route("**/api/v1/**", (route) => {
    const { pathname } = new URL(route.request().url());
    const json = (status: number, body: unknown) =>
      route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
    if (pathname.endsWith("/auth/me")) {
      return signedIn
        ? json(200, { email: "admin@example.com", isVerified: true, isAdmin: true })
        : json(401, { error: { code: "unauthorized", message: "no session" } });
    }
    if (pathname.endsWith("/server/status")) return json(200, { online: true, playersOnline: 7 });
    return json(404, { error: { code: "not_found", message: "unstubbed" } });
  });
  await page.addInitScript(() => {
    const refused: string[] = [];
    Object.assign(window, { refused });
    document.addEventListener("securitypolicyviolation", (e) => {
      refused.push(`${e.effectiveDirective} ${e.blockedURI}`);
    });
  });
  await page.goto(`http://localhost:${server!.port}${path}`, { waitUntil: "load" });
  await page.waitForTimeout(500);
  const refused = () =>
    page.evaluate(() => (window as unknown as { refused: string[] }).refused.slice());
  return { page, refused };
}

describe("security headers", () => {
  test("the policy allows nothing inline but the page's own script", () => {
    const policy = contentSecurityPolicy("<script>a()</script><script src='x'></script>", API_BASE);
    const scripts = policy.split("; ").find((d) => d.startsWith("script-src"));
    expect(scripts).toBe(
      "script-src 'self' 'sha256-qVpDBgj7bpq5hMAcGp3AOc79J3Y1Z4HvySTwKrWDoy4=' https://challenges.cloudflare.com",
    );
    expect(policy).not.toContain("unsafe");
  });

  test("an API on another origin can be called, one on the site's own needs no entry", () => {
    expect(contentSecurityPolicy("", API_BASE)).toContain(
      "connect-src 'self' https://api.battlecrab.com blob:",
    );
    expect(contentSecurityPolicy("", "/api/v1")).toContain("connect-src 'self' blob:");
  });

  test("no line is longer than Cloudflare reads", async () => {
    const html = distBuilt ? await Bun.file(`${DIST}/index.html`).text() : "";
    for (const line of headersFile(html, API_BASE).split("\n")) {
      expect(line.length).toBeLessThan(2000);
    }
  });

  test("the landing page draws its crab, and nothing is refused", async () => {
    if (skip()) return;
    const { page, refused } = await open("/", false);
    // The theme script is inline, and runs only if the policy knows its hash.
    expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBeTruthy();
    await page.waitForSelector("canvas", { timeout: 15_000 });
    await page.waitForTimeout(1500);
    expect(await refused()).toEqual([]);
    await page.close();
  }, 30_000);

  for (const path of ["/register", "/forgot-password"]) {
    test(`${path} loads the captcha`, async () => {
      if (skip()) return;
      const { page, refused } = await open(path, false);
      expect(await page.evaluate(() => "turnstile" in window)).toBe(true);
      expect(await refused()).toEqual([]);
      await page.close();
    }, 30_000);
  }

  for (const path of ["/download", "/changes", "/changes/skills", "/account", "/admin"]) {
    test(`${path} needs nothing the policy refuses`, async () => {
      if (skip()) return;
      const { page, refused } = await open(path, true);
      expect(await page.locator("main, h1").count()).toBeGreaterThan(0);
      expect(await refused()).toEqual([]);
      await page.close();
    }, 30_000);
  }

  test("a script or a frame from elsewhere is refused", async () => {
    if (skip()) return;
    const { page, refused } = await open("/download", false);
    await page.evaluate(() => {
      const script = document.createElement("script");
      script.src = "https://evil.example/x.js";
      const frame = document.createElement("iframe");
      frame.src = "https://evil.example/";
      const inline = document.createElement("script");
      inline.textContent = "window.pwned = true";
      document.body.append(script, frame, inline);
    });
    await page.waitForTimeout(300);
    expect(await page.evaluate(() => "pwned" in window)).toBe(false);
    expect((await refused()).length).toBe(3);
    await page.close();
  }, 30_000);
});
