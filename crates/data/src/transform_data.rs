//! Port of `data/xml/TransformData` (`data/stats/transformations/*.xml`, 174
//! templates on this dist). A transform swaps the player's model (display id),
//! collision, move speed, and grants the template's transform skills.
//!
//! Scope: display id (always == the transform id here; no template carries a
//! `displayId` attribute), the `FLYING` flag, per-gender `collision` /
//! `moving` (walk+run) / `skills`, the `<actions>` action-bar list
//! (`ExBasicActionList`), the `<items>` inventory block, and the `<base>`
//! combat overrides.
//!
//! Round 8 added `normal_attackable` and `<additionalSkills>`. The census
//! below is Interlude's and is wrong for Salvation: class skills reach about
//! 111 transforms (the knight stances 312-315, Kamael 260, the Soul Hound 251,
//! the awakened mounts 129-136, …); `<defense>`, `<magicDefense>` and
//! `<levels>`' `levelMod` have since been ported (F273), and Java reads
//! neither `<stats>` nor the level rows' hp/mp/cp/regen.
//!
//! **Formerly not ported: `<stats>`, `<defense>`, `<magicDefense>` and
//! `<levels>`.** A reachability census over the Interlude
//! dist (2026-08-08) found that of the 174 templates a player can enter
//! exactly **two**: transform 105 (the Rabbit event's `applyEffects`, in
//! `custom/events/Rabbits`) and transform 20008 (a 30-day mount from
//! `AttendanceRewards.xml`). Neither carries any of those four blocks, so
//! nothing that reads them would ever observe a value.
//!
//! What makes the other 172 unreachable, since a "no route" claim is the kind
//! that keeps turning out wrong here:
//! - The 32-entry `transformSkillTree.xml` has exactly **one** root entry,
//!   skill 617 Transform Onyx Beast, gated on item 9648 "Transformation
//!   Sealbook: Onyx Beast". Items 9648-9655 appear nowhere in the datapack
//!   except that tree — no drop, buylist, multisell, recipe or quest grant.
//!   Every other tree entry carries `<preRequisiteSkill id="617">`, and Java
//!   *does* enforce it (`RequestAcquireSkill:608`), so the whole tree is dead
//!   behind one unobtainable book. (The stones 10297-10305 that gate the
//!   raid-boss forms *are* droppable — but they are useless without 617.)
//! - Every remaining route is an item whose `<skills>` grants a transform
//!   skill, and each of those items is itself unobtainable on this dist.
//! - **No NPC** carries a transform-granting skill (0 of 306).
//!
//! `<base>` is ported because both live templates carry it, and for a
//! `NON_COMBAT`/`RIDING_MODE` transform Java keeps the transform's base
//! instead of the weapon's — see [`TransformBase`].

use rustc_hash::{FxHashMap, FxHashSet};

use crate::xml::attr_str as attr;
use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

pub const TRANSFORM_DIR: &str = "data/stats/transformations";

/// Java `TransformType`. Only the distinction the stat pipeline draws is
/// load-bearing: `COMBAT` and `MODE_CHANGE` let the equipped **weapon**
/// overwrite the transform's `<base>` values, every other type keeps the
/// transform's (Java `IStatFunction.calcWeaponBaseValue`, the `else if` at
/// line 76 — note the branch reads as "weapon wins", so the forms that keep
/// their own base are the ones the condition *excludes*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum TransformKind {
    Combat,
    ModeChange,
    NonCombat,
    RidingMode,
    PureStat,
    Flying,
    Cursed,
    #[default]
    Unknown,
}

impl TransformKind {
    fn parse(s: Option<&str>) -> Self {
        match s {
            Some("COMBAT") => Self::Combat,
            Some("MODE_CHANGE") => Self::ModeChange,
            Some("NON_COMBAT") => Self::NonCombat,
            Some("RIDING_MODE") => Self::RidingMode,
            Some("PURE_STAT") => Self::PureStat,
            Some("FLYING") => Self::Flying,
            Some("CURSED") => Self::Cursed,
            _ => Self::Unknown,
        }
    }

    /// Java's `calcWeaponBaseValue` gate: `true` when the equipped weapon
    /// replaces the transform's `<base>` value rather than the other way round.
    pub fn weapon_overrides_base(self) -> bool {
        matches!(self, Self::Combat | Self::ModeChange)
    }

