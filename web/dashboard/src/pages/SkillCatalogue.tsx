import { Link } from "react-router-dom";

import { SkillTile } from "../components/SkillTile";
import { Panel } from "../components/ui";
import {
  EARTH_BENDER,
  EARTH_LORD,
  EARTH_WIZARD,
  FEOH_EARTH_LORD,
  ORC_MYSTIC,
} from "../lib/earth-mage";
import { SKILL_CATALOGUE } from "../lib/skill-catalogue";

const EARTH_MAGE_IDS = new Set(
  [ORC_MYSTIC, EARTH_WIZARD, EARTH_BENDER, EARTH_LORD, FEOH_EARTH_LORD]
    .flat()
    .map((skill) => skill.id),
);

const anchor = (name: string) => name.toLowerCase().replaceAll(" ", "-");

/** Sorcerer and Feoh skills to pick the Earth mage's replacements from. */
export function SkillCatalogue() {
  return (
    <div>
      <h1 className="text-3xl font-bold tracking-tight">Sorcerer and Feoh skills</h1>
      <p className="mt-2 text-(--text-muted)">
        A list to choose from for the{" "}
        <Link to="/changes" className="underline">
          Earth mage
        </Link>
        . The number in each corner is the skill's id. Descriptions are for the highest rank.
      </p>
      <nav className="mt-4 flex flex-wrap gap-x-4 gap-y-2 text-sm">
        {SKILL_CATALOGUE.map((group) => (
          <a key={group.name} href={`#${anchor(group.name)}`} className="font-semibold underline">
            {group.name}
          </a>
        ))}
      </nav>
      {SKILL_CATALOGUE.map((group) => (
        <Panel key={group.name} className="mt-4 p-6 sm:p-7">
          <h2 id={anchor(group.name)} className="scroll-mt-28 text-xl font-bold">
            {group.name}
          </h2>
          <ul className="mt-4 grid gap-2 sm:grid-cols-2">
            {group.skills.map((skill) => (
              <SkillTile
                key={skill.id}
                skill={skill}
                note={EARTH_MAGE_IDS.has(skill.id) ? "Earth mage has it" : undefined}
              />
            ))}
          </ul>
        </Panel>
      ))}
    </div>
  );
}
