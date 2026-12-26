/**
 * The download page shows every platform and opens on the visitor's own.
 *
 * The browser half requires a built frontend (`bun run build`) and Google
 * Chrome, and skips with a message when either is missing.
 */
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import type { Browser } from "playwright";

import { LINUX_APPIMAGE_URL, MAC_DMG_URL, WIN_SETUP_URL } from "../src/lib/links";
import { detectPlatform, platformFromHash } from "../src/lib/platform";

const DIST = new URL("../dist", import.meta.url).pathname;
const distBuilt = await Bun.file(`${DIST}/index.html`).exists();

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

let browser: Browser | null = null;
let server: ReturnType<typeof Bun.serve> | null = null;

beforeAll(async () => {
  if (!distBuilt) return;
  const { chromium } = await import("playwright");
  try {
    browser = await chromium.launch({ channel: "chrome" });
  } catch {
    browser = null;
    return;
  }
  server = Bun.serve({
    port: 0,
    async fetch(request) {
      const file = Bun.file(DIST + new URL(request.url).pathname);
      return new Response((await file.exists()) ? file : Bun.file(`${DIST}/index.html`));
    },
  });
});

afterAll(async () => {
  await browser?.close();
  server?.stop();
});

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

describe("download page", () => {
  /** Opens the page and reads what is selected and which files are offered. */
  async function open(userAgent: string, hash = "", click?: string) {
    const context = await browser!.newContext({
      userAgent,
      viewport: { width: 360, height: 800 },
    });
    const page = await context.newPage();
    await page.route("**/api/v1/**", (route) =>
      route.fulfill({ status: 401, contentType: "application/json", body: "{}" }),
    );
    await page.goto(`http://localhost:${server!.port}/download${hash}`);
    const picker = page.getByRole("navigation", { name: "Your system" });
    await picker.waitFor();
    if (click) {
      await picker.getByRole("link", { name: click }).click();
      // The router draws the change a moment after the click.
      await picker.locator("a[aria-current=true]", { hasText: click }).waitFor();
    }
    const result = {
      names: await picker.locator("a > span:first-child").allTextContents(),
      selected: await picker.locator("a[aria-current=true] > span:first-child").allTextContents(),
      files: await page
        .locator('a[href^="https://static.battlecrab.com"]')
        .evaluateAll((links) => links.map((a) => a.getAttribute("href"))),
      overflows: await page.evaluate(
        () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
      ),
    };
    await context.close();
    return result;
  }

  test("shows all platforms and opens on the visitor's own", async () => {
    if (!distBuilt || !browser || !server) {
      console.warn("skipped: needs `bun run build` and Google Chrome");
      return;
    }
    const cases = [
      { ua: UA.windows, selected: "Windows", files: [WIN_SETUP_URL] },
      { ua: UA.mac, selected: "Mac", files: [MAC_DMG_URL] },
      { ua: UA.linux, selected: "Linux", files: [LINUX_APPIMAGE_URL] },
      { ua: UA.android, selected: "Windows", files: [WIN_SETUP_URL] },
      { ua: UA.windows, hash: "#linux", selected: "Linux", files: [LINUX_APPIMAGE_URL] },
      { ua: UA.windows, click: "Mac", selected: "Mac", files: [MAC_DMG_URL] },
    ];
    for (const c of cases) {
      expect(await open(c.ua, c.hash, c.click)).toEqual({
        names: ["Windows", "Mac", "Linux"],
        selected: [c.selected],
        files: c.files,
        overflows: false,
      });
    }
  }, 30_000);
});
