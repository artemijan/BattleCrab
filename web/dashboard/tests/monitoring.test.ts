/**
 * The admin monitoring and log-search pages against a stubbed API.
 *
 * What these pin down is the part `tsc` cannot see: that a gap in the data is
 * drawn as a gap, that game-only charts stay off the login server's tab, that
 * "Load older" really sends the server's cursor back, and that a search cut
 * short by its budget is presented as unfinished rather than as the end.
 */
import { describe, expect } from "bun:test";

import { type Call, type Stub, apiError, ok, openPage, see, textOf } from "./testutils/api";
import { browserTest } from "./testutils/browser";
import { ADMIN } from "./testutils/fixtures";

const openAdmin = (path: string, stubs: Record<string, Stub>) =>
  openPage(path, { account: ADMIN, viewport: { width: 1200, height: 1400 }, stubs });

const SERIES = "GET /admin/monitor/series";
const SEARCH = "GET /admin/logs/search";

const SERVICES = {
  services: [
    {
      service: "game_server",
      address: "127.0.0.1:7779",
      up: true,
      lastPollMs: 1,
      lastSampleTs: 1,
      startedMs: 1,
      lastError: null,
      uptimeSeconds: 2 * 3600 + 300,
    },
    {
      service: "login_server",
      address: "127.0.0.1:7780",
      up: false,
      lastPollMs: 1,
      lastSampleTs: null,
      startedMs: null,
      lastError: "Connection refused (os error 61)",
      uptimeSeconds: null,
    },
  ],
  pollSeconds: 5,
  retentionDays: 7,
};

/** Series over the requested range: 12 buckets with a two-bucket hole. */
function series({ query }: Call) {
  const from = Number(query.get("from"));
  const to = Number(query.get("to"));
  const bucketMs = 300_000;
  const ts: number[] = [];
  for (let t = Math.ceil(from / bucketMs) * bucketMs; t < to && ts.length < 12; t += bucketMs) {
    ts.push(t);
  }
  const hole = (i: number) => i === 5 || i === 6;
  const kept = ts.filter((_, i) => !hole(i));
  const col = (v: number) => kept.map(() => v);
  return {
    from,
    to,
    bucketMs,
    aggregation: {},
    ts: kept,
    samples: col(60),
    intervalMs: col(300_000),
    series: {
      packets_in: col(300_000),
      packets_out: col(600_000),
      bytes_in: col(3e7),
      bytes_out: col(6e7),
      connections_open: col(12),
      players_online: col(9),
      sessions_authenticating: col(1),
      sessions_lobby: col(2),
      sessions_entering: col(0),
      offline_traders: col(4),
      sessions_handshaking: col(3),
      sessions_logged_in: col(5),
      connections_accepted: col(30),
      cpu_micros: col(30_000_000),
      rss_bytes: col(512 * 1024 * 1024),
      heap_bytes: col(256 * 1024 * 1024),
      tick_busy_micros_total: col(6_000_000),
      ticks: col(3000),
      tick_overruns: col(0),
    },
  };
}

const openMonitor = () =>
  openAdmin("/admin/monitor", {
    "GET /admin/monitor/services": ok(SERVICES),
    [SERIES]: (call) => ok(series(call)),
  });

