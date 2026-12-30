import type { Page } from "playwright";

import { until } from "./browser";

const TOKEN = "e2e-turnstile-token-";

/** The `n`th token the stand-in hands out in a page, from 1. */
export const captchaToken = (n: number) => TOKEN + n;

/**
 * Replaces Cloudflare's Turnstile loader with a local stand-in: the real one
 * would come from the network, and a submit button waits for its token.
 *
 * It keeps the contract `@marsidev/react-turnstile` relies on: the script
 * defines `window.turnstile`, then calls the `?onload=` callback the library
 * registered on `window`. Each `render` and each `reset` starts a challenge,
 * and a challenge gives one token, as tokens are single-use. Unless `manual`,
 * it is solved on the next tick, like the real widget with a test key.
 */
export async function stubTurnstile(page: Page, manual: boolean): Promise<void> {
  await page.route("**/challenges.cloudflare.com/**", (route) =>
    route.fulfill({
      contentType: "text/javascript",
      body: `(() => {
        let callback = null;
        let waiting = false;
        let solved = 0;
        window.solveCaptcha = () => {
          if (!callback || !waiting) return false;
          waiting = false;
          solved += 1;
          callback("${TOKEN}" + solved);
          return true;
        };
        const challenge = () => {
          waiting = true;
          if (!${manual}) setTimeout(window.solveCaptcha, 0);
        };
        window.turnstile = {
          render(el, params) {
            callback = params.callback;
            challenge();
            return "stub-widget";
          },
          reset: challenge,
          remove() {
            callback = null;
          },
          execute() {},
          getResponse() {},
          isExpired() { return false; },
        };
        const onload = new URL(document.currentScript.src).searchParams.get("onload");
        if (onload && typeof window[onload] === "function") window[onload]();
      })();`,
    }),
  );
}

/** Solves the challenge of a `manual` stand-in, once there is one to solve. */
export async function solveCaptcha(page: Page): Promise<void> {
  await until(
    "a captcha challenge",
    () =>
      page.evaluate(
        () => (window as unknown as { solveCaptcha?: () => boolean }).solveCaptcha?.() ?? false,
      ),
    (solved) => solved,
  );
}
