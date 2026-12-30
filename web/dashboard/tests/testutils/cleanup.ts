/** What to close when the whole run is over; `preload.ts` calls these. */
export const atRunEnd: Array<() => Promise<unknown>> = [];
