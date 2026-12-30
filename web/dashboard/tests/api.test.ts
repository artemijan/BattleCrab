/** The API client's `request()` (`src/lib/api.ts`), over a fake `fetch`. */
import { afterEach, describe, expect, test } from "bun:test";

import { ApiError, api } from "../src/lib/api";

const realFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = realFetch;
});

/** Answers every request with `response`, and returns the requests. */
function answer(response: Response) {
  const sent: Array<{ url: string; init: RequestInit }> = [];
  globalThis.fetch = (async (url: string, init: RequestInit) => {
    sent.push({ url, init });
    return response;
  }) as unknown as typeof fetch;
  return sent;
}

/** What a call that must fail throws. */
async function failure(call: Promise<unknown>): Promise<unknown> {
  try {
    await call;
  } catch (error) {
    return error;
  }
  throw new Error("the call did not fail");
}

describe("request", () => {
  test("sends the session cookie, and the header a cross-site form cannot", async () => {
    const sent = answer(Response.json({ login: "alice2" }, { status: 201 }));
    expect(await api.createGameAccount("alice2", "secret")).toEqual({ login: "alice2" });
    expect(sent).toHaveLength(1);
    const { url, init } = sent[0]!;
    expect(url).toEndWith("/api/v1/account/game-accounts");
    expect(init.method).toBe("POST");
    expect(init.credentials).toBe("include");
    expect(new Headers(init.headers).get("X-Requested-With")).toBe("XMLHttpRequest");
    expect(JSON.parse(init.body as string)).toEqual({ login: "alice2", password: "secret" });
  });

  test("an answer without a body is a success", async () => {
    answer(new Response(null, { status: 204 }));
    expect((await api.logout()) ?? null).toBeNull();
    answer(new Response("", { status: 202 }));
    expect((await api.forgotPassword("alice@example.com", null)) ?? null).toBeNull();
  });

  test("an error carries the server's code, message and status", async () => {
    answer(Response.json({ error: { code: "login_taken", message: "taken" } }, { status: 409 }));
    const error = await failure(api.createGameAccount("alice2", "secret"));
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ code: "login_taken", message: "taken", status: 409 });
  });

  /** A proxy in front of the API answers in HTML when the API is down. */
  test("an error whose body is not JSON is still an ApiError with its status", async () => {
    answer(new Response("<html>502 Bad Gateway</html>", { status: 502 }));
    const error = await failure(api.me());
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ code: "internal", status: 502 });
  });
});
