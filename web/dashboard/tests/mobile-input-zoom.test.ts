// iOS Safari zooms in on a focused control under 16px and stays zoomed. Headless
// Chrome cannot show that, so the computed font size is checked.
import { describe, expect } from "bun:test";

import type { Account } from "../src/lib/api";
import { ok, openPage } from "./testutils/api";
import { browserTest } from "./testutils/browser";
import { distTest, indexHtml } from "./testutils/dist";
import { ALICE } from "./testutils/fixtures";
import { overflow, resize } from "./testutils/layout";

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
    for (const width of [320, 360, 390, 412]) {
      await resize(page, width, HEIGHT);
      // A sub-pixel excess from rounding is allowed.
      expect((await overflow(page)).x, `${width}px`).toBeLessThanOrEqual(1);
    }
  });

  distTest("pinch zoom is still permitted", async () => {
    const viewport = indexHtml.match(/<meta\s+name="viewport"\s+content="([^"]+)"/)?.[1];
    expect(viewport).toContain("width=device-width");
    // Not to be fixed with user-scalable=no or maximum-scale=1: they take
    // pinch-zoom from people who need it to read.
    expect(viewport).not.toContain("user-scalable");
    expect(viewport).not.toContain("maximum-scale");
  });
});
