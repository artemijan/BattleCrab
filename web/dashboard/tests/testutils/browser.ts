/**
 * One browser and one server of the built site for the whole run.
 *
 * On a workstation the browser is the installed Google Chrome. In CI it is the
 * Chromium that belongs to the Playwright version in bun.lock, which
 * deploy.yml installs, so that a new Chrome cannot fail a push.
 *
 * The site is served with the headers it has in production, so every test runs
 * under its Content-Security-Policy.
 */
import {
  chromium,
  type Browser,
  type BrowserContext,
  type BrowserContextOptions,
} from "playwright";

import { headersFile } from "../../security-headers";
import { atRunEnd } from "./cleanup";
import { DIST, distMissing, indexHtml, testUnless } from "./dist";

/** Below the tests' own limit, so that a wait that fails says what it waited for. */
const WAIT_MS = 10_000;
const TEST_MS = 30_000;

async function launch(): Promise<Browser | string> {
  if (distMissing !== null) return distMissing;
  try {
    return await chromium.launch({ channel: process.env.CI ? "chromium" : "chrome" });
  } catch (error) {
    return `no browser: ${String(error).split("\n")[0]}`;
  }
}

const launched = await launch();

/** The headers of the `/*` rule of a `_headers` file, as both servers read them. */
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

/** The API this build calls: build.ts wrote its origin into dist/_headers. */
async function builtApiBase(): Promise<string> {
  const file = Bun.file(`${DIST}/_headers`);
  const written = (await file.exists()) ? await file.text() : "";
  const origin = /connect-src 'self' (https?:\S+)/.exec(written)?.[1] ?? "";
  return `${origin}/api/v1`;
}

async function serveSite() {
  // Made here rather than read from dist/_headers, so that a change to the
  // policy is tested without another build.
  const headers = pageHeaders(headersFile(indexHtml, await builtApiBase()));
  return Bun.serve({
    port: 0,
    async fetch(request) {
      const { pathname } = new URL(request.url);
      const file = Bun.file(DIST + (pathname === "/" ? "/index.html" : pathname));
      // Unknown paths get index.html, as in crates/dashboard_api/src/web.rs.
      const body = (await file.exists()) ? file : Bun.file(`${DIST}/index.html`);
      return new Response(body, { headers });
    },
  });
}

const server = typeof launched === "string" ? null : await serveSite();

atRunEnd.push(async () => {
  if (typeof launched !== "string") await launched.close();
  await server?.stop(true);
});

/** Where the built site is served. */
export const siteOrigin = `http://localhost:${server?.port ?? 0}`;

const contexts: BrowserContext[] = [];

/** A fresh browser profile, closed when the current test ends. */
export async function newContext(options: BrowserContextOptions): Promise<BrowserContext> {
  if (typeof launched === "string") throw new Error(launched);
  const context = await launched.newContext(options);
  contexts.push(context);
  context.setDefaultTimeout(WAIT_MS);
  return context;
}

/** A test of the built site in the browser. */
export function browserTest(name: string, run: () => Promise<void>, timeout = TEST_MS): void {
  const closing = async () => {
    try {
      await run();
    } finally {
      await Promise.all(contexts.splice(0).map((context) => context.close()));
    }
  };
  testUnless(typeof launched === "string" ? launched : null, name, closing, timeout);
}

/** Reads until the value is `ok`, for what Playwright has no wait of its own. */
export async function until<T>(
  what: string,
  read: () => T | Promise<T>,
  ok: (value: T) => boolean,
): Promise<T> {
  const deadline = Date.now() + WAIT_MS;
  for (;;) {
    const value = await read();
    if (ok(value)) return value;
    if (Date.now() > deadline) {
      throw new Error(`timed out waiting for ${what}, the last value: ${JSON.stringify(value)}`);
    }
    await Bun.sleep(20);
  }
}
