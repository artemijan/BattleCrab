import type { ReactNode } from "react";

import { Link } from "react-router-dom";

import { SkillIcon } from "../components/SkillIcon";
import { SkillTile } from "../components/SkillTile";
import { Panel } from "../components/ui";
import { FREE_CHANGES, REMOVED_CLASSES, REMOVED_RACES, SELF_BUFFS } from "../lib/class-changes";
import {
  BUFF_DESCRIPTIONS,
  EARTH_BENDER,
  EARTH_LORD,
  EARTH_WIZARD,
  FEOH_EARTH_LORD,
  ORC_MYSTIC,
  type TreeSkill,
} from "../lib/earth-mage";

const TIERS: { name: string; was: string | null; from: number; skills: TreeSkill[] }[] = [
  { name: "Orc Mystic", was: null, from: 1, skills: ORC_MYSTIC },
  { name: "Earth Wizard", was: "Orc Shaman", from: 20, skills: EARTH_WIZARD },
  { name: "Earth Bender", was: "Overlord", from: 40, skills: EARTH_BENDER },
  { name: "Earth Lord", was: "Dominator", from: 76, skills: EARTH_LORD },
  { name: "Feoh Earth Lord", was: "Iss Dominator", from: 85, skills: FEOH_EARTH_LORD },
];

function byFirstLevel(skills: TreeSkill[]): [number, TreeSkill[]][] {
  const rows = new Map<number, TreeSkill[]>();
  for (const skill of skills) {
    const level = skill.learnedAt[0]!;
    rows.set(level, [...(rows.get(level) ?? []), skill]);
  }
  return [...rows];
}

function Section({
  title,
  intro,
  children,
}: {
  title: string;
  intro: string;
  children?: ReactNode;
}) {
  return (
    <Panel className="mt-4 p-6 sm:p-7">
      <h2 className="text-xl font-bold">{title}</h2>
      <p className="mt-1.5 text-sm/relaxed text-(--text-muted)">{intro}</p>
      {children}
    </Panel>
  );
}

function RemovedClasses() {
  return (
    <Section
      title="No support classes"
      intro="You no longer need a healer or a buffer in the party, so these classes, their third classes and their awakenings can no longer be chosen. Every class that is left deals damage or tanks."
    >
      <ul className="mt-5 grid gap-2 sm:grid-cols-2 md:grid-cols-3">
        {REMOVED_CLASSES.map((removed) => (
          <li key={removed.name} className="rounded-xl border border-(--surface-border) px-4 py-3">
            <p className="font-semibold">{removed.name}</p>
            <p className="text-xs text-(--text-faint)">was chosen from {removed.from}</p>
          </li>
        ))}
      </ul>
      <p className="mt-4 text-sm/relaxed text-(--text-muted)">
        Overlord and Warcryer give way to a single new line, the Earth mage. Its skill tree is
        below.
      </p>

      <h3 className="mt-6 font-semibold">Already playing one of them?</h3>
      <p className="mt-1 text-sm/relaxed text-(--text-muted)">
        Raina on Talking Island changes your class once for free. You keep your level, and the SP
        you spent on skills you lose comes back. Do it before you awaken: a removed class can't.
      </p>
      <dl className="mt-3 divide-y divide-(--surface-border) text-sm">
        {FREE_CHANGES.map((change) => (
          <div key={change.from} className="gap-4 py-2 sm:flex">
            <dt className="font-semibold sm:w-44 sm:shrink-0">{change.from}</dt>
            <dd className="text-(--text-muted)">{change.to}</dd>
          </div>
        ))}
      </dl>
    </Section>
  );
}

function RemovedRaces() {
  return (
    <Section
      title={`No ${REMOVED_RACES.join(" or ")}`}
      intro="You can no longer create characters of these races or take their classes as a subclass, dual class or awakening. Characters that already exist can still be played."
    />
  );
}

