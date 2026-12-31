// The production bundle calls the real API origin: every request not stubbed is
// aborted, so no test reaches a real server.
import type { BrowserContextOptions, Locator, Page, Route } from "playwright";

import type { Account, ApiErrorCode } from "../../src/lib/api";
import { newContext, siteOrigin } from "./browser";
import { stubTurnstile } from "./turnstile";

const API_PATH = "/api/v1";

export type Reply = { status: number; body?: unknown };

export type Call = {
  method: string;
  /** Decoded, and without `/api/v1`. */
  path: string;
  query: URLSearchParams;
  body: unknown;
};

export type Stub = Reply | ((call: Call) => Reply | Promise<Reply>);

export const ok = (body: unknown, status = 200): Reply => ({ status, body });

export const NO_CONTENT: Reply = { status: 204 };

export const apiError = (code: ApiErrorCode, status: number, message = "stubbed"): Reply => ({
  status,
  body: { error: { code, message } },
});

export const session = (account: Account | null): Reply =>
  account ? ok(account) : apiError("unauthorized", 401);

type OpenOptions = Pick<
  BrowserContextOptions,
  "viewport" | "userAgent" | "isMobile" | "hasTouch" | "deviceScaleFactor"
> & {
  /** Who is signed in; nobody by default. */
  account?: Account | null;
  /** By method and path: `"GET /account/characters"`. Anything else gets a 404. */
  stubs?: Record<string, Stub>;
  clock?: boolean;
  /** The captcha waits for `solveCaptcha`. */
  manualCaptcha?: boolean;
  init?: () => void;
};

/** Opens `path`. `calls("POST /auth/login")` are the requests made so far. */
export async function openPage(path: string, options: OpenOptions = {}) {
  const { account = null, stubs, clock, manualCaptcha = false, init, ...contextOptions } = options;
  const table: Record<string, Stub> = {
    "GET /auth/me": session(account),
    "GET /server/status": ok({ online: true, playersOnline: 0 }),
    ...stubs,
  };
  const made: Call[] = [];

  const answer = async (route: Route) => {
    const request = route.request();
    const url = new URL(request.url());
    const call: Call = {
      method: request.method(),
      path: decodeURIComponent(url.pathname.slice(API_PATH.length)),
      query: url.searchParams,
      body: request.postData() ? request.postDataJSON() : null,
    };
    made.push(call);
    const stub = table[`${call.method} ${call.path}`] ?? apiError("not_found", 404, "unstubbed");
    const { status, body } = typeof stub === "function" ? await stub(call) : stub;
    await route.fulfill({
      status,
      contentType: "application/json",
      body: body === undefined ? "" : JSON.stringify(body),
    });
  };

  const context = await newContext({
    viewport: { width: 1200, height: 900 },
    ...contextOptions,
  });
  // Playwright asks the page's routes first, so this gets what they leave.
  await context.route(
    (url) => /^https?:$/.test(url.protocol) && url.origin !== siteOrigin,
    (route) => route.abort(),
  );
  const page = await context.newPage();
  await page.route((url) => url.pathname.startsWith(`${API_PATH}/`), answer);
  await stubTurnstile(page, manualCaptcha);
  if (clock) await page.clock.install();
  if (init) await page.addInitScript(init);

  await page.goto(siteOrigin + path, { waitUntil: "load" });
  await page.locator("main").waitFor();

  const calls = (key: string) => made.filter((call) => `${call.method} ${call.path}` === key);
  return { page, calls };
}

export async function see(scope: Page | Locator, text: string | RegExp): Promise<void> {
  await scope.getByText(text).filter({ visible: true }).first().waitFor();
}

/** All text under `selector`, hidden or not. */
export async function textOf(page: Page, selector = "body"): Promise<string> {
  return (await page.locator(selector).first().textContent()) ?? "";
}

export function hrefs(page: Page, selector = "body"): Promise<string[]> {
  return page
    .locator(`${selector} a`)
    .evaluateAll((links) => links.map((a) => a.getAttribute("href") ?? ""));
}
