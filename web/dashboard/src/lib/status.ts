// The phase is repeated in `index.html` (checked by a test) and in
// `scripts/og-image.ts` (not checked: run `bun run og-image` after a change).
// `nextWhen` has no date on purpose.
export const STATUS = {
  phase: "Early alpha",
  isOpen: true,
  next: "Open beta",
  nextWhen: "Soon",
} as const;
