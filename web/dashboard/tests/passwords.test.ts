/** Choosing a new password: from an emailed link, and on the account page. */
import { describe, expect } from "bun:test";

import { NO_CONTENT, apiError, ok, openPage, see } from "./testutils/api";
import { browserTest, until } from "./testutils/browser";
import { ALICE } from "./testutils/fixtures";

describe("reset-password", () => {
  const RESET = "POST /auth/reset-password";

  browserTest("sends the link's token with the password typed twice", async () => {
    const { page, calls } = await openPage("/reset-password?token=abc123", {
      stubs: { [RESET]: NO_CONTENT },
    });
    const submit = page.getByRole("button", { name: "Set new password" });
    await page.getByLabel("New password").fill("correct-horse");
    await page.getByLabel("Confirm password").fill("correct-hose");
    await see(page, "Passwords don't match.");
    expect(await submit.isDisabled()).toBe(true);

    await page.getByLabel("Confirm password").fill("correct-horse");
    await submit.click();
    await see(page, "Your password has been changed");
    expect(calls(RESET).map((call) => call.body)).toEqual([
      { token: "abc123", password: "correct-horse" },
    ]);
  });

  browserTest("a used or expired link offers a new one", async () => {
    const { page } = await openPage("/reset-password?token=abc123", {
      stubs: { [RESET]: apiError("invalid_token", 400) },
    });
    await page.getByLabel("New password").fill("correct-horse");
    await page.getByLabel("Confirm password").fill("correct-horse");
    await page.getByRole("button", { name: "Set new password" }).click();
    await see(page, "This link has expired or has already been used.");
    await page.getByRole("link", { name: "Request a new one" }).click();
    await page.waitForURL("**/forgot-password");
  });
});

browserTest("change-password sends both passwords and clears them once it worked", async () => {
  const CHANGE = "POST /account/password";
  const answers = [apiError("invalid_credentials", 401), NO_CONTENT];
  const { page, calls } = await openPage("/account", {
    account: ALICE,
    stubs: {
      "GET /account/game-accounts": ok([]),
      "GET /account/characters": ok([]),
      [CHANGE]: () => answers.shift()!,
    },
  });
  const current = page.getByLabel("Current password");
  const next = page.getByLabel("New password");
  const submit = page.getByRole("button", { name: "Update password" });
  await current.fill("wrong-horse");
  await next.fill("battery-staple");
  await submit.click();
  await see(page, "Your current password isn't right.");
  expect(await next.inputValue()).toBe("battery-staple");

  const asked = calls("GET /auth/me").length;
  await current.fill("correct-horse");
  await submit.click();
  await see(page, "Password updated.");
  expect(await current.inputValue()).toBe("");
  expect(await next.inputValue()).toBe("");
  expect(calls(CHANGE).map((call) => call.body)).toEqual([
    { currentPassword: "wrong-horse", newPassword: "battery-staple" },
    { currentPassword: "correct-horse", newPassword: "battery-staple" },
  ]);
  // It ends every other session, so the page asks whether this one survived.
  await until(
    "the session to be checked again",
    () => calls("GET /auth/me").length,
    (n) => n > asked,
  );
});
