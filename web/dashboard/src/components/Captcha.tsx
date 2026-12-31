import { Turnstile, type TurnstileInstance } from "@marsidev/react-turnstile";
import { useImperativeHandle, useRef, type Ref } from "react";

import { useTheme } from "../lib/theme";

// A bare identifier, not `process.env.X`: see lib/api.ts. The fallback is
// Cloudflare's always-passing test key, for `bun run dev`.
declare const __TURNSTILE_SITE_KEY__: string | undefined;

const SITE_KEY =
  (typeof __TURNSTILE_SITE_KEY__ !== "undefined" && __TURNSTILE_SITE_KEY__) ||
  "1x00000000000000000000AA";

export type CaptchaHandle = {
  reset: () => void;
};

/**
 * The token is `null` when there is no valid one. Tokens are single-use: call
 * `reset()` after any failed submit.
 */
export function Captcha({
  ref,
  onToken,
  interactionOnly = false,
}: {
  ref?: Ref<CaptchaHandle>;
  onToken: (token: string | null) => void;
  /** Collapsed unless Cloudflare demands a click. */
  interactionOnly?: boolean;
}) {
  const widget = useRef<TurnstileInstance | null>(null);
  const { theme } = useTheme();

  useImperativeHandle(ref, () => ({
    reset: () => {
      widget.current?.reset();
      onToken(null);
    },
  }));

  return (
    <Turnstile
      ref={widget}
      siteKey={SITE_KEY}
      options={{
        theme,
        size: "flexible",
        appearance: interactionOnly ? "interaction-only" : "always",
      }}
      onSuccess={(token) => onToken(token)}
      onExpire={() => onToken(null)}
      onError={() => onToken(null)}
    />
  );
}
