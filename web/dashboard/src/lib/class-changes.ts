/**
 * What the solo-play rework changes about the classes, for the changes page.
 *
 * Copied from the game server's datapack (`stats/players/skillTrees` and
 * `stats/skills`). Change them together with those files.
 */
export const REMOVED_RACES = ["Kamael", "Ertheia"];

export const REMOVED_CLASSES: { name: string; from: string }[] = [
  { name: "Cleric", from: "Human Mystic" },
  { name: "Bishop", from: "Cleric" },
  { name: "Prophet", from: "Cleric" },
  { name: "Elven Oracle", from: "Elven Mystic" },
  { name: "Elven Elder", from: "Elven Oracle" },
  { name: "Shillien Oracle", from: "Dark Mystic" },
  { name: "Shillien Elder", from: "Shillien Oracle" },
  { name: "Swordsinger", from: "Elven Knight" },
  { name: "Bladedancer", from: "Palus Knight" },
  { name: "Warcryer", from: "Orc Shaman" },
];

/** What a character in a removed class may become: `free_change_classes`. */
export const FREE_CHANGES: { from: string; to: string }[] = [
  { from: "Cleric", to: "Wizard" },
  { from: "Bishop, Prophet", to: "Sorcerer, Necromancer or Warlock" },
  { from: "Elven Oracle", to: "Elven Wizard" },
  { from: "Elven Elder", to: "Spellsinger or Elemental Summoner" },
  { from: "Shillien Oracle", to: "Dark Wizard" },
  { from: "Shillien Elder", to: "Spellhowler or Phantom Summoner" },
  { from: "Swordsinger", to: "Temple Knight, Plains Walker or Silver Ranger" },
  { from: "Bladedancer", to: "Shillien Knight, Abyss Walker or Phantom Ranger" },
  { from: "Warcryer", to: "Earth Bender" },
];

export type SelfBuff = {
  name: string;
  icon: string;
  effect: string;
  /** Character level of each rank, in order. */
  levels: number[];
};

export const SELF_BUFFS: { group: string; who: string; buffs: SelfBuff[] }[] = [
  {
    group: "Every class",
    who: "Fighters and mages alike",
    buffs: [
      { name: "Shield", icon: "skill1040", effect: "P. Def.", levels: [7, 25, 44] },
      { name: "Wind Walk", icon: "skill1204", effect: "Speed", levels: [20, 30] },
      { name: "Magic Barrier", icon: "skill1036", effect: "M. Def.", levels: [44, 52] },
      {
        name: "Blessed Body",
        icon: "skill1045",
        effect: "Max HP",
        levels: [44, 48, 52, 56, 64, 70],
      },
      {
        name: "Blessed Soul",
        icon: "skill1048",
        effect: "Max MP",
        levels: [44, 48, 52, 56, 62, 70],
      },
      {
        name: "Counter Critical",
        icon: "skill1542",
        effect: "Defence against critical hits",
        levels: [83],
      },
    ],
  },
  {
    group: "Fighters",
    who: "On top of the common set",
    buffs: [
      { name: "Might", icon: "skill1068", effect: "P. Atk.", levels: [7, 20, 40] },
      { name: "Focus", icon: "skill1077", effect: "Critical rate", levels: [25, 44, 52] },
      { name: "Haste", icon: "skill1086", effect: "Atk. Spd.", levels: [44, 52] },
      { name: "Death Whisper", icon: "skill1242", effect: "Critical damage", levels: [40, 48, 56] },
    ],
  },
  {
    group: "Mages",
    who: "On top of the common set",
    buffs: [
      { name: "Empower", icon: "skill1059", effect: "M. Atk.", levels: [25, 44, 52] },
      {
        name: "Concentration",
        icon: "skill1078",
        effect: "Casting is interrupted less often",
        levels: [20, 30, 44, 52, 60, 68],
      },
      { name: "Acumen", icon: "skill1085", effect: "Casting Spd.", levels: [20, 35, 48] },
      { name: "Wild Magic", icon: "skill1303", effect: "Magic critical rate", levels: [62, 70] },
    ],
  },
  {
    group: "Tanks",
    who: "Paladin, Dark Avenger, Temple Knight and Shillien Knight, on top of the fighter set",
    buffs: [
      {
        name: "Blessed Shield",
        icon: "skill1243",
        effect: "Shield block rate",
        levels: [40, 48, 56, 62, 66, 70],
      },
      {
        name: "Advanced Block",
        icon: "skill1304",
        effect: "Shield defence",
        levels: [58, 66, 72],
      },
    ],
  },
];
