// Checks the built output, because the bundler rewrites index.html.
import { describe, expect } from "bun:test";

import { STATUS } from "../src/lib/status";
import { DIST, distTest, indexHtml } from "./testutils/dist";

const meta = new Map(
  [...indexHtml.matchAll(/<meta\s+(?:property|name)="([^"]+)"\s+content="([^"]*)"/g)].map(
    ([, key, content]) => [key!, content!] as const,
  ),
);

function jpegSize(bytes: Uint8Array): { width: number; height: number } | null {
  // Skip the SOI marker, then walk segment headers.
  let offset = 2;
  while (offset < bytes.length - 9) {
    if (bytes[offset] !== 0xff) {
      offset++;
      continue;
    }
    const marker = bytes[offset + 1]!;
    // C4, C8 and CC fall in the SOF range but are not frame headers.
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
    expect(meta.get("twitter:card")).toBe("summary_large_image");
    expect(meta.get("og:url")).toStartWith("https://");
    expect(meta.get("og:image:alt")).toBeTruthy();

    const url = meta.get("og:image") ?? "";
    expect(url).toStartWith("https://");
    const picture = Bun.file(`${DIST}/${url.split("/").pop()}`);
    expect(await picture.exists()).toBe(true);

    expect([meta.get("og:image:width"), meta.get("og:image:height")]).toEqual(["1200", "630"]);
    const bytes = new Uint8Array(await picture.arrayBuffer());
    expect(jpegSize(bytes)).toEqual({ width: 1200, height: 630 });

    expect(bytes.length).toBeGreaterThan(10_000);
    expect(bytes.length).toBeLessThan(300_000);
  });

  distTest("the preview description names the same phase as the site", async () => {
    expect(meta.get("og:description")?.toLowerCase()).toContain(STATUS.phase.toLowerCase());
  });
});
