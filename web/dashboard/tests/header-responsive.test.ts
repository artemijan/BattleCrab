/**
 * The header on narrow phones, and the height of the page around it.
 *
 * The theme toggle escaped the header panel at 360x740 (reported), because the
 * brand could not shrink and the nav could not hold its intrinsic width. Nothing
 * in the type checker or the Rust suite can catch a layout overflow, so this
 * drives a real browser and measures.
 */
import { describe, expect } from "bun:test";

import { NO_CONTENT, openPage, see } from "./testutils/api";
import { browserTest } from "./testutils/browser";
import { overflow, resize } from "./testutils/layout";

/** Widths that actually ship on phones, plus the narrowest we support. */
const WIDTHS = [320, 360, 390, 412, 480];

/** Layout.tsx drops the wordmark below this. */
const WORDMARK_FROM = 340;

describe("header layout", () => {
  browserTest("every control fits, and the wordmark is hidden or shown whole", async () => {
    const { page } = await openPage("/");
    const wordmark = page.getByLabel("BattleCrab home").locator(":scope > span:last-child");
    expect(await wordmark.textContent()).toBe("BattleCrab");

    for (const width of WIDTHS) {
      await resize(page, width, 740);
      const at = `at ${width}px`;

      const controls = await page.locator("header > div").evaluate((panel) => {
        const box = panel.getBoundingClientRect();
        return [...panel.querySelectorAll("a, button")]
          .map((control) => ({
            name: control.getAttribute("aria-label") ?? control.textContent,
            rect: control.getBoundingClientRect(),
          }))
          .filter(({ rect }) => rect.width > 0)
          .map(({ name, rect }) => ({
            name,
            escapes: rect.left < box.left || rect.right > box.right,
          }));
      });
      // The brand, the theme toggle and the menu.
      expect(controls, at).toHaveLength(3);
      const escaped = controls.filter((control) => control.escapes);
      expect(escaped, at).toEqual([]);
      // An overflowing header also drags the whole page sideways.
      expect((await overflow(page)).x, at).toBeLessThanOrEqual(0);

      // Truncation ("Battl…") reads as breakage; below the cutoff the wordmark
      // must be absent entirely rather than ellipsised.
      const shown = await wordmark.isVisible();
      expect(shown, `wordmark ${at}`).toBe(width >= WORDMARK_FROM);
      if (shown) {
        const cut = await wordmark.evaluate((word) => word.scrollWidth - word.clientWidth);
        expect(cut, `px of the wordmark cut off ${at}`).toBeLessThanOrEqual(1);
      }
    }
  });
});

/**
 * Regression test for a phantom vertical scrollbar.
 *
 * The sticky header was rendered as a *sibling* above the `min-h-dvh` column
 * rather than inside it. A sticky element still occupies flow space, so the
 * document came out `100dvh + header` tall and every route scrolled by exactly
 * the header's height (82px) — even the login page, which otherwise fits with
 * hundreds of pixels to spare.
 */
browserTest("/login does not scroll on a desktop", async () => {
  const { page } = await openPage("/login");
  await see(page, "Welcome back");
  // Login is the short form; it must fit every desktop viewport we claim to
  // support. (Register carries a third field and legitimately needs ~826px,
  // so it is deliberately not asserted here.)
  for (const [width, height] of [
    [1440, 900],
    [1280, 800],
    [1366, 768],
    [1024, 768],
  ] as const) {
    await resize(page, width, height);
    expect((await overflow(page)).y, `${width}x${height}`).toBeLessThanOrEqual(0);
  }
});

/**
 * Regression test for emailed links.
 *
 * These routes did not exist at first: password-reset and verification emails
 * were being sent with links that hit the SPA catch-all and redirected to the
 * landing page, silently discarding the token. Nothing in the API tests could
 * catch that — the endpoints were fine, the client just never reached them.
 */
describe("email link routes", () => {
  for (const { path, says } of [
    { path: "/forgot-password", says: "Reset your password" },
    { path: "/reset-password?token=abc123", says: "Choose a new password" },
    { path: "/verify-email?token=abc123", says: "Confirm your email" },
  ]) {
    browserTest(`${path} renders its own page and keeps the URL`, async () => {
      const { page } = await openPage(path, {
        stubs: { "GET /account/email/verify": NO_CONTENT },
      });
      // The catch-all sends unknown paths to "/" — landing on the homepage here
      // is exactly the failure this guards against.
      await page.getByRole("heading", { level: 1, name: says }).waitFor();
      const url = new URL(page.url());
      expect(url.pathname + url.search).toBe(path);
    });
  }

  browserTest("a reset link stripped of its token explains itself", async () => {
    const { page } = await openPage("/reset-password");
    // Must not silently show an empty form the user can never submit.
    await see(page.locator("main"), "missing its token");
    expect(await page.locator("form").count()).toBe(0);
  });
});

/**
 * The mobile hamburger: below `sm` the nav links live behind it, above `sm`
 * they are inline and the button is gone. Both halves matter — a hamburger
 * that also renders on desktop means the breakpoint regressed, and links
 * visible before opening mean the menu is decorative.
 */
browserTest("the nav is behind the hamburger on phones and inline on a desktop", async () => {
  const { page } = await openPage("/", { viewport: { width: 360, height: 740 } });
  const burger = page.locator("header button[aria-expanded]");
  const inline = page.locator("header nav").first().getByRole("link", { name: "Log in" });
  const menu = page.locator('nav[aria-label="Mobile navigation"]');
  await burger.waitFor();
  expect(await inline.isVisible()).toBe(false);
  expect(await menu.count()).toBe(0);

  await burger.click();
  await menu.getByRole("link", { name: "Log in" }).waitFor();
  // Escape closes it again.
  await page.keyboard.press("Escape");
  await menu.waitFor({ state: "detached" });

  await resize(page, 1024, 800);
  await inline.waitFor();
  expect(await burger.isVisible()).toBe(false);
});
