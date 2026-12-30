/**
 * iOS Safari zooms the viewport whenever a focused form control has a computed
 * font-size below 16px, and it does not zoom back out on blur. That single rule
 * produces the whole reported symptom: tapping the login field zooms in, the
 * page becomes horizontally scrollable because the viewport is now wider than
 * the screen, and it stays that way after signing in.
 *
 * The zoom itself cannot be reproduced in headless Chrome — it is a Safari
 * behaviour — but its *cause* is a plain computed style, which is exactly what
 * is asserted here. The threshold is not a style preference; it is the number
 * iOS actually compares against.
 */
import { describe, expect } from "bun:test";

import type { Account } from "../src/lib/api";
import { ok, openPage } from "./testutils/api";
import { browserTest } from "./testutils/browser";
import { distTest, indexHtml } from "./testutils/dist";
import { ALICE } from "./testutils/fixtures";
import { overflow, resize } from "./testutils/layout";

/** The size iOS Safari compares against before deciding to zoom. */
const IOS_ZOOM_THRESHOLD_PX = 16;

const HEIGHT = 780;

function openOnPhone(path: string, account: Account | null = null) {
  return openPage(path, {
    viewport: { width: 390, height: HEIGHT },
    isMobile: true,
    hasTouch: true,
    deviceScaleFactor: 3,
    account,
    stubs: {
      "GET /account/game-accounts": ok(["alice1"]),
      "GET /account/characters": ok([]),
    },
  });
}

describe("mobile input zoom", () => {
  browserTest("no form control is small enough to trigger iOS zoom", async () => {
    for (const [path, account] of [
      ["/login", null],
      ["/register", null],
      ["/forgot-password", null],
      ["/reset-password?token=x", null],
      // The password form is the one people actually type into on a phone.
      ["/account", ALICE],
    ] as const) {
      const { page } = await openOnPhone(path, account);
      const controls = page.locator("input, select, textarea");
      await controls.first().waitFor();
      const sizes = await controls.evaluateAll((all) =>
        all.map((control) => Number.parseFloat(getComputedStyle(control).fontSize)),
      );
      expect(Math.min(...sizes), path).toBeGreaterThanOrEqual(IOS_ZOOM_THRESHOLD_PX);
    }
  });

  browserTest("the login page does not scroll sideways on a phone", async () => {
    const { page } = await openOnPhone("/login");
    await page.locator("input").first().waitFor();
    // Real phone widths, plus the narrowest the site supports.
    for (const width of [320, 360, 390, 412]) {
      await resize(page, width, HEIGHT);
      // Independent of the zoom: real overflow would scroll sideways even at
      // 100%. Rounding means a sub-pixel excess is not a defect.
      expect((await overflow(page)).x, `${width}px`).toBeLessThanOrEqual(1);
    }
  });

  distTest("pinch zoom is still permitted", async () => {
    const viewport = indexHtml.match(/<meta\s+name="viewport"\s+content="([^"]+)"/)?.[1];
    expect(viewport).toContain("width=device-width");
    // The widely-copied "fix" for this bug is user-scalable=no or
    // maximum-scale=1. Both stop the zoom by taking pinch-to-zoom away from
    // everyone, including people who need it to read at all. Sizing the
    // controls correctly costs nothing and keeps zoom available.
    expect(viewport).not.toContain("user-scalable");
    expect(viewport).not.toContain("maximum-scale");
  });
});
