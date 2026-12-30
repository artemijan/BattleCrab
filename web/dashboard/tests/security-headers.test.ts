/**
 * The pages under the Content-Security-Policy they are served with.
 *
 * A policy that forgets something breaks the site only where the headers are
 * sent, which is not the dev server: a missing widget or a missing crab would
 * first be seen in production. So these open the built site with its headers
 * (`testutils/browser.ts`) and ask the browser what it refused.
 */
import { describe, expect, test } from "bun:test";

import type { Account } from "../src/lib/api";
import { contentSecurityPolicy, headersFile } from "../security-headers";
import { ok, openPage, see } from "./testutils/api";
import { browserTest, until } from "./testutils/browser";
import { distTest, indexHtml } from "./testutils/dist";
import { ADMIN } from "./testutils/fixtures";

const API_BASE = "https://api.battlecrab.com/api/v1";

/** Opens `path` with a list of everything the policy refused. */
async function open(path: string, account: Account | null) {
  const { page } = await openPage(path, {
    account,
    stubs: {
      "GET /account/game-accounts": ok([]),
      "GET /account/characters": ok([]),
      "GET /admin/accounts": ok({ total: 0, accounts: [] }),
    },
    init: () => {
      const refused: string[] = [];
      Object.assign(window, { refused });
      document.addEventListener("securitypolicyviolation", (e) => {
        refused.push(`${e.effectiveDirective} ${e.blockedURI}`);
      });
    },
  });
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

  distTest("no line is longer than Cloudflare reads", async () => {
    for (const line of headersFile(indexHtml, API_BASE).split("\n")) {
      expect(line.length).toBeLessThan(2000);
    }
  });

  browserTest(
    "the landing page draws its crab, and nothing is refused",
    async () => {
      const { page, refused } = await open("/", null);
      // The theme script is inline, and runs only if the policy knows its hash.
      expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBeTruthy();
      // The still picture goes once the model and all its textures are loaded.
      await page
        .getByAltText("BattleCrab: a crab warrior")
        .waitFor({ state: "hidden", timeout: 30_000 });
      expect(await page.locator("canvas").count()).toBe(1);
      expect(await refused()).toEqual([]);
    },
    60_000,
  );

  for (const [path, account, shows] of [
    ["/register", null, "Create your account"],
    ["/forgot-password", null, "Reset your password"],
    ["/download", ADMIN, "Download BattleCrab"],
    ["/changes", ADMIN, "What's different here"],
    ["/changes/skills", ADMIN, "Sorcerer and Feoh skills"],
    ["/account", ADMIN, "No game accounts yet"],
    ["/admin", ADMIN, "Every master account on the server."],
  ] as const) {
    browserTest(`${path} needs nothing the policy refuses`, async () => {
      const { page, refused } = await open(path, account);
      await see(page, shows);
      // Until its pictures are in too.
      await page.waitForLoadState("networkidle");
      if (account === null) {
        await until(
          "the captcha's script",
          () => page.evaluate(() => "turnstile" in window),
          (loaded) => loaded,
        );
      }
      expect(await refused()).toEqual([]);
    });
  }

  browserTest("a script or a frame from elsewhere is refused", async () => {
    const { page, refused } = await open("/download", null);
    await page.evaluate(() => {
      const script = document.createElement("script");
      script.src = "https://evil.example/x.js";
      const frame = document.createElement("iframe");
      frame.src = "https://evil.example/";
      const inline = document.createElement("script");
      inline.textContent = "window.pwned = true";
      document.body.append(script, frame, inline);
    });
    await until("three refusals", refused, (list) => list.length === 3);
    expect(await page.evaluate(() => "pwned" in window)).toBe(false);
  });
});
