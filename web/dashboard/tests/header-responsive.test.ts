import { describe, expect } from "bun:test";

import { NO_CONTENT, openPage, see } from "./testutils/api";
import { browserTest } from "./testutils/browser";
import { overflow, resize } from "./testutils/layout";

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
      expect(controls, at).toHaveLength(3);
      const escaped = controls.filter((control) => control.escapes);
      expect(escaped, at).toEqual([]);
      expect((await overflow(page)).x, at).toBeLessThanOrEqual(0);

      const shown = await wordmark.isVisible();
      expect(shown, `wordmark ${at}`).toBe(width >= WORDMARK_FROM);
      if (shown) {
        const cut = await wordmark.evaluate((word) => word.scrollWidth - word.clientWidth);
        expect(cut, `px of the wordmark cut off ${at}`).toBeLessThanOrEqual(1);
      }
    }
  });
});

browserTest("/login does not scroll on a desktop", async () => {
  const { page } = await openPage("/login");
  await see(page, "Welcome back");
  // Register needs about 826px of height, so only login is asserted.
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
      // A missing route would hit the catch-all, which redirects to "/".
      await page.getByRole("heading", { level: 1, name: says }).waitFor();
      const url = new URL(page.url());
      expect(url.pathname + url.search).toBe(path);
    });
  }

  browserTest("a reset link stripped of its token explains itself", async () => {
    const { page } = await openPage("/reset-password");
    await see(page.locator("main"), "missing its token");
    expect(await page.locator("form").count()).toBe(0);
  });
});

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
  await page.keyboard.press("Escape");
  await menu.waitFor({ state: "detached" });

  await resize(page, 1024, 800);
  await inline.waitFor();
  expect(await burger.isVisible()).toBe(false);
});
