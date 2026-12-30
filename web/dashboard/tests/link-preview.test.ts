/**
 * The link-preview card, checked against the **built** output rather than the
 * source — the bundler rewrites index.html, and a card that only works before
 * the build is a card that does not work.
 *
 * None of this is visible in the app. A broken preview shows up when someone
 * posts the link somewhere public, which is the worst time to find out.
 */
import { describe, expect } from "bun:test";

import { STATUS } from "../src/lib/status";
import { DIST, distTest, indexHtml } from "./testutils/dist";

/** The page's `<meta>` tags, by `property` or `name`. */
const meta = new Map(
  [...indexHtml.matchAll(/<meta\s+(?:property|name)="([^"]+)"\s+content="([^"]*)"/g)].map(
    ([, key, content]) => [key!, content!] as const,
  ),
);

/** Reads the dimensions out of a JPEG's start-of-frame marker. */
function jpegSize(bytes: Uint8Array): { width: number; height: number } | null {
  // Skip the SOI marker, then walk segment headers.
  let offset = 2;
  while (offset < bytes.length - 9) {
    if (bytes[offset] !== 0xff) {
      offset++;
      continue;
    }
    const marker = bytes[offset + 1]!;
    // SOF0..SOF15 carry the frame dimensions; C4/C8/CC are other segments that
    // fall inside the same numeric range.
    if (marker >= 0xc0 && marker <= 0xcf && marker !== 0xc4 && marker !== 0xc8 && marker !== 0xcc) {
      return {
        height: (bytes[offset + 5]! << 8) | bytes[offset + 6]!,
        width: (bytes[offset + 7]! << 8) | bytes[offset + 8]!,
      };
    }
    offset += 2 + ((bytes[offset + 2]! << 8) | bytes[offset + 3]!);
  }
  return null;
}

describe("link preview", () => {
  distTest("the card is complete, and its picture is in dist with the declared size", async () => {
    // Twitter reads og:* for content but needs this for the layout; without it
    // the card is a small square thumbnail.
    expect(meta.get("twitter:card")).toBe("summary_large_image");
    expect(meta.get("og:url")).toStartWith("https://");
    expect(meta.get("og:image:alt")).toBeTruthy();

    // Crawlers do not resolve relative paths the way a browser does; a relative
    // og:image is the single most common reason a card renders blank.
    const url = meta.get("og:image") ?? "";
    expect(url).toStartWith("https://");
    // Whatever the URL's last segment is, it has to be a file the server can
    // actually serve — build.ts copies it, unhashed, for exactly this reason.
    const picture = Bun.file(`${DIST}/${url.split("/").pop()}`);
    expect(await picture.exists()).toBe(true);

    // Platforms lay the card out from the declared size before the image
    // arrives, so a mismatch shows as a jump or a letterboxed card. This is the
    // ratio Twitter's summary_large_image expects.
    expect([meta.get("og:image:width"), meta.get("og:image:height")]).toEqual(["1200", "630"]);
    const bytes = new Uint8Array(await picture.arrayBuffer());
    expect(jpegSize(bytes)).toEqual({ width: 1200, height: 630 });

    expect(bytes.length).toBeGreaterThan(10_000); // not a truncated write
    // Well inside every platform's limit (Twitter's is 5 MB), and small enough
    // that a chat unfurl is instant. PNG at this size was ~470 KiB.
    expect(bytes.length).toBeLessThan(300_000);
  });

  /**
   * index.html cannot import `STATUS`, so the phase is written out twice. This
   * is what stops the two drifting: a shared link still advertising "early
   * alpha" months into open beta is worse than one carrying no status at all,
   * and nobody re-reads their own meta tags.
   */
  distTest("the preview description names the same phase as the site", async () => {
    expect(meta.get("og:description")?.toLowerCase()).toContain(STATUS.phase.toLowerCase());
  });
});