    /// Java `Transform.isStance()` (`MODE_CHANGE`) — the sibling gate on
    /// `calcWeaponPlusBaseValue`: a stance keeps the class template's values,
    /// so its `<moving>` speeds never reach `SpeedFinalizer`.
    pub fn is_stance(self) -> bool {
        matches!(self, Self::ModeChange)
    }
}

/// `<base>` — the transform's own weapon-ish base line. Java folds each
/// attribute into the template's stat map (`TransformTemplate:89-105`), where
/// it stands in for the class base *and*, for a non-`COMBAT`/`MODE_CHANGE`
/// form, for the equipped weapon.
///
/// Every attribute defaults to Java's `set.getDouble(name, 0)` / `getInt`, so
/// an absent attribute reads as 0 — but a 0 here means "no override" for the
/// fields that stand in for a weapon, which is why each is an `Option`: Java
/// only ever `addStats`-es the key when the attribute is present.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TransformBase {
    /// `range` → `Stat.PHYSICAL_ATTACK_RANGE`.
    pub attack_range: Option<f64>,
    /// `attackSpeed` → `Stat.PHYSICAL_ATTACK_SPEED`.
    pub attack_speed: Option<f64>,
    /// `critRate` → `Stat.CRITICAL_RATE`.
    pub crit_rate: Option<f64>,
    /// `pAtk` → `Stat.PHYSICAL_ATTACK`.
    pub p_atk: Option<f64>,
    /// `mAtk` → `Stat.MAGIC_ATTACK`.
    pub m_atk: Option<f64>,
    /// `randomDamage` → `Stat.RANDOM_DAMAGE`.
    pub random_damage: Option<f64>,
    /// `attackType` → Java `getBaseAttackType`, the weapon type the attack
    /// animation and `Formulas:1513`'s hit-condition bonus read.
    pub attack_type: Option<String>,
}

/// Per-gender transform template (Java `TransformTemplate`), narrowed to the
/// consumed fields.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct TransformTemplate {
    pub collision_radius: f64,
    pub collision_height: f64,
    /// `<moving run=…>` — the transform's run speed, replacing the player's
    /// while transformed. `None` when the template omits `<moving>`.
    pub run_spd: Option<f64>,
    pub walk_spd: Option<f64>,
    /// `<moving waterRun=… waterWalk=…>` → `SWIM_RUN_SPEED`/`SWIM_WALK_SPEED`.
    #[serde(default)]
    pub swim_run_spd: Option<f64>,
    #[serde(default)]
    pub swim_walk_spd: Option<f64>,
    /// `<skills>` granted on transform (Java `addTransformSkill`), `(id, level)`.
    pub skills: Vec<(i32, i32)>,
    /// `<additionalSkills>`, `(id, level, minLevel)` in file order (Java
    /// `AdditionalSkillHolder`): granted on transform once the player's level
    /// reaches `minLevel`, and on each level-up after it (`onLevelUp`). The
    /// knight stances 312-315 carry 212-254 rows each (Aggression rising with
    /// the level), Kamael's 260 and the summoner forms 219-221 a few dozen.
    #[serde(default)]
    pub additional_skills: Vec<(i32, i32, i32)>,
    /// `<base>` — see [`TransformBase`]. `None` when the template omits it
    /// (7 of the 174 do).
    pub base: Option<TransformBase>,
    /// `<actions>` — the action-bar id list sent as `ExBasicActionList` on
    /// transform (Java `Transform.onTransform`'s `hasBasicActionList()`
    /// branch). All 174 templates carry one; untransforming restores the
    /// default list (`ExBasicActionList.STATIC_PACKET`).
    pub actions: Vec<i32>,
    /// `<items>` — Java `AdditionalItemHolder`s, `(item id, allowed)`: the
    /// allowed ones become the inventory whitelist on transform, the others
    /// the blacklist (12 templates carry the block).
    #[serde(default)]
    pub items: Vec<(i32, bool)>,
    /// `<defense>` and `<magicDefense>` (Java `getDefense(slot, default)`),
    /// keyed by `PaperdollSlot as usize`: what an occupied slot takes off the
    /// base pDef/mDef while transformed, in place of the class template's.
    #[serde(default)]
    pub base_def_by_slot: FxHashMap<usize, i32>,
    /// `<levels>`: each `<level val levelMod>` row's `levelMod` (Java
    /// `TransformLevelData`). The rows' hp/mp/cp and regen values are not
    /// kept: no finalizer reads them in Java.
    #[serde(default)]
    pub level_mods: FxHashMap<i32, f64>,
}

