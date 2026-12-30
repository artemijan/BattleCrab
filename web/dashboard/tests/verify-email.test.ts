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
  browserTest("confirms the address with one request, and the account knows it", async () => {
    let isVerified = false;
    const { page, calls } = await openPage("/verify-email?token=a%2Bb%2Fc%3D", {
      stubs: {
        "GET /auth/me": () => ok({ ...ALICE, isVerified }),
        "GET /account/game-accounts": ok([]),
        "GET /account/characters": ok([]),
        [VERIFY]: () => {
          if (isVerified) return apiError("invalid_token", 400);
          isVerified = true;
          return NO_CONTENT;
        },
      },
    });
    await see(page, "Your email address is confirmed.");
    expect(calls(VERIFY).map((call) => call.query.get("token"))).toEqual(["a+b/c="]);

    // Without loading the page again: the session cached before the
    // confirmation would still ask for it.
    await page.getByRole("link", { name: "your account" }).click();
    await see(page, "New game account");
    expect(await page.getByRole("button", { name: "Resend link" }).count()).toBe(0);
    expect(calls(VERIFY)).toHaveLength(1);
  });

  browserTest("a bad token is refused after one request", async () => {
    const { page, calls } = await openPage("/verify-email?token=used", {
      stubs: { [VERIFY]: apiError("invalid_token", 400) },
    });
    await see(page, "This link has expired or has already been used.");
    expect(calls(VERIFY)).toHaveLength(1);
  });
});