describe("monitoring page", () => {
  browserTest("each server's tab has its own cards, rates and charts", async () => {
    const { page, calls } = await openMonitor();
    const asked = (service: string) =>
      calls(SERIES).some((call) => call.query.get("service") === service);
    const titles = page.locator("h3");

    const packets = page
      .locator("div.p-4")
      .filter({ has: page.getByRole("heading", { name: "Packets", exact: true }) })
      .locator("svg path")
      .first();
    // Attached, not visible: a flat line has no height.
    await packets.waitFor({ state: "attached" });
    // Two runs, not one line bridging the missing buckets.
    expect((await packets.getAttribute("d"))?.match(/M/g)).toHaveLength(2);

    await see(page, "Up 2h 5m");
    const game = await textOf(page);
    expect(game).toContain("Down");
    expect(game).toContain("Connection refused");
    // 300 000 packets over a 300 s bucket is 1 000/s; CPU 30 s over 300 s is 10%.
    expect(game).toContain("1k/s");
    expect(game).toContain("10%");
    // Mean tick: 6 000 000 µs over 3 000 ticks = 2 ms.
    expect(game).toContain("2 ms");
    expect(game).toContain("Character select");
    expect(game).toContain("Heap");
    const gameTitles = await titles.allTextContents();
    expect(gameTitles).toContain("Game loop — mean tick (budget 100 ms)");
    expect(gameTitles).toContain("Players in world");
    expect(asked("game_server")).toBe(true);
    expect(asked("login_server")).toBe(false);

    await page.getByRole("tab", { name: "Login server" }).click();
    await see(page, "Handshaking");
    expect(asked("login_server")).toBe(true);
    const loginTitles = await titles.allTextContents();
    expect(loginTitles).toContain("Packets");
    expect(loginTitles.filter((title) => title.startsWith("Game loop"))).toEqual([]);
    expect(loginTitles).not.toContain("Players in world");
    const login = await textOf(page, "main");
    expect(login).toContain("Logged in");
    expect(login).not.toContain("Character select");
    expect(login).not.toContain("Heap");
  });

  browserTest("a legend entry explains its line on hover and on keyboard focus", async () => {
    const { page } = await openMonitor();
    const tip = page.getByRole("tooltip");
    const entry = (text: string) => page.getByRole("listitem").filter({ hasText: text });
    await entry("Character select").waitFor();
    expect(await tip.count()).toBe(0);

    await entry("Character select").hover();
    await see(tip, "character-selection screen");
    await page.mouse.move(0, 0);
    await tip.waitFor({ state: "detached" });

    await entry("Offline shops").focus();
    await see(tip, "unattended private stores");
  });

  browserTest("monitoring disabled server-side says so instead of showing charts", async () => {
    const disabled = apiError("unavailable", 503);
    const { page } = await openAdmin("/admin/monitor", {
      "GET /admin/monitor/services": disabled,
      [SERIES]: disabled,
    });
    // One for the servers' state and one in place of the charts.
    const alerts = page.getByRole("alert");
    await alerts.nth(1).waitFor();
    for (const alert of await alerts.allTextContents()) {
      expect(alert).toContain("MonitorTargets is empty");
    }
    expect(await page.locator("h3").count()).toBe(0);
  });
});

const STREAMS = {
  streams: [
    { service: "game_server", stream: "diagnostic", files: 2, oldest: 0, newestEnd: 1 },
    { service: "game_server", stream: "audit:chat", files: 1, oldest: 0, newestEnd: 1 },
    { service: "login_server", stream: "error", files: 1, oldest: 0, newestEnd: 1 },
  ],
  sources: [
    { service: "game_server", up: true, error: null },
    { service: "login_server", up: true, error: null },
  ],
};

function hit(i: number) {
  return {
    file: "game_server.2026-08-14.json",
    offset: 1000 - i,
    ts: 1_786_700_000_000 - i * 1000,
    line: {
      timestamp: "2026-08-14T00:00:00Z",
      level: i === 1 ? "ERROR" : "INFO",
      message: `event ${i}`,
      target: "gameserver::net",
      span: { account: "bob" },
    },
  };
}