/// A transform (`Transform`): id, display id, flying flag, and the two gender
/// templates.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Transform {
    pub id: i32,
    /// Java `_displayId = getInt("displayId", _id)`; no template on this dist
    /// sets `displayId`, so this equals `id`.
    pub display_id: i32,
    pub flying: bool,
    /// Java `Transform.isRiding()` — `type="RIDING_MODE"` (34 of them on this
    /// dist: the horse/bike rides). `AllowRideMountsDuringSiege = False` makes
    /// a siege zone untransform them, the same way it dismounts a strider.
    pub riding: bool,
    /// Java `Transform.canSwim()` — `can_swim="1"`. Entering a `WaterZone`
    /// cancels any transform that lacks it (`WaterZone.onEnter`'s
    /// `checkTransformed(transform -> !transform.canSwim())` →
    /// `stopTransformation(true)`), which on this dist is 157 of the 174
    /// templates: nearly every transform pops the moment you go under.
    pub can_swim: bool,
    /// Java `Transform.isCombat()` — `type="COMBAT"` (89 of the 174 templates
    /// on this dist). Read by the AI's "while flying there is no move to cast"
    /// refusal: a player in a **non**-combat form who would have to walk into
    /// range is refused instead of walked.
    pub combat: bool,
    /// `normal_attackable` (Java `_canAttack`, default 1): with 0 the
    /// transformed player cannot auto-attack (`Creature.doAutoAttack`). 73
    /// templates set 0, the Rabbit (105) and the 30-day mount (20008) among
    /// them.
    pub can_attack: bool,
    /// Java `Transform.isVisual()` — `is_visual` (default 1). With 0 the
    /// transform keeps the character's own model: `getTransformationDisplayId`
    /// reports 0 to `CharInfo`. Seven templates (312–318) set it.
    pub visual: bool,
    /// The raw `type=` attribute. `combat`/`riding`/`flying` above are the
    /// long-standing derived flags; the stat pipeline needs the full value to
    /// tell `MODE_CHANGE` from the other non-`COMBAT` forms.
    pub kind: TransformKind,
    pub male: TransformTemplate,
    pub female: TransformTemplate,
}

impl TransformTemplate {
    /// What `onTransform` grants a player of `level`, in Java's order: the
    /// `<skills>`, then every `<additionalSkills>` row whose `minLevel` the
    /// level reaches (a later row for the same id overrides an earlier one, as
    /// `addTransformSkill`'s map put does).
    pub fn skills_at(&self, level: i32) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.skills.iter().copied().chain(
            self.additional_skills
                .iter()
                .filter(move |&&(_, _, min_level)| level >= min_level)
                .map(|&(id, skill_level, _)| (id, skill_level)),
        )
    }

    /// Every skill id the template can grant, at any level.
    pub fn all_skill_ids(&self) -> impl Iterator<Item = i32> + '_ {
        self.skills
            .iter()
            .map(|&(id, _)| id)
            .chain(self.additional_skills.iter().map(|&(id, _, _)| id))
    }
}

impl Transform {
    /// The gender-appropriate template (Java `getTemplate(creature)`).
    pub fn template(&self, is_female: bool) -> &TransformTemplate {
        if is_female { &self.female } else { &self.male }
    }

    /// Java `Creature.getLevelMod()` while transformed: `None` for a stance,
    /// which keeps `(level + 89) / 100`; otherwise `Transform.getLevelMod`,
    /// the level row's `levelMod`, or 1 where the template has no row.
    pub fn level_mod(&self, is_female: bool, level: i32) -> Option<f64> {
        if self.kind.is_stance() {
            return None;
        }
        Some(
            self.template(is_female)
                .level_mods
                .get(&level)
                .copied()
                .unwrap_or(1.0),
        )
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct TransformData {
    by_id: FxHashMap<i32, Transform>,
    /// Every skill id any transform template grants (either gender), less the
    /// ids a skill tree can teach once [`Self::forget_learnable`] has run.
    /// Transform skills are session-only in Java (`Player._transformSkills`,
    /// which `storeSkills` never writes), so the persistence boundary filters
    /// these with [`Self::is_transform_skill`]; a learnable id a transform
    /// overrides is handled by `TransformGrantedSkills` instead.
    skill_ids: FxHashSet<i32>,
}

impl TransformData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut by_id = FxHashMap::default();
        {
            for path in crate::xml::xml_files_in(format!("{file_path}{TRANSFORM_DIR}")) {
                if let Ok(content) = std::fs::read_to_string(&path)
                    && let Some(t) = parse(&content)
                {
                    by_id.insert(t.id, t);
                }
            }
        }
        info!("TransformData: Loaded {} transforms.", by_id.len());
        Self::from_transforms(by_id)
    }

