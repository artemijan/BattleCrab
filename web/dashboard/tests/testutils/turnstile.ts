import type { Page } from "playwright";

import { until } from "./browser";

const TOKEN = "e2e-turnstile-token-";

/** The `n`th token the stand-in hands out in a page, from 1. */
export const captchaToken = (n: number) => TOKEN + n;

/**
 * A local stand-in for Turnstile. `@marsidev/react-turnstile` relies on the
 * script defining `window.turnstile`, then calling the `?onload=` callback.
 * Unless `manual`, a challenge solves on the next tick.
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
