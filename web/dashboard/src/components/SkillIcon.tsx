import atlasUrl from "../../assets/skill-icons.webp";
import { SKILL_ICON_COLUMNS, SKILL_ICONS } from "../lib/skill-icons";

const CELL = 32;

export function SkillIcon({ icon }: { icon: string }) {
  const index = SKILL_ICONS.indexOf(icon);

  return (
    <span
      aria-hidden
      className="block size-8 shrink-0 rounded-sm bg-black/30"
      style={
        index < 0
          ? undefined
          : {
              backgroundImage: `url(${atlasUrl})`,
              backgroundPosition: `-${(index % SKILL_ICON_COLUMNS) * CELL}px -${
                Math.floor(index / SKILL_ICON_COLUMNS) * CELL
              }px`,
            }
      }
    />
  );
}
