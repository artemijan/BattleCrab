// A preload hook runs after all test files, one in a test file after the first.
// Do not import a module that uses `test` here: a preload has only the hooks.
import { afterAll } from "bun:test";

import { atRunEnd } from "./cleanup";

// Chrome's goodbye now and then never arrives, and Playwright ends the process
// with this one anyway.
const PATIENCE_MS = 3_000;

afterAll(async () => {
  await Promise.race([Promise.all(atRunEnd.map((close) => close())), Bun.sleep(PATIENCE_MS)]);
});