describe("logs page", () => {
  browserTest("searches with the filters, pages with the cursor, flags truncation", async () => {
    const { page, calls } = await openAdmin("/admin/logs", {
      "GET /admin/logs/streams": ok(STREAMS),
      [SEARCH]: ({ query }) =>
        query.get("cursor") === "page2"
          ? ok({
              hits: [hit(3)],
              cursor: "page3",
              stopped: "maxBytes",
              truncated: true,
              scannedBytes: 1024,
              filesScanned: ["game_server.2026-08-13.json"],
              skippedOversized: 0,
            })
          : ok({
              hits: [hit(1), hit(2)],
              cursor: "page2",
              stopped: "limit",
              truncated: false,
              scannedBytes: 2048,
              filesScanned: ["game_server.2026-08-14.json"],
              skippedOversized: 0,
            }),
    });
    await see(page, "every search is recorded");

    await page.getByLabel("Text (case-insensitive)").fill("kaboom");
    await page.getByLabel("Minimum level").selectOption("warn");
    await page.getByRole("button", { name: "Search" }).click();
    await see(page, "event 1");
    const firstPage = await textOf(page, "main");
    expect(firstPage).toContain("span=");
    // "limit" only ends a page: nothing was left unsearched.
    expect(firstPage).not.toContain("have not been searched yet");

    await page.getByRole("button", { name: "Load older" }).click();
    await see(page, "event 3");
    const both = await textOf(page, "main");
    expect(both.indexOf("event 2")).toBeGreaterThan(-1);
    expect(both.indexOf("event 2")).toBeLessThan(both.indexOf("event 3"));
    expect(both).toContain("older lines have not been searched yet");
    expect(await page.getByRole("button", { name: "Keep searching" }).count()).toBe(1);

    const searches = calls(SEARCH).map((call) => call.query);
    expect(searches).toHaveLength(2);
    const first = searches[0]!;
    expect(first.get("service")).toBe("game_server");
    expect(first.get("stream")).toBe("diagnostic");
    expect(first.get("q")).toBe("kaboom");
    expect(first.get("level")).toBe("warn");
    expect(Number(first.get("to")) - Number(first.get("from"))).toBe(86_400_000);
    expect(first.has("cursor")).toBe(false);
    expect(searches[1]!.get("cursor")).toBe("page2");
  });

  browserTest("a server that did not answer is named, not silently missing", async () => {
    const { page } = await openAdmin("/admin/logs", {
      "GET /admin/logs/streams": ok({
        streams: STREAMS.streams.filter((s) => s.service === "game_server"),
        sources: [
          { service: "game_server", up: true, error: null },
          { service: "login_server", up: false, error: "Connection refused (os error 61)" },
        ],
      }),
    });
    const note = await page.getByRole("status").innerText();
    expect(note).toContain("Login server did not answer");
    expect(note).toContain("Connection refused");
    expect(note).not.toContain("Game server");
  });

  browserTest("audit streams disable the level filter and never send one", async () => {
    const { page, calls } = await openAdmin("/admin/logs", {
      "GET /admin/logs/streams": ok(STREAMS),
      [SEARCH]: ok({
        hits: [],
        cursor: null,
        stopped: null,
        truncated: false,
        scannedBytes: 0,
        filesScanned: [],
        skippedOversized: 0,
      }),
    });
    const level = page.getByLabel("Minimum level");
    await level.selectOption("error");
    expect(await level.isDisabled()).toBe(false);
    await page.getByLabel("Log", { exact: true }).selectOption("audit:chat");
    await page.getByRole("button", { name: "Search" }).click();
    await see(page, "No matching lines");

    expect(await level.isDisabled()).toBe(true);
    expect(calls(SEARCH)).toHaveLength(1);
    const { query } = calls(SEARCH)[0]!;
    expect(query.get("stream")).toBe("audit:chat");
    expect(query.has("level")).toBe(false);
  });

  browserTest("the admin tabs mark the current section, with its detail pages", async () => {
    const stubs = {
      "GET /admin/logs/streams": ok(STREAMS),
      "GET /admin/accounts/bob@example.com": ok({
        master: {
          email: "bob@example.com",
          isVerified: true,
          accessLevel: 0,
          createdTime: "2026-08-01 10:00:00",
          lastActive: 0,
          gameAccounts: 0,
          characters: 0,
        },
        gameAccounts: [],
        characters: [],
      }),
    };
    for (const [path, section] of [
      ["/admin/logs", "Logs"],
      // Not a prefix of /admin/accounts/…, yet still the Accounts section.
      ["/admin/accounts/bob%40example.com", "Accounts"],
    ] as const) {
      const { page } = await openAdmin(path, stubs);
      const nav = page.getByRole("navigation", { name: "Admin sections" });
      await nav.waitFor();
      const current = await nav.locator('[aria-current="page"]').allTextContents();
      expect(current, path).toEqual([section]);
    }
  });
});
