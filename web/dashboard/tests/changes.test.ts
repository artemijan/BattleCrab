/**
 * The changes page: every skill has its icon, and the skill tree fits a phone.
 *
 * The browser half requires a built frontend (`bun run build`) and Google
 * Chrome, and skips with a message when either is missing.
 */
import { afterAll, beforeAll, expect, test } from "bun:test";
import type { Browser } from "playwright";

import { SELF_BUFFS } from "../src/lib/class-changes";
import {
  EARTH_BENDER,
  EARTH_LORD,
  EARTH_WIZARD,
  FEOH_EARTH_LORD,
  ORC_MYSTIC,
} from "../src/lib/earth-mage";
import { SKILL_CATALOGUE } from "../src/lib/skill-catalogue";
import { SKILL_ICONS } from "../src/lib/skill-icons";

const DIST = new URL("../dist", import.meta.url).pathname;
const distBuilt = await Bun.file(`${DIST}/index.html`).exists();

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

test("every skill shown has a cell in the icon atlas", () => {
  const shown = [
    ...SELF_BUFFS.flatMap((set) => set.buffs),
    ...ORC_MYSTIC,
    ...EARTH_WIZARD,
    ...EARTH_BENDER,
    ...EARTH_LORD,
    ...FEOH_EARTH_LORD,
    ...SKILL_CATALOGUE.flatMap((group) => group.skills),
  ];
  expect(shown.filter((skill) => !SKILL_ICONS.includes(skill.icon))).toEqual([]);
});

for (const [path, heading] of [
  ["/changes", "Feoh Earth Lord"],
  ["/changes/skills", "Versions by element"],
])
  for (const width of [320, 640, 1280]) {
    test(`${path} shows its skills and fits at ${width}px`, async () => {
      if (!browser || !server) {
        console.warn("skipped: needs `bun run build` and Google Chrome");
        return;
      }
      const page = await browser.newPage({ viewport: { width, height: 800 } });
      await page.route("**/api/v1/**", (route) =>
        route.fulfill({
          status: 401,
          contentType: "application/json",
          body: JSON.stringify({ error: { code: "unauthorized", message: "stubbed" } }),
        }),
      );
      await page.goto(`http://localhost:${server.port}${path}`, { waitUntil: "load" });
      await page.getByRole("heading", { name: heading }).waitFor();
      const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      );
      await page.close();
      expect(overflow).toBe(0);
    });
  }