function SelfBuffs() {
  return (
    <Section
      title="Your own buffs"
      intro="Each class learns its buffs itself, at the levels the support classes used to. They work on you only and need no target. The descriptions are for the highest rank."
    >
      <div className="mt-5 space-y-6">
        {SELF_BUFFS.map((set) => (
          <div key={set.group}>
            <h3 className="font-semibold">{set.group}</h3>
            <p className="text-xs text-(--text-faint)">{set.who}</p>
            <ul className="mt-3 grid gap-2 sm:grid-cols-2">
              {set.buffs.map((buff) => (
                <li
                  key={buff.name}
                  className="flex items-start gap-3 rounded-xl border border-(--surface-border) p-3"
                >
                  <SkillIcon icon={buff.icon} />
                  <div className="min-w-0 text-sm">
                    <p>
                      <span className="font-semibold">{buff.name}</span>{" "}
                      <span className="text-(--text-muted)">{buff.effect}</span>
                    </p>
                    <p className="text-xs text-(--text-faint)">
                      Learned at {buff.levels.join(", ")}
                    </p>
                    <p className="mt-1 text-(--text-muted)">{BUFF_DESCRIPTIONS[buff.icon]}</p>
                  </div>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </div>
    </Section>
  );
}

function Cancelling() {
  return (
    <Section
      title="Cancelled buffs come back"
      intro="Skills that cancel buffs no longer remove them. They suppress up to 5 buffs for 30 seconds: the effects stop and the icons turn grey with a countdown, then the buffs return with the time they had left. Casting or dismissing a suppressed buff doesn't bring it back sooner. Steal Divinity still takes buffs for good."
    />
  );
}

function Tier({ tier }: { tier: (typeof TIERS)[number] }) {
  const upgraded = tier.skills.filter((skill) => !skill.isNew);

  return (
    <section>
      <h3 className="text-lg font-bold">{tier.name}</h3>
      <p className="text-xs text-(--text-faint)">
        From level {tier.from}
        {tier.was !== null && ` · replaces ${tier.was}`}
      </p>
      {tier.from === 85 && (
        <p className="mt-2 text-sm/relaxed text-(--text-muted)">
          Awakening is closed for every class for now, and these skills aren't final. Level 85
          characters keep their third class.
        </p>
      )}

      <ol className="mt-4 space-y-4">
        {byFirstLevel(tier.skills.filter((skill) => skill.isNew)).map(([level, skills]) => (
          <li key={level} className="flex gap-3 sm:gap-4">
            <span className="w-7 shrink-0 pt-3 text-right text-lg font-bold tabular-nums">
              <span className="sr-only">Level </span>
              {level}
            </span>
            <ul className="grid min-w-0 flex-1 gap-2 border-l border-(--surface-border) pl-3 sm:grid-cols-2 sm:pl-4">
              {skills.map((skill) => (
                <SkillTile key={skill.id} skill={skill} />
              ))}
            </ul>
          </li>
        ))}
      </ol>

      {upgraded.length > 0 && (
        <details className="mt-4 rounded-xl border border-(--surface-border) p-4">
          <summary className="cursor-pointer text-sm font-semibold">
            Further ranks of earlier skills ({upgraded.length})
          </summary>
          <ul className="mt-3 grid gap-2 sm:grid-cols-2">
            {upgraded.map((skill) => (
              <SkillTile key={skill.id} skill={skill} />
            ))}
          </ul>
        </details>
      )}
    </section>
  );
}

function EarthMage() {
  return (
    <Section
      title="The Earth mage"
      intro="Orc mystics become a damage mage in the manner of the Sorcerer and Mystic Muse, with earth as their element. No other class you can choose has the highlighted skills. The number on the left is the level at which a skill is first learned, and each description is for the highest rank listed."
    >
      <p className="mt-3 text-sm">
        <Link to="/changes/skills" className="font-semibold underline">
          Sorcerer and Feoh skills to choose from
        </Link>
      </p>
      <div className="mt-6 space-y-10">
        {TIERS.map((tier) => (
          <Tier key={tier.name} tier={tier} />
        ))}
      </div>
    </Section>
  );
}

function Soultaker() {
  return (
    <Section
      title="Soultaker"
      intro="Bedrock Destruction now belongs to the Earth mage. The Feoh Soultaker learns the same skill with Dark damage instead."
    >
      <ul className="mt-5 flex flex-wrap items-center gap-3 text-sm font-semibold">
        <li className="flex items-center gap-3 text-(--text-muted) line-through">
          <SkillIcon icon="skill11027" />
          Bedrock Destruction
        </li>
        <li className="flex items-center gap-3">
          <SkillIcon icon="skill11027" />
          Abyssal Destruction
        </li>
      </ul>
    </Section>
  );
}

/** How this server's classes differ from the original game. */
export function Changes() {
  return (
    <div>
      <h1 className="text-3xl font-bold tracking-tight">What's different here</h1>
      <p className="mt-2 text-(--text-muted)">
        We are reshaping the classes so that you can play the whole game solo. These changes are in
        development and not on the live server yet, so details may still change.
      </p>
      <RemovedClasses />
      <RemovedRaces />
      <SelfBuffs />
      <Cancelling />
      <EarthMage />
      <Soultaker />
    </div>
  );
}
