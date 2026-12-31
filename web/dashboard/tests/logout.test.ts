/**
 * Logging out has to leave the page showing the signed-out state.
 *
 * The server clears the cookie correctly, so this is purely about what the
 * query cache does afterwards — the kind of bug that is invisible to the type
 * checker and to any test that only asserts the request was sent.
 */
import { describe, expect } from "bun:test";

import type { Account } from "../src/lib/api";
import { NO_CONTENT, ok, openPage, see, session, textOf } from "./testutils/api";
import { browserTest } from "./testutils/browser";
import { ALICE, BOB, character } from "./testutils/fixtures";

/**
 * Logs Alice out on the account page. Logging in there again signs in Bob,
 * whose characters come only after `release`.
 */
async function logAliceOut() {
  let account: Account | null = ALICE;
  const held = Promise.withResolvers<void>();
  const { page, calls } = await openPage("/account", {
    stubs: {
      "GET /auth/me": () => session(account),
      "POST /auth/logout": () => {
        account = null;
        return NO_CONTENT;
      },
      "POST /auth/login": () => {
        account = BOB;
        return ok(BOB);
      },
      "GET /account/game-accounts": ok(["acct"]),
      "GET /account/characters": async () => {
        if (account !== BOB) return ok([character({ accountName: "acct", name: "AliceChar" })]);
        await held.promise;
        return ok([character({ accountName: "acct", name: "BobChar" })]);
      },
    },
  });
  // Signed in to begin with, or "no longer signed in" would mean nothing.
  await see(page, "AliceChar");
  await see(page.locator("header"), ALICE.email!);
  // A slow computer: the move to the home page then takes long enough for the
  // cleared session to overtake it, unless the code keeps the two in order.
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Emulation.setCPUThrottlingRate", { rate: 20 });
  await page.getByRole("button", { name: "Log out" }).click();
  await page.waitForURL((url) => url.pathname !== "/account");
  await cdp.send("Emulation.setCPUThrottlingRate", { rate: 1 });
  const logIn = page.locator("header").getByRole("link", { name: "Log in" });
  await logIn.waitFor();
  return { page, calls, logIn, release: held.resolve };
}

describe("logging out", () => {
  browserTest("the header and the landing page both turn signed-out", async () => {
    const { page, calls } = await logAliceOut();
    expect(calls("POST /auth/logout")).toHaveLength(1);
    // Home, not the log-in page a guarded route redirects to.
    await see(page, "Create your account");
    expect(new URL(page.url()).pathname).toBe("/");

    const header = await textOf(page, "header");
    expect(header).not.toContain(ALICE.email!);
    expect(header).not.toContain("Log out");
    expect(await textOf(page, "main")).not.toContain("Go to your account");
  });

  /**
   * Signing in as someone else must not show the previous account's characters
   * while their own load. The page is never reloaded here: that would empty the
   * cache this is about.
   */
  browserTest("the next account never sees the previous one's characters", async () => {
    const { page, logIn, release } = await logAliceOut();
    await logIn.click();
    await page.getByLabel("Email").fill(BOB.email!);
    await page.getByLabel("Password").fill("correct-horse");
    await page.getByRole("button", { name: "Log in", exact: true }).click();

    await see(page, "Loading your game accounts");
    expect(await textOf(page)).not.toContain("AliceChar");
    const header = await textOf(page, "header");
    expect(header).toContain(BOB.email!);
    expect(header).not.toContain(ALICE.email!);

    release();
    await see(page, "BobChar");
    expect(await textOf(page)).not.toContain("AliceChar");
  });
});
