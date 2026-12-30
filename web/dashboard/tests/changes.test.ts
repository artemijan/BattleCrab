/** The changes pages: every skill has its icon, and the skill tree fits a phone. */
import { expect, test } from "bun:test";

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
import { openPage } from "./testutils/api";
import { browserTest } from "./testutils/browser";
import { overflow, resize } from "./testutils/layout";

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
] as const) {
  browserTest(`${path} shows its skills and fits every width`, async () => {
    const { page } = await openPage(path);
    await page.getByRole("heading", { name: heading }).waitFor();
    for (const width of [320, 640, 1280]) {
      await resize(page, width, 800);
      expect((await overflow(page)).x, `${path} at ${width}px`).toBe(0);
    }
  });
}