    fn from_transforms(by_id: FxHashMap<i32, Transform>) -> Self {
        let skill_ids = by_id
            .values()
            .flat_map(|t: &Transform| t.male.all_skill_ids().chain(t.female.all_skill_ids()))
            .collect();
        Self { by_id, skill_ids }
    }

    pub fn empty() -> Self {
        Self {
            by_id: FxHashMap::default(),
            skill_ids: FxHashSet::default(),
        }
    }

    pub fn get(&self, id: i32) -> Option<&Transform> {
        self.by_id.get(&id)
    }

    /// Add one `<transform>` from XML text, as the loader would.
    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_xml_for_test(&mut self, xml: &str) {
        let t = parse(xml).expect("test transform parses");
        self.by_id.insert(t.id, t);
    }

    /// Drop from the transform-skill set every id some skill tree teaches.
    /// 72 learnable ids also sit in a transform's `<skills>` (Aggression 28,
    /// the cubic summons 10/22/33/67, …) and 12 more in `<additionalSkills>`;
    /// filtering those out of every save and login would take a learned skill
    /// away from whoever shares the id with a form. Run once at load, when the
    /// skill trees exist.
    pub fn forget_learnable(&mut self, learnable: &std::collections::BTreeSet<i32>) {
        self.skill_ids.retain(|id| !learnable.contains(id));
    }

    /// Whether `id` is a transform-only skill (Dismount 839, Dissonance
    /// 5437, …). These live in the `SkillBook` only while the transform is
    /// active and must never reach `character_skills` — a row that leaks there
    /// re-applies the skill's passives (e.g. Dissonance's Accuracy -50) on
    /// every login with no transform backing it.
    pub fn is_transform_skill(&self, id: i32) -> bool {
        self.skill_ids.contains(&id)
    }

    /// Java `Creature.getLevelMod()` for a player in transform `transform_id`
    /// (0 = none): `(level + 89) / 100`, or the form's own (see
    /// [`Transform::level_mod`]).
    pub fn level_mod(&self, transform_id: i32, is_female: bool, level: i32) -> f64 {
        (transform_id != 0)
            .then(|| self.get(transform_id))
            .flatten()
            .and_then(|tf| tf.level_mod(is_female, level))
            .unwrap_or((level as f64 + 89.0) / 100.0)
    }
}

