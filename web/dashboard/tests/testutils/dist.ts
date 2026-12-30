/** The built site (`bun run build`), and tests that need only its files. */
import { test } from "bun:test";

export const DIST = new URL("../../dist", import.meta.url).pathname;

const index = Bun.file(`${DIST}/index.html`);
const built = await index.exists();

/** The built index.html, or "" without a build. */
export const indexHtml = built ? await index.text() : "";

/** Why the built site cannot be tested, or null. */
export const distMissing: string | null = built
  ? null
  : "dist/ is missing: run `bun run build` first";

/**
 * A test that needs something which may be `missing`. Without it the test shows
 * as skipped, but in CI it fails: there, a run that checked nothing must not
 * look like one that passed.
 */
export function testUnless(
  missing: string | null,
  name: string,
  run: () => Promise<void>,
  timeout?: number,
): void {
  if (missing === null) {
    test(name, run, timeout);
  } else if (process.env.CI) {
    test(name, () => {
      throw new Error(missing);
    });
  } else {
    console.warn(`skipped: ${name} (${missing})`);
    test.skip(name, run);
  }
}

/** A test of the built files, without a browser. */
export function distTest(name: string, run: () => Promise<void>): void {
  testUnless(distMissing, name, run);
}
