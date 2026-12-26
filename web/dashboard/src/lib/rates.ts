/**
 * The server's rates, as shown on the landing page.
 *
 * Copied from the game server's dist/game/config/Rates.ini (RateXp, RateSp,
 * DropAmountMultiplierByItemId 57 = adena, the drop / spoil / raid / quest
 * multipliers, RateVitalityExpMultiplier). Change them together with that file.
 */
export const RATES: { label: string; value: string; note?: string }[] = [
  { label: "Experience", value: "x100" },
  { label: "Skill points", value: "x100" },
  { label: "Adena", value: "x10" },
  { label: "Drop", value: "x5", note: "chance" },
  { label: "Spoil", value: "x5", note: "chance" },
  { label: "Raid boss drop", value: "x1" },
  { label: "Quest rewards", value: "x1" },
  { label: "Vitality", value: "x2", note: "experience while vitality lasts" },
];
