/**
 * The admin Audit page against a stubbed API.
 *
 * Pins down what `tsc` cannot see: both servers' clients land in one table, a
 * shared address is flagged and filters to its siblings, the details follow a
 * client and say so when it disconnects, a server that could not answer is
 * named rather than silently missing, and the disconnect / ban controls send
 * what the API expects.
 */
import { describe, expect } from "bun:test";
import type { Page } from "playwright";

import type { ConnectedClient, ConnectedClients, IpBan } from "../src/lib/api";
import { NO_CONTENT, type Stub, apiError, ok, openPage, see } from "./testutils/api";
import { browserTest, until } from "./testutils/browser";
import { ADMIN, NOW, client } from "./testutils/fixtures";

const CLIENTS = "GET /admin/monitor/clients";
const BANS = "GET /admin/ip-bans";

/** The Audit page, signed in as an admin; nobody is banned unless `stubs` say so. */
function openAudit(stubs: Record<string, Stub>, clock = false) {
  return openPage("/admin/audit", {
    account: ADMIN,
    clock,
    stubs: { [BANS]: ok({ nowMs: NOW, bans: [] }), ...stubs },
  });
}

/** The client table's rows, once there are `count` of them. */
async function clientRows(page: Page, count: number) {
  const rows = page.locator("table").first().locator("tbody tr");
  await until(
    `${count} rows`,
    () => rows.count(),
    (n) => n === count,
  );
  return rows;
}

/** Opens a client's details by the account cell's button: the row's keyboard
 *  path, and nowhere near the ×N markers, which filter rather than open. */
async function openDetails(page: Page, account: string) {
  await page.getByRole("button", { name: account, exact: true }).click();
  const dialog = page.getByRole("dialog");
  await dialog.waitFor();
  return dialog;
}

const HERO = client({
  id: 7,
  account: "alice",
  character: "Hero",
  hwid: "AA:BB:CC:DD:EE:FF",
  details: {
    protocolVersion: 746,
    character: {
      objectId: 268_480_001,
      name: "Hero",
      title: "the Brave",
      level: 76,
      classId: 88,
      baseClassId: 88,
      race: 0,
      clan: "Crabs",
      accessLevel: 0,
      hero: false,
      noble: true,
      reputation: 0,
      pvpKills: 12,
      pkKills: 0,
      position: { x: 83_400, y: 147_900, z: -3_400 },
      hp: { cur: 3000, max: 4000 },
      mp: { cur: 900, max: 1200 },
      cp: { cur: 2000, max: 2000 },
      dead: false,
    },
  },
});
const ALT = client({
  id: 8,
  account: "alice2",
  stage: "lobby",
  details: { lobbyCharacters: [{ name: "Alt", level: 20, classId: 1 }] },
});
const NEWCOMER = client({
  id: 3,
  service: "login_server",
  ip: "192.168.1.5",
  stage: "handshaking",
  connectedMs: NOW - 4_000,
  traffic: { packetsIn: 0, bytesIn: 0, packetsOut: 1, bytesOut: 186, lastPacketMs: null },
});

function payload(clients: ConnectedClient[], loginUp = true): ConnectedClients {
  return {
    nowMs: NOW,
    clients,
    sources: [
      { service: "game_server", up: true, error: null },
      {
        service: "login_server",
        up: loginUp,
        error: loginUp ? null : "Connection refused (os error 61)",
      },
    ],
  };
}

