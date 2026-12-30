/** The download page shows every platform and opens on the visitor's own. */
import { expect, test } from "bun:test";

import { LINUX_APPIMAGE_URL, MAC_DMG_URL, WIN_SETUP_URL } from "../src/lib/links";
import { detectPlatform, platformFromHash } from "../src/lib/platform";
import { hrefs, openPage } from "./testutils/api";
import { browserTest } from "./testutils/browser";
import { overflow } from "./testutils/layout";

const UA = {
  windows:
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/140.0 Safari/537.36",
  mac: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Version/18.0 Safari/605.1.15",
  linux: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/140.0 Safari/537.36",
  android:
    "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 Chrome/140.0 Mobile Safari/537.36",
  iphone:
    "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148",
};

test("the visitor's system is read from the browser", () => {
  expect(detectPlatform(UA.windows)).toBe("windows");
  expect(detectPlatform(UA.mac)).toBe("mac");
  expect(detectPlatform(UA.linux)).toBe("linux");
  expect(detectPlatform(UA.android)).toBeNull();
  expect(detectPlatform(UA.iphone)).toBeNull();
});

test("only a known hash names a platform", () => {
  expect(platformFromHash("#linux")).toBe("linux");
  expect(platformFromHash("#amiga")).toBeNull();
  expect(platformFromHash("")).toBeNull();
});

/** Opens the page and reads what is selected and which files are offered. */
async function offered(userAgent: string, hash = "", click?: string) {
  const { page } = await openPage(`/download${hash}`, {
    userAgent,
    viewport: { width: 360, height: 800 },
  });
  const picker = page.getByRole("navigation", { name: "Your system" });
  await picker.waitFor();
  if (click) {
    await picker.getByRole("link", { name: click }).click();
    // The router draws the change a moment after the click.
    await picker.locator("a[aria-current=true]", { hasText: click }).waitFor();
  }
  return {
    names: await picker.locator("a > span:first-child").allTextContents(),
    selected: await picker.locator("a[aria-current=true] > span:first-child").allTextContents(),
    files: (await hrefs(page)).filter((href) => href.startsWith("https://static.battlecrab.com")),
    overflow: (await overflow(page)).x,
  };
}

browserTest("shows all platforms and opens on the visitor's own", async () => {
  const cases = [
    { ua: UA.windows, selected: "Windows", files: [WIN_SETUP_URL] },
    { ua: UA.mac, selected: "Mac", files: [MAC_DMG_URL] },
    { ua: UA.linux, selected: "Linux", files: [LINUX_APPIMAGE_URL] },
    { ua: UA.android, selected: "Windows", files: [WIN_SETUP_URL] },
    { ua: UA.windows, hash: "#linux", selected: "Linux", files: [LINUX_APPIMAGE_URL] },
    { ua: UA.windows, click: "Mac", selected: "Mac", files: [MAC_DMG_URL] },
  ];
  for (const c of cases) {
    expect(await offered(c.ua, c.hash, c.click), JSON.stringify(c)).toEqual({
      names: ["Windows", "Mac", "Linux"],
      selected: [c.selected],
      files: c.files,
      overflow: 0,
    });
  }
});
