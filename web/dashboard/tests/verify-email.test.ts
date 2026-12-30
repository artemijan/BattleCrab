/**
 * The emailed confirmation link. Its token works once, so asking the API a
 * second time would turn a success into an error on screen.
 */
import { describe, expect } from "bun:test";

import { NO_CONTENT, apiError, ok, openPage, see } from "./testutils/api";
import { browserTest } from "./testutils/browser";
import { ALICE } from "./testutils/fixtures";

const VERIFY = "GET /account/email/verify";

describe("verify-email", () => {
  // The session is read either before the confirmation or while it is made;
  // both leave an unconfirmed answer behind.
  for (const session of ["cached", "under way"]) {
    browserTest(`confirms with one request, and the account knows it (${session})`, async () => {
      let isVerified = false;
      let reads = 0;
      const confirm = Promise.withResolvers<void>();
      const readAgain = Promise.withResolvers<void>();
      const { page, calls } = await openPage("/verify-email?token=a%2Bb%2Fc%3D", {
        stubs: {
          "GET /auth/me": async () => {
            const answer = ok({ ...ALICE, isVerified });
            reads += 1;
            if (reads > 1) readAgain.resolve();
            else if (session === "under way") {
              confirm.resolve();
              await readAgain.promise;
            }
            return answer;
          },
          "GET /account/game-accounts": ok([]),
          "GET /account/characters": ok([]),
          [VERIFY]: async () => {
            await confirm.promise;
            if (isVerified) return apiError("invalid_token", 400);
            isVerified = true;
            return NO_CONTENT;
          },
        },
      });
      if (session === "cached") {
        await page.getByRole("button", { name: "Log out" }).first().waitFor();
        confirm.resolve();
      }
      await see(page, "Your email address is confirmed.");
      expect(calls(VERIFY).map((call) => call.query.get("token"))).toEqual(["a+b/c="]);

      // Without loading the page again: the old answer would still ask for it.
      await page.getByRole("link", { name: "your account" }).click();
      await see(page, "New game account");
      expect(await page.getByRole("button", { name: "Resend link" }).count()).toBe(0);
      expect(calls(VERIFY)).toHaveLength(1);
    });
  }

  browserTest("a bad token is refused after one request", async () => {
    const { page, calls } = await openPage("/verify-email?token=used", {
      stubs: { [VERIFY]: apiError("invalid_token", 400) },
    });
    await see(page, "This link has expired or has already been used.");
    expect(calls(VERIFY)).toHaveLength(1);
  });
});