describe("audit page", () => {
  browserTest("lists both servers' clients and flags a shared address", async () => {
    const { page } = await openAudit({ [CLIENTS]: ok(payload([HERO, ALT, NEWCOMER])) });
    const rows = await clientRows(page, 3);
    const text = (await rows.allInnerTexts()).join("\n");
    expect(text).toContain("In game");
    expect(text).toContain("Lobby");
    expect(text).toContain("Logging in");
    expect(text).toContain("not logged in");
    expect(text).toContain("AA:BB:CC:DD:EE:FF");

    // Hero and Alt share 10.0.0.1 on the game server: flagged, and the marker
    // narrows the list to them.
    await page.getByRole("button", { name: "×2" }).first().click();
    const shared = (await (await clientRows(page, 2)).allInnerTexts()).join("\n");
    expect(shared).toContain("Hero");
    expect(shared).toContain("alice2");
    expect(await page.getByLabel("Search").inputValue()).toBe("10.0.0.1");
  });

  browserTest("status chips and the server switch filter the table", async () => {
    const { page } = await openAudit({ [CLIENTS]: ok(payload([HERO, ALT, NEWCOMER])) });
    await page.getByRole("button", { name: /^Lobby/ }).click();
    expect(await (await clientRows(page, 1)).innerText()).toContain("alice2");

    // Switching server clears the status chip.
    await page.getByRole("button", { name: "Login", exact: true }).click();
    await see(page.locator("tbody"), "192.168.1.5");
    expect(await (await clientRows(page, 1)).innerText()).toContain("192.168.1.5");
  });

  browserTest("details show the character, and a sibling opens in place", async () => {
    const { page } = await openAudit({ [CLIENTS]: ok(payload([HERO, ALT])) });
    const dialog = await openDetails(page, "alice");
    const text = await dialog.innerText();
    expect(text).toContain("Lv 76 Duelist");
    expect(text).toContain("Crabs");
    expect(text).toContain("83400, 147900, -3400");
    expect(text).toContain("10.0.0.1:50000");
    expect(text).toContain("HWID (MAC)");
    // Section titles are uppercased by CSS, which innerText reflects.
    expect(text.toLowerCase()).toContain("same ip (1 other)");
    expect(text).toContain("3,000 / 4,000");
    expect(text).not.toContain("Disconnected");

    await dialog.getByRole("button", { name: /alice2/ }).click();
    await see(dialog, "Characters on the account (1)");
    expect(await dialog.innerText()).not.toContain("Lv 76 Duelist");
  });

  browserTest("details follow a client until it disconnects, and keep what was seen", async () => {
    let connected = [HERO, ALT];
    const { page } = await openAudit({ [CLIENTS]: () => ok(payload(connected)) }, true);
    const dialog = await openDetails(page, "alice");
    const gone = dialog.getByText("This client has disconnected");
    expect(await gone.count()).toBe(0);

    connected = [ALT];
    // The page asks again every 5 s.
    await page.clock.fastForward(5_000);
    await gone.waitFor();
    expect(await dialog.innerText()).toContain("Lv 76 Duelist");
  });

  browserTest("a server that did not answer is named", async () => {
    const { page } = await openAudit({ [CLIENTS]: ok(payload([HERO], false)) });
    const note = await page.getByRole("status").innerText();
    expect(note).toContain("Login server did not answer");
    expect(note).toContain("Connection refused");
    expect(note).not.toContain("Game server");
  });

  browserTest("monitoring switched off reads as disabled", async () => {
    const { page } = await openAudit({ [CLIENTS]: apiError("unavailable", 503) });
    expect(await page.getByRole("alert").innerText()).toContain("MonitorTargets is empty");
  });

  browserTest("disconnect asks first, then names the connection to the API", async () => {
    const DISCONNECT = "POST /admin/monitor/clients/disconnect";
    const { page, calls } = await openAudit({
      [CLIENTS]: ok(payload([HERO, ALT])),
      [DISCONNECT]: NO_CONTENT,
    });
    const dialog = await openDetails(page, "alice");
    await dialog.getByRole("button", { name: "Disconnect", exact: true }).click();
    await see(dialog, "The character is saved and leaves the world");
    expect(calls(DISCONNECT)).toHaveLength(0);

    await dialog.getByRole("button", { name: "Disconnect", exact: true }).click();
    await see(dialog, "Disconnected.");
    expect(calls(DISCONNECT).map((call) => call.body)).toEqual([
      {
        service: "game_server",
        id: 7,
        connectedMs: NOW - 600_000,
        ip: "10.0.0.1",
        account: "alice",
      },
    ]);
  });

  browserTest("ban from the details covers the address and disconnects", async () => {
    const BAN = "POST /admin/ip-bans";
    const { page, calls } = await openAudit({
      [CLIENTS]: ok(payload([HERO, ALT, NEWCOMER])),
      [BAN]: ({ body }) =>
        ok(
          {
            ban: { ...(body as object), bannedBy: ADMIN.email, createdAt: NOW },
            disconnected: 2,
            disconnectErrors: [],
          },
          201,
        ),
    });
    const dialog = await openDetails(page, "alice");
    await dialog.getByRole("button", { name: /Disconnect and ban IP/ }).click();
    expect(await dialog.getByLabel("IP address").inputValue()).toBe("10.0.0.1");
    // Hero and Alt share the address: both go.
    expect(await dialog.innerText()).toContain("2 connections are on 10.0.0.1");

    await dialog.getByLabel("Length").selectOption("1 day");
    await dialog.getByLabel("Reason").fill("botting");
    await dialog.getByRole("button", { name: "Ban and disconnect" }).click();
    await see(dialog, "disconnected 2 connections");

    expect(calls(BAN)).toHaveLength(1);
    const body = calls(BAN)[0]!.body as { expiresAt: number };
    expect(body).toMatchObject({ ip: "10.0.0.1", reason: "botting", disconnect: true });
    // A day from the server's clock, which the login server will compare it
    // against — not the viewer's.
    expect(Math.abs(body.expiresAt - (NOW + 86_400_000))).toBeLessThan(60_000);
  });

  browserTest("banned IPs are listed, edited and lifted", async () => {
    const EDIT = "PUT /admin/ip-bans/10.0.0.0";
    const LIFT = "DELETE /admin/ip-bans/203.0.113.9";
    const bans: IpBan[] = [
      {
        ip: "10.0.0.0",
        expiresAt: null,
        reason: "proxy range",
        bannedBy: "admin@example.com",
        createdAt: NOW - 86_400_000,
      },
      {
        ip: "203.0.113.9",
        expiresAt: NOW - 60_000,
        reason: "",
        bannedBy: "other@example.com",
        createdAt: NOW - 2 * 86_400_000,
      },
    ];
    const { page, calls } = await openAudit({
      [CLIENTS]: ok(payload([HERO, ALT])),
      [BANS]: ok({ nowMs: NOW, bans }),
      [EDIT]: ({ body }) => ok(body),
      [LIFT]: NO_CONTENT,
    });
    await clientRows(page, 2);
    const table = page.locator("table").nth(1);
    const text = await table.innerText();
    expect(text).toContain("10.0.0.0");
    // `10.0.0.0` is the whole 10.* range, so it covers both connected clients.
    expect(text).toContain("(10.*.*.*)");
    expect(text).toContain("2 connected");
    expect(text).toContain("Permanent");
    expect(text).toContain("expired 1m 00s ago");
    expect(text).toContain("proxy range");

    await table.locator("tbody tr").first().getByRole("button", { name: "Edit" }).click();
    expect(await page.getByLabel("Length").inputValue()).toBe("keep");
    await page.getByLabel("IP address").fill("10.1.0.0");
    const save = page.getByRole("button", { name: "Save" });
    await save.click();
    await save.waitFor({ state: "detached" });
    expect(calls(EDIT).map((call) => call.body)).toEqual([
      { ip: "10.1.0.0", expiresAt: null, reason: "proxy range" },
    ]);

    const second = table.locator("tbody tr").nth(1);
    await second.getByRole("button", { name: "Remove" }).click();
    await see(second, "Lift this ban?");
    expect(calls(LIFT)).toHaveLength(0);
    await second.getByRole("button", { name: "Lift" }).click();
    await until(
      "the ban to be lifted",
      () => calls(LIFT).length,
      (n) => n === 1,
    );
  });
});
