/**
 * The landing page's calls to action depend on whether anyone is signed in.
 *
 * Offering "Create your account" to someone who is already signed in is the
 * specific bug this pins: nothing in the type checker can see it, because both
 * branches are perfectly valid JSX.
 */
import { describe, expect } from "bun:test";

import {
  GITHUB_ISSUES_URL,
  GITHUB_NEW_ISSUE_URL,
  LINUX_APPIMAGE_URL,
  MAC_DMG_URL,
  WIN_SETUP_URL,
} from "../src/lib/links";
import { STATUS } from "../src/lib/status";
import { hrefs, openPage, see, textOf } from "./testutils/api";
import { browserTest } from "./testutils/browser";
import { ALICE } from "./testutils/fixtures";

describe("landing page", () => {
  for (const { name, account, invites, to, never, notTo } of [
    {
      name: "a signed-out visitor is invited to register",
      account: null,
      invites: "Create your account",
      to: "/register",
      never: ["Go to your account"],
      notTo: "/account",
    },
    {
      name: "a signed-in visitor is never offered account creation",
      account: ALICE,
      invites: "Go to your account",
      to: "/account",
      never: ["Create your account", "Create account", "I already have one"],
      notTo: "/register",
    },
  ]) {
    browserTest(`${name}, and sees the status, downloads and issue tracker`, async () => {
      const { page } = await openPage("/", { account });
      await see(page, invites);

      // Both buttons, the one at the top and the "Ready to play?" one. By
      // href, which catches a button whose label was changed while it still
      // leads to the sign-up flow.
      const links = await hrefs(page, "main");
      expect(links.filter((href) => href === to)).toHaveLength(2);
      expect(await hrefs(page)).not.toContain(notTo);
      const body = await textOf(page);
      for (const text of never) expect(body).not.toContain(text);

      // The rest sits outside the blocks that depend on the session, where a
      // rearrangement could drop it for one audience only.
      for (const href of [
        WIN_SETUP_URL,
        MAC_DMG_URL,
        LINUX_APPIMAGE_URL,
        GITHUB_NEW_ISSUE_URL,
        GITHUB_ISSUES_URL,
      ]) {
        expect(links).toContain(href);
      }
      const heading = page.getByRole("heading", { name: "Where the project is" });
      const status = await page.locator("section").filter({ has: heading }).innerText();
      expect(status).toContain(STATUS.phase);
      expect(status).toContain(STATUS.next);
      expect(status).toContain(STATUS.nextWhen);
    });
  }
});

browserTest("every page can reach the issue tracker from the footer", async () => {
  // The landing page argues the case at length, but a bug is far more likely
  // to be found somewhere else.
  for (const [path, account] of [
    ["/", null],
    ["/login", null],
    ["/changes", null],
    ["/download", null],
    ["/account", ALICE],
  ] as const) {
    const { page } = await openPage(path, { account });
    const link = page.locator("footer").getByRole("link", { name: "Report a bug" });
    expect(await link.getAttribute("href"), path).toBe(GITHUB_ISSUES_URL);
    expect(new URL(page.url()).pathname).toBe(path);
  }
});
