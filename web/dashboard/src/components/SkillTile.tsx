import type { TreeSkill } from "../lib/earth-mage";
import { SkillIcon } from "./SkillIcon";
import { cx } from "./ui";

function levelRange(skill: TreeSkill): string {
  if (skill.learnedAt.length === 0) return `${skill.ranks} ranks`;
  const first = skill.learnedAt[0];
  const last = skill.learnedAt.at(-1);
  const levels = first === last ? `Level ${first}` : `Levels ${first}–${last}`;
  return skill.ranks > 1 ? `${levels} · ${skill.ranks} ranks` : levels;
}

/** One skill of a tree: icon, id, the levels it is learned at, what it does. */
export function SkillTile({ skill, note }: { skill: TreeSkill; note?: string }) {
  return (
    <li
      className={cx(
        "flex items-start gap-3 rounded-xl border border-(--surface-border) p-3",
        skill.exclusive && "bg-(--surface-strong) sm:col-span-2",
      )}
    >
      <SkillIcon icon={skill.icon} />
      <div className="min-w-0 flex-1 text-sm">
        <p className="flex justify-between gap-2">
          <span className="font-semibold">{skill.name}</span>
          <span className="text-xs text-(--text-faint) tabular-nums select-all">{skill.id}</span>
        </p>
        <p className="text-xs text-(--text-faint)">
          {levelRange(skill)}
          {skill.passive && " · passive"}
          {note !== undefined && ` · ${note}`}
        </p>
        {skill.description !== undefined && (
          <p className="mt-1 text-(--text-muted)">{skill.description}</p>
        )}
      </div>
    </li>
  );
}
