/**
 * The captcha's contracts with the API, driven through a real browser:
 *
 * - Register and forgot-password always carry a Turnstile token.
 * - Login starts widget-free; a `captcha_required` answer makes the widget
 *   appear, and the retry then carries the token.
 * - A token is single-use, so a failed submit asks for a new one.
 *
 * The widget itself is stubbed (`testutils/turnstile.ts`) — these tests are
 * about the forms' behavior around it, not about Cloudflare.
 */
import { describe, expect } from "bun:test";
import type { Page } from "playwright";

import type { Account } from "../src/lib/api";
import { apiError, ok, openPage, see, session } from "./testutils/api";
import { browserTest } from "./testutils/browser";
import { ALICE } from "./testutils/fixtures";
import { captchaToken, solveCaptcha } from "./testutils/turnstile";

const PASSWORD = "correct-horse";

/** The form's button waits for a token; solves the captcha and presses it. */
async function submitWithCaptcha(page: Page, name: string) {
  // Scoped to the form: the page header has a "Create account" button too.
  const button = page.locator("form").getByRole("button", { name, exact: true });
  await button.waitFor();
  expect(await button.isDisabled(), `${name}, before the captcha is solved`).toBe(true);
  await solveCaptcha(page);
  // Clicking waits until the button is enabled.
  await button.click();
}

describe("captcha", () => {
  browserTest("register waits for a token, and for a new one after a failure", async () => {
    const REGISTER = "POST /auth/register";
    const answers = [apiError("email_taken", 409), ok({ ...ALICE, isVerified: false }, 201)];
    const { page, calls } = await openPage("/register", {
      manualCaptcha: true,
      stubs: { [REGISTER]: () => answers.shift()! },
    });
    await page.getByLabel("Email").fill("alice@example.com");
    await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
    await page.getByLabel("Confirm password").fill(PASSWORD);

    await submitWithCaptcha(page, "Create account");
    await see(page, "An account already exists for that email address.");
    await submitWithCaptcha(page, "Create account");
    await page.waitForURL("**/account");

    const account = { email: "alice@example.com", password: PASSWORD };
    expect(calls(REGISTER).map((call) => call.body)).toEqual([
      { ...account, captchaToken: captchaToken(1) },
      { ...account, captchaToken: captchaToken(2) },
    ]);
  });

  browserTest("forgot-password waits for a token, and for a new one after a failure", async () => {
    const FORGOT = "POST /auth/forgot-password";
    const answers = [apiError("captcha_failed", 400), { status: 202 }];
    const { page, calls } = await openPage("/forgot-password", {
      manualCaptcha: true,
      stubs: { [FORGOT]: () => answers.shift()! },
    });
    await page.getByLabel("Email address").fill("alice@example.com");

    await submitWithCaptcha(page, "Send reset link");
    await see(page, "The check didn't pass.");
    await submitWithCaptcha(page, "Send reset link");
    // Says the same whether or not the address has an account.
    await see(page, "If an account uses that address, a reset link is on its way.");

    expect(calls(FORGOT).map((call) => call.body)).toEqual([
      { email: "alice@example.com", captchaToken: captchaToken(1) },
      { email: "alice@example.com", captchaToken: captchaToken(2) },
    ]);
  });

  browserTest("login shows the widget only when the server demands it", async () => {
    const LOGIN = "POST /auth/login";
    let account: Account | null = null;
    const answers = [
      apiError("captcha_required", 429),
      apiError("invalid_credentials", 401),
      ok(ALICE),
    ];
    const { page, calls } = await openPage("/login", {
      manualCaptcha: true,
      stubs: {
        [LOGIN]: () => {
          const answer = answers.shift()!;
          if (answer.status === 200) account = ALICE;
          return answer;
        },
        "GET /auth/me": () => session(account),
      },
    });
    const widget = page.locator("#cf-turnstile");
    await page.getByLabel("Email").fill("alice@example.com");
    await page.getByLabel("Password").fill(PASSWORD);
    expect(await widget.count()).toBe(0);
    await page.getByRole("button", { name: "Log in", exact: true }).click();

    await see(page, "Please complete the check below");
    expect(await widget.count()).toBe(1);
    await submitWithCaptcha(page, "Log in");
    await see(page, "That email and password don't match.");
    await submitWithCaptcha(page, "Log in");
    await page.waitForURL("**/account");

    expect(
      calls(LOGIN).map((call) => (call.body as { captchaToken: string | null }).captchaToken),
    ).toEqual([null, captchaToken(1), captchaToken(2)]);
  });
});
