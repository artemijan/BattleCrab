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
  await see(page, "AliceChar");
  await see(page.locator("header"), ALICE.email!);
  // Slowed down so the cleared session would overtake the move home if the code
  // did not order the two.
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
    await see(page, "Create your account");
    expect(new URL(page.url()).pathname).toBe("/");

    const header = await textOf(page, "header");
    expect(header).not.toContain(ALICE.email!);
    expect(header).not.toContain("Log out");
    expect(await textOf(page, "main")).not.toContain("Go to your account");
  });

  // Never reload the page here: that empties the cache under test.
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