/// Parse one `<transform>` file. Returns `None` if the id is missing.
fn parse(content: &str) -> Option<Transform> {
    let mut reader = Reader::from_str(content);
    let mut id = None;
    let mut flying = false;
    let mut riding = false;
    let mut combat = false;
    let mut can_swim = false;
    let mut can_attack = true;
    let mut visual = true;
    let mut kind = TransformKind::Unknown;
    let mut male = TransformTemplate::default();
    let mut female = TransformTemplate::default();
    // 0 = male, 1 = female; which gender block we're inside.
    let mut gender = 0usize;
    let mut in_skills = false;
    // `<actions>` holds its ids as whitespace-separated *text*, not attributes,
    // so the text event that follows the open tag has to be routed to the
    // gender block that opened it.
    let mut in_actions = false;
    let mut in_items = false;
    let mut in_additional = false;

    let handle =
        |e: &quick_xml::events::BytesStart, tmpl: &mut TransformTemplate, in_skills: &mut bool| {
            // SKIP(census): `<stats>` (106 templates), `<defense>` (106),
            // `<magicDefense>` (106) and `<levels>` (60) are read by nothing
            // and parsed by nothing, deliberately. Of the 174 templates only
            // two are enterable by a player on this dist — 105 and 20008 — and
            // neither carries any of the four; the module header above records
            // the routes and why each of the other 172 is dead. Parsing them
            // without a consumer would be a registry line, not a port. Redo
            // the census before adding them: the answer changes the moment the
            // datapack gains a source for item 9648.
            match e.name().as_ref() {
                "base" => {
                    let num = |k: &str| attr(e, k).and_then(|s| s.trim().parse::<f64>().ok());
                    tmpl.base = Some(TransformBase {
                        attack_range: num("range"),
                        attack_speed: num("attackSpeed"),
                        crit_rate: num("critRate"),
                        p_atk: num("pAtk"),
                        m_atk: num("mAtk"),
                        random_damage: num("randomDamage"),
                        attack_type: attr(e, "attackType"),
                    });
                }
                "defense" | "magicDefense" => {
                    // Java's `TransformTemplate` reads these twelve (no `hair`).
                    for key in [
                        "chest",
                        "legs",
                        "head",
                        "feet",
                        "gloves",
                        "underwear",
                        "cloak",
                        "rear",
                        "lear",
                        "rfinger",
                        "lfinger",
                        "neck",
                    ] {
                        if let (Some(v), Some(slot)) = (
                            attr(e, key).and_then(|s| s.trim().parse().ok()),
                            crate::player_template::def_slot_index(key),
                        ) {
                            tmpl.base_def_by_slot.insert(slot, v);
                        }
                    }
                }
                "level" => {
                    if let (Some(lvl), Some(m)) = (
                        attr(e, "val").and_then(|s| s.trim().parse().ok()),
                        attr(e, "levelMod").and_then(|s| s.trim().parse().ok()),
                    ) {
                        tmpl.level_mods.insert(lvl, m);
                    }
                }
                "collision" => {
                    if let Some(r) = attr(e, "radius").and_then(|s| s.parse().ok()) {
                        tmpl.collision_radius = r;
                    }
                    if let Some(h) = attr(e, "height").and_then(|s| s.parse().ok()) {
                        tmpl.collision_height = h;
                    }
                }
                "moving" => {
                    tmpl.run_spd = attr(e, "run").and_then(|s| s.parse().ok());
                    tmpl.walk_spd = attr(e, "walk").and_then(|s| s.parse().ok());
                    tmpl.swim_run_spd = attr(e, "waterRun").and_then(|s| s.parse().ok());
                    tmpl.swim_walk_spd = attr(e, "waterWalk").and_then(|s| s.parse().ok());
                }
                "skills" => *in_skills = true,
                "skill" if *in_skills => {
                    if let (Some(sid), level) = (
                        attr(e, "id").and_then(|s| s.parse().ok()),
                        attr(e, "level").and_then(|s| s.parse().ok()).unwrap_or(1),
                    ) {
                        tmpl.skills.push((sid, level));
                    }
                }
                _ => {}
            }
        };

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match e.name().as_ref() {
                "transform" => {
                    id = attr(&e, "id").and_then(|s| s.parse().ok());
                    let ty = attr(&e, "type");
                    kind = TransformKind::parse(ty.as_deref());
                    flying = ty.as_deref() == Some("FLYING");
                    riding = ty.as_deref() == Some("RIDING_MODE");
                    combat = ty.as_deref() == Some("COMBAT");
                    // `set.getInt("can_swim", 0) == 1` — absent means "no".
                    can_swim = attr(&e, "can_swim").as_deref() == Some("1");
                    // `set.getInt("normal_attackable", 1) == 1`.
                    can_attack = attr(&e, "normal_attackable")
                        .is_none_or(|v| v.trim().parse::<i32>().ok() == Some(1));
                    // `set.getInt("is_visual", 1) == 1`.
                    visual = attr(&e, "is_visual")
                        .is_none_or(|v| v.trim().parse::<i32>().ok() == Some(1));
                }
                "Male" => {
                    gender = 0;
                    in_skills = false;
                }
                "Female" => {
                    gender = 1;
                    in_skills = false;
                }
                "actions" => in_actions = true,
                "items" => in_items = true,
                "additionalSkills" => in_additional = true,
                "skill" if in_additional => {
                    let tmpl = if gender == 0 { &mut male } else { &mut female };
                    let num = |k: &str| attr(&e, k).and_then(|s| s.trim().parse::<i32>().ok());
                    if let (Some(skill_id), Some(level), Some(min_level)) =
                        (num("id"), num("level"), num("minLevel"))
                    {
                        tmpl.additional_skills.push((skill_id, level, min_level));
                    }
                }
                "item" if in_items => {
                    let tmpl = if gender == 0 { &mut male } else { &mut female };
                    if let Some(item_id) = attr(&e, "id").and_then(|s| s.parse().ok()) {
                        // `parseBoolean(attrs, "allowed")`: absent reads false.
                        let allowed = attr(&e, "allowed").as_deref() == Some("true");
                        tmpl.items.push((item_id, allowed));
                    }
                }
                _ => {
                    let tmpl = if gender == 0 { &mut male } else { &mut female };
                    handle(&e, tmpl, &mut in_skills);
                }
            },
            Ok(Event::Text(t)) if in_actions => {
                let tmpl = if gender == 0 { &mut male } else { &mut female };
                tmpl.actions
                    .extend(t.split_whitespace().filter_map(|s| s.parse::<i32>().ok()));
            }
            Ok(Event::End(e)) if e.name().as_ref() == "actions" => in_actions = false,
            Ok(Event::End(e)) if e.name().as_ref() == "items" => in_items = false,
            Ok(Event::End(e)) if e.name().as_ref() == "additionalSkills" => in_additional = false,
            Ok(Event::End(e)) if e.name().as_ref() == "skills" => in_skills = false,
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let id = id?;
    Some(Transform {
        id,
        display_id: id,
        flying,
        riding,
        combat,
        can_attack,
        visual,
        kind,
        can_swim,
        male,
        female,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `<actions>` carries its ids as element **text**, and each gender block
    /// has its own — so the text event has to be routed to the block that
    /// opened it. Getting that wrong silently gives the female template the
    /// male list (or an empty one), which no downstream assertion would catch.
    #[test]
    fn actions_and_base_parse_per_gender() {
        let xml = r#"
        <list>
          <transform id="4242" type="NON_COMBAT" can_swim="0">
            <Male>
              <common>
                <base range="20" attackSpeed="300" attackType="SWORD"
                      critRate="5" mAtk="7" pAtk="9" randomDamage="10" />
                <collision radius="5" height="4.5" />
              </common>
              <actions>1 2 3</actions>
            </Male>
            <Female>
              <common>
                <base range="21" attackSpeed="301" attackType="FIST"
                      critRate="6" mAtk="8" pAtk="10" randomDamage="11" />
                <collision radius="6" height="5.5" />
              </common>
              <actions>7 8 9 10</actions>
            </Female>
          </transform>
        </list>"#;
        let t = parse(xml).expect("parses");
        assert_eq!(t.kind, TransformKind::NonCombat);
        assert!(!t.kind.weapon_overrides_base(), "NON_COMBAT keeps its base");

        assert_eq!(t.male.actions, vec![1, 2, 3]);
        assert_eq!(
            t.female.actions,
            vec![7, 8, 9, 10],
            "the female block gets its own list, not the male one"
        );

        let m = t.male.base.as_ref().expect("male <base>");
        assert_eq!(m.p_atk, Some(9.0));
        assert_eq!(m.m_atk, Some(7.0));
        assert_eq!(m.crit_rate, Some(5.0));
        assert_eq!(m.attack_speed, Some(300.0));
        assert_eq!(m.attack_range, Some(20.0));
        assert_eq!(m.random_damage, Some(10.0));
        assert_eq!(m.attack_type.as_deref(), Some("SWORD"));

        let f = t.female.base.as_ref().expect("female <base>");
        assert_eq!(f.p_atk, Some(10.0), "female base is the female block's");
        assert_eq!(f.attack_type.as_deref(), Some("FIST"));
    }

    /// `is_visual` (Java `set.getInt("is_visual", 1) == 1`): absent is a
    /// visual transform; `0` keeps the character's own model.
    #[test]
    fn is_visual_defaults_on_and_reads_zero_as_off() {
        let visual = parse(r#"<list><transform id="1" type="COMBAT"><Male/></transform></list>"#)
            .expect("parses");
        assert!(visual.visual);
        let hidden = parse(
            r#"<list><transform id="312" type="MODE_CHANGE" is_visual="0"><Male/></transform></list>"#,
        )
        .expect("parses");
        assert!(!hidden.visual);
    }

    /// `<items>` per gender, as `(id, allowed)`; a missing `allowed` reads
    /// false, as Java's `parseBoolean` does.
    #[test]
    fn items_parse_per_gender() {
        let xml = r#"
        <list>
          <transform id="4243" type="COMBAT">
            <Male>
              <items>
                <item id="57" allowed="true" />
                <item id="1463" />
              </items>
            </Male>
            <Female>
              <items>
                <item id="1835" allowed="false" />
              </items>
            </Female>
          </transform>
        </list>"#;
        let t = parse(xml).expect("parses");
        assert_eq!(t.male.items, vec![(57, true), (1463, false)]);
        assert_eq!(t.female.items, vec![(1835, false)]);
    }

    /// A template with no `<base>` must report `None`, not a zero-filled block:
    /// `Some(all zeroes)` would make `p_atk` 0 for every form that carries no
    /// base, which is a silent nerf rather than "no override".
    #[test]
    fn a_template_without_base_reports_none() {
        let xml = r#"
        <list>
          <transform id="4243" type="COMBAT">
            <Male><common><collision radius="5" height="4.5" /></common></Male>
          </transform>
        </list>"#;
        let t = parse(xml).expect("parses");
        assert!(t.male.base.is_none(), "absent <base> stays None");
        assert!(t.male.actions.is_empty(), "absent <actions> stays empty");
        assert!(t.kind.weapon_overrides_base(), "COMBAT lets the weapon win");
    }
    fn transforms(files: &[&str]) -> TransformData {
        TransformData::from_transforms(
            files
                .iter()
                .map(|xml| parse(xml).expect("parses"))
                .map(|t| (t.id, t))
                .collect(),
        )
    }

    /// `<levels>` gives a transformed player the form's own level modifier (1
    /// for a level without a row), `<defense>`/`<magicDefense>` its per-slot
    /// base defence. A stance and an untransformed player keep
    /// `(level + 89) / 100`.
    #[test]
    fn transform_levels_and_slot_defence() {
        use crate::model::inventory::PaperdollSlot;
        let data = transforms(&[
            r#"<list><transform id="1" type="COMBAT">
                <Male>
                    <common><defense chest="31" /><magicDefense neck="13" /></common>
                    <levels><level val="21" levelMod="2.5" /></levels>
                </Male>
                <Female />
            </transform></list>"#,
            r#"<list><transform id="2" type="MODE_CHANGE">
                <Male><levels><level val="21" levelMod="2.5" /></levels></Male>
            </transform></list>"#,
        ]);
        assert_eq!(data.level_mod(1, false, 21), 2.5);
        assert_eq!(data.level_mod(1, false, 31), 1.0, "no row for the level");
        assert_eq!(
            data.level_mod(1, true, 21),
            1.0,
            "the female block has none"
        );
        assert_eq!(data.level_mod(2, false, 21), 1.1, "a stance");
        assert_eq!(data.level_mod(0, false, 21), 1.1, "not transformed");

        let male = data.get(1).unwrap().template(false);
        let slot = |s: PaperdollSlot| male.base_def_by_slot.get(&(s as usize)).copied();
        assert_eq!(slot(PaperdollSlot::Chest), Some(31));
        assert_eq!(slot(PaperdollSlot::Neck), Some(13));
        assert_eq!(slot(PaperdollSlot::Legs), None);
    }

    /// `normal_attackable` and `<additionalSkills>`: a row joins the form's
    /// skills from its `minLevel` on, after the plain ones, and counts as a
    /// transform skill unless a skill tree teaches it.
    #[test]
    fn additional_skills_and_normal_attackable_load() {
        let mut data = transforms(&[
            r#"<list><transform id="1" type="MODE_CHANGE">
                <Male>
                    <skills><skill id="28" level="18" /></skills>
                    <additionalSkills>
                        <skill id="28" level="19" minLevel="44" />
                        <skill id="957" level="1" minLevel="85" />
                    </additionalSkills>
                </Male>
                <Female><skills><skill id="30" level="1" /></skills></Female>
            </transform></list>"#,
            r#"<list><transform id="2" type="NON_COMBAT" normal_attackable="0"><Male /></transform></list>"#,
        ]);
        assert!(data.get(1).unwrap().can_attack);
        assert!(!data.get(2).unwrap().can_attack);

        let male = data.get(1).unwrap().template(false);
        let at = |level: i32| male.skills_at(level).collect::<Vec<_>>();
        assert_eq!(at(43), [(28, 18)]);
        assert_eq!(at(44), [(28, 18), (28, 19)]);
        assert_eq!(at(85), [(28, 18), (28, 19), (957, 1)]);

        for id in [28, 30, 957] {
            assert!(data.is_transform_skill(id), "skill {id}");
        }
        data.forget_learnable(&std::collections::BTreeSet::from([28]));
        assert!(!data.is_transform_skill(28), "a tree teaches it");
        assert!(data.is_transform_skill(957));
    }
}
