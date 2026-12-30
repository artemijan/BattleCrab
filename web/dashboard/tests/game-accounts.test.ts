/**
 * The account page's game accounts. Characters are fetched flat, with an
 * `accountName` each, and joined client-side onto the game-account list.
 *
 * That join is invisible to `tsc` — a wrong key produces a page that renders
 * perfectly and shows every character under the wrong login, or none at all.
 * The empty game account is the case worth pinning down: it appears in neither
 * character list, so anything driven off `/characters` alone would drop it, and
 * it is exactly the account a user has just created and wants to see.
 */
import { describe, expect } from "bun:test";

import type { Account, Character } from "../src/lib/api";
import { type Stub, apiError, ok, openPage, see, textOf } from "./testutils/api";
import { browserTest, until } from "./testutils/browser";
import { ALICE, character } from "./testutils/fixtures";

type Has = {
  account?: Account;
  gameAccounts?: string[];
  characters?: Character[];
  stubs?: Record<string, Stub>;
};

function openAccount({ account = ALICE, gameAccounts = [], characters = [], stubs }: Has) {
  return openPage("/account", {
    account,
    stubs: {
      "GET /account/game-accounts": ok(gameAccounts),
      "GET /account/characters": ok(characters),
      ...stubs,
    },
  });
}

describe("game accounts", () => {
  browserTest("each character is listed under the game account it belongs to", async () => {
    const { page } = await openAccount({
      gameAccounts: ["alice1", "alice2", "alice3"],
      characters: [
        character({ accountName: "alice1", name: "Warrior" }),
        character({ accountName: "alice2", name: "Mage" }),
        character({ accountName: "alice1", name: "Healer" }),
      ],
    });
    await see(page, "Warrior");

    // Read back the rendered grouping: heading -> the names beneath it.
    // Keyed off each account's region rather than by walking siblings, so
    // wrapping the list for animation does not break the walk.
    const grouped = await page.evaluate(() => {
      const out: Record<string, string[]> = {};
      for (const region of document.querySelectorAll('[id^="game-account-"]')) {
        // The heading is what the user actually reads the login from, so take
        // it from there rather than from the id we generated.
        const login = region.previousElementSibling?.querySelector("p")?.textContent?.trim();
        if (!login) continue;
        out[login] = [...region.querySelectorAll("li p:first-child")].map((n) =>
          (n.textContent ?? "").trim(),
        );
      }
      return out;
    });
    expect(grouped).toEqual({
      alice1: ["Warrior", "Healer"],
      alice2: ["Mage"],
    });

    // alice3 has no characters, so it gets no collapsible region and no toggle
    // (hiding one line is a control that costs more than it saves), but it is
    // still on the page, with its own empty state.
    const toggles = await page
      .locator("button[aria-controls]")
      .evaluateAll((buttons) => buttons.map((b) => b.getAttribute("aria-controls")));
    expect(toggles).toEqual(["game-account-alice1", "game-account-alice2"]);
    await see(page, /Log into the game client as alice3/);
    await see(page, "No characters");
  });

  browserTest("only a confirmed address is offered the create form", async () => {
    // The server refuses an unconfirmed one anyway (403 email_not_verified);
    // the point is not to hand the user a form that cannot succeed.
    for (const { isVerified, says, buttons } of [
      { isVerified: true, says: "You'll need one to log into the game.", buttons: 1 },
      { isVerified: false, says: "Confirm your email address first", buttons: 0 },
    ]) {
      const { page } = await openAccount({ account: { ...ALICE, isVerified } });
      await see(page, says);
      await see(page, "No game accounts yet");
      expect(
        await page.getByRole("button", { name: "New game account" }).count(),
        `isVerified: ${isVerified}`,
      ).toBe(buttons);
    }
  });

  browserTest("creating one sends the form and lists the new account", async () => {
    const CREATE = "POST /account/game-accounts";
    const logins = ["alice1"];
    const { page, calls } = await openAccount({
      stubs: {
        "GET /account/game-accounts": () => ok([...logins]),
        [CREATE]: ({ body }) => {
          const { login } = body as { login: string };
          if (login === "taken") return apiError("login_taken", 409);
          logins.push(login);
          return ok({ login }, 201);
        },
      },
    });
    await page.getByRole("button", { name: "New game account" }).click();
    const username = page.getByLabel("Username");
    await username.fill("taken");
    await page.getByLabel("Password", { exact: true }).fill("game-secret");
    const submit = page.getByRole("button", { name: "Create account" });
    await submit.click();

    // A refusal keeps the form and what was typed, to change only the name.
    await see(page, "That username is already taken.");
    expect(await username.inputValue()).toBe("taken");
    await username.fill("alice2");
    await submit.click();

    await see(page, "Game account created.");
    await see(page, /Log into the game client as alice2/);
    expect(await username.count()).toBe(0);
    expect(calls(CREATE).map((call) => call.body)).toEqual([
      { login: "taken", password: "game-secret" },
      { login: "alice2", password: "game-secret" },
    ]);
  });

  browserTest("collapsing one account is animated, spares the others, and is kept", async () => {
    const { page } = await openAccount({
      gameAccounts: ["alice1", "alice2"],
      characters: [
        character({ accountName: "alice1", name: "Warrior" }),
        character({ accountName: "alice2", name: "Mage" }),
      ],
    });
    const toggle = page.locator('button[aria-controls="game-account-alice1"]');
    const region = page.locator("#game-account-alice1");
    const neighbour = page.locator("#game-account-alice2");
    const height = async (of: typeof region) => (await of.boundingBox())?.height ?? -1;
    await see(page, "Warrior");
    expect(await toggle.getAttribute("aria-expanded")).toBe("true");
    expect(await height(region)).toBeGreaterThan(0);

    // A collapse that snaps shut passes every check of the height. Recorded by
    // the event rather than by looking for a running transition, which a slow
    // machine can miss.
    await region.evaluate((el) => {
      const ran: string[] = [];
      Object.assign(window, { ran });
      el.addEventListener("transitionrun", (e) => {
        if (e.target === el) ran.push((e as TransitionEvent).propertyName);
      });
    });
    const collapsed = () =>
      until(
        "alice1 to collapse",
        () => height(region),
        (px) => px === 0,
      );
    await toggle.click();
    await collapsed();
    expect(await page.evaluate(() => (window as unknown as { ran: string[] }).ran)).toContain(
      "grid-template-rows",
    );

    // The list stays in the DOM to be animated. `inert` is what carries the
    // meaning unmounting used to: no focus, and out of the accessibility tree.
    expect(await toggle.getAttribute("aria-expanded")).toBe("false");
    expect(await region.getAttribute("inert")).not.toBeNull();
    // The count is what is left to judge a collapsed account by, so it stays.
    expect(await toggle.textContent()).toContain("1 character");

    expect(await height(neighbour)).toBeGreaterThan(0);
    expect(await neighbour.getAttribute("inert")).toBeNull();

    // A panel that springs back open on every visit is not really collapsible.
    await page.reload({ waitUntil: "load" });
    await see(page, "Mage");
    expect(await toggle.getAttribute("aria-expanded")).toBe("false");
    await collapsed();
  });

  browserTest("the account page offers no way to change the email address", async () => {
    // The address is the account's identity and the only record of which game
    // accounts belong to it, so the API has no endpoint to move it. A form here
    // would be a dead control.
    const { page } = await openAccount({ gameAccounts: ["alice1"] });
    await see(page, "alice1");
    expect(await textOf(page, "header")).toContain(ALICE.email!);
    expect(await page.locator('main input[type="password"]').count()).toBe(2);
    expect(await page.locator('main input:not([type="password"])').count()).toBe(0);
  });
});
