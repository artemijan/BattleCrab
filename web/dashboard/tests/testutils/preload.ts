/**
 * Loaded by `bun run test` before the test files (package.json). A hook here
 * runs once after all files, while one in a test file, or in a module it
 * imports, runs after the first of them.
 *
 * It must not import a module that uses `test`: a preload has only the hooks.
 */
import { afterAll } from "bun:test";

import { atRunEnd } from "./cleanup";

// Chrome's goodbye now and then never arrives, and Playwright ends the process
// with this one anyway.
const PATIENCE_MS = 3_000;

afterAll(async () => {
  await Promise.race([Promise.all(atRunEnd.map((close) => close())), Bun.sleep(PATIENCE_MS)]);
});
