/** Measuring a page at several sizes without opening it again. */
import type { Page } from "playwright";

import { until } from "./browser";

/** Resizes the window and waits until the page is laid out for it. */
export async function resize(page: Page, width: number, height: number): Promise<void> {
  await page.setViewportSize({ width, height });
  await until(
    `a ${width}x${height} layout`,
    () => page.evaluate(() => [window.innerWidth, document.documentElement.clientWidth]),
    (widths) => widths.includes(width),
  );
}

/** How far the page scrolls each way, in px: 0 when it fits. */
export function overflow(page: Page): Promise<{ x: number; y: number }> {
  return page.evaluate(() => {
    const root = document.documentElement;
    return { x: root.scrollWidth - root.clientWidth, y: root.scrollHeight - root.clientHeight };
  });
}
