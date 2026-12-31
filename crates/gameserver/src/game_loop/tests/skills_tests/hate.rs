use super::*;

#[test]
fn resisted_debuff_still_aggros_monster() {
    use model::npc::{AggroList, NpcIntention};

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = spawn_debuff_target(&mut world, &mut a_rx);

    world.comp_mut::<SkillBook>(3001).0.insert(1160, 1);

    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    drain(&mut a_rx);
    world.force_rolls([0, 90]);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1160, false));

    // Look as soon as the caster lands on the list: the woken mob then fights a
    // 100 HP caster on unpinned rolls, and a dead target sends it back to
    // ACTIVE.
    for _ in 0..60 {
        advance_ticks(&mut world, 1);
        if world
            .objects
            .get_component::<AggroList>(&npc_oid)
            .is_some_and(|a| a.0.contains_key(&3001))
        {
            break;
        }
    }

    assert_eq!(
        intention(&world, npc_oid),
        NpcIntention::Attack,
        "resisted debuff still wakes the mob"
    );
    let aggro = world.comp::<AggroList>(npc_oid);
    assert!(
        aggro.0.contains_key(&3001),
        "the caster is on the mob's aggro list"
    );
}

mod hate_effects {
    use super::*;
    use model::npc::{AggroList, NpcAi, NpcIntention};
    use model::skill::effects::SkillEffect;

    const DECOY: i32 = 90001;

    fn hate_skill(world: &World, id: i32, name: &str, effect: SkillEffect) -> Skill {
        let mut skill = world
            .data
            .skill_data
            .get(1160, 1)
            .expect("fixture base")
            .clone();
        skill.id = id;
        skill.name = name.into();
        skill.effects = vec![effect];
        skill
    }

    #[test]
    fn get_agro_forces_the_npc_onto_the_caster() {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        let npc_oid = spawn_debuff_target(&mut world, &mut a_rx);
        add_hate(&mut world, npc_oid, DECOY, 500.0, 500.0);

        let skill = hate_skill(&world, 28, "Aggression", SkillEffect::GetAgro);
        effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);

        assert_eq!(
            intention(&world, npc_oid),
            NpcIntention::Attack,
            "the mob intends to attack"
        );
        let aggro = world.comp::<AggroList>(npc_oid);
        let caster_hate = aggro.0.get(&3001).map_or(0.0, |i| i.hate);
        let decoy_hate = aggro.0.get(&DECOY).map_or(0.0, |i| i.hate);
        assert!(
            caster_hate > decoy_hate,
            "caster hate ({caster_hate}) must outrank the decoy ({decoy_hate})"
        );
    }

    #[test]
    fn add_hate_raises_then_lowers_caster_hate() {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        let npc_oid = spawn_debuff_target(&mut world, &mut a_rx);

        let up = hate_skill(&world, 15, "Charm", SkillEffect::AddHate { power: 500.0 });
        effects::apply_skill_effects(&mut world, 3001, npc_oid, &up);
        assert_eq!(world.comp::<AggroList>(npc_oid).0[&3001].hate, 500.0);
        assert_eq!(
            world.comp::<NpcAi>(npc_oid).intention,
            NpcIntention::Attack,
            "positive power wakes the AI"
        );

        let down = hate_skill(&world, 15, "Charm", SkillEffect::AddHate { power: -800.0 });
        effects::apply_skill_effects(&mut world, 3001, npc_oid, &down);
        assert_eq!(
            world.comp::<AggroList>(npc_oid).0[&3001].hate,
            -300.0,
            "lowered by 800, not floored"
        );
    }

    #[test]
    fn a_bad_skill_wakes_the_mob_unless_it_sheds_hate() {
        for (name, effect, sheds_hate, hate) in [
            (
                "Bluff",
                SkillEffect::DeleteHateOfMe { chance: 0 },
                true,
                1.0,
            ),
            ("Plain Debuff", SkillEffect::Root, false, 2.0),
        ] {
            let (mut world, _db_rx, _link_rx) = combat_test_world();
            let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
            let npc_oid = spawn_debuff_target(&mut world, &mut a_rx);
            let mut skill = hate_skill(&world, 9600, name, effect);
            skill.effect_point = -1;
            assert!(skill.is_bad(), "{name} reaches the gate");
            assert_eq!(skill.has_hate_effect(), sheds_hate, "{name}");

            apply_cast_consequences(&mut world, 3001, npc_oid, &skill);

            assert_eq!(
                world.comp::<NpcAi>(npc_oid).intention == NpcIntention::Attack,
                !sheds_hate,
                "{name}: the mob is woken"
            );
            assert_eq!(
                world.comp::<AggroList>(npc_oid).0[&3001].hate,
                hate,
                "{name}: only the AI wake is suppressed, not the hate"
            );
        }
    }

    fn mob_hating_the_decoy_most() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
        let (mut world, mut a_rx) = with_caster(combat_test_world().0, 3001);
        let npc_oid = spawn_debuff_target(&mut world, &mut a_rx);
        add_hate(&mut world, npc_oid, 3001, 50.0, 50.0);
        add_hate(&mut world, npc_oid, DECOY, 900.0, 900.0);
        world.comp_mut::<NpcAi>(npc_oid).intention = NpcIntention::Attack;
        (world, a_rx, npc_oid)
    }

    #[test]
    fn delete_top_agro_drops_only_the_most_hated() {
        let (mut world, _rx, npc_oid) = mob_hating_the_decoy_most();
        world.force_rolls([0]);

        let skill = hate_skill(
            &world,
            10526,
            "Mischief",
            SkillEffect::DeleteTopAgro { chance: 100 },
        );
        assert!(skill.has_hate_effect());
        effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);

        let aggro = world.comp::<AggroList>(npc_oid);
        assert_eq!(aggro.0[&DECOY].hate, 0.0, "the top entry stops hating");
        assert_eq!(aggro.0[&3001].hate, 50.0, "the rest stay");
        assert_eq!(world.comp::<NpcAi>(npc_oid).intention, NpcIntention::Active);
    }

    #[test]
    fn delete_hate_wipes_the_whole_list_and_disengages() {
        let (mut world, _rx, npc_oid) = mob_hating_the_decoy_most();
        world.force_rolls([0]);

        let skill = hate_skill(
            &world,
            1273,
            "Eva's Serenade",
            SkillEffect::DeleteHate { chance: 80 },
        );
        effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);

        assert!(
            world.comp::<AggroList>(npc_oid).0.is_empty(),
            "the whole list is wiped, not just the caster's entry"
        );
        assert_eq!(
            world.comp::<NpcAi>(npc_oid).intention,
            NpcIntention::Active,
            "the mob disengages"
        );
    }

    /// The gate on both hate wipes is **`calcSuccess`**, not a bare roll:
    ///
    /// ```java
    /// public boolean calcSuccess(Creature effector, Creature effected, Skill skill)
    /// {
    ///     return Formulas.calcProbability(_chance, effector, effected, skill);
    /// }
    /// ```
    ///
    /// So the declared `<chance>` is a *base* that the level difference moves —
    /// `(magicLevel + baseChance − targetLevel) − abnormalResist`, times the
    /// element and trait mods. The port rolled the base flat, which made Repose
    /// land on a level-80 boss exactly as often as on a level-1 rat.
    ///
    /// Six learnable skills ride it: Repose (1034), Peace (1075), Eva's
    /// Serenade (1273), Trick (11), Bluff (358) and Forget (1156).
    #[test]
    fn a_hate_wipe_is_gated_on_the_level_difference_not_a_flat_roll() {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);

        let skill = {
            let mut s = hate_skill(
                &world,
                1034,
                "Repose",
                SkillEffect::DeleteHate { chance: 80 },
            );
            s.magic_level = 40;
            s
        };

        // A roll of 50 clears the level-5 target (40 + 80 - 5 = 115) and fails
        // a level-110 one (40 + 80 - 110 = 10). The level is on the template;
        // `for_test`'s third argument is `x`.
        let mut high = world
            .data
            .npc_data
            .get(40001)
            .cloned()
            .expect("the fixture template");
        high.id = 40002;
        high.level = 110;
        world.data.npc_data.insert_for_test(high);

        let wiped_at_level = |world: &mut World, oid_offset: i32, npc_id: i32| -> bool {
            let npc_oid = NPC_OID + 30 + oid_offset;
            add_test_npc(world, npc_oid, npc_id, "Monster", 5, 0, 0, 0);
            add_hate(world, npc_oid, 3001, 50.0, 50.0);
            world.clear_forced_rolls();
            world.force_rolls([50]);
            effects::apply_skill_effects(world, 3001, npc_oid, &skill);
            world
                .objects
                .get_component::<AggroList>(&npc_oid)
                .is_some_and(|a| a.0.is_empty())
        };

        assert_eq!(
            (
                world.data.npc_data.get(40001).map(|t| t.level),
                world.data.npc_data.get(40002).map(|t| t.level)
            ),
            (Some(5), Some(110)),
            "the fixture's two templates have to straddle the roll"
        );
        assert!(
            wiped_at_level(&mut world, 0, 40001),
            "well below the caster's magic level, the base chance carries it"
        );
        assert!(
            !wiped_at_level(&mut world, 1, 40002),
            "far above it the same roll fails — a flat roll could not tell them apart"
        );
    }

    #[test]
    fn delete_hate_of_me_clears_only_the_casters_entry() {
        let (mut world, _rx, npc_oid) = mob_hating_the_decoy_most();
        world.force_rolls([0]);

        let skill = hate_skill(
            &world,
            358,
            "Bluff",
            SkillEffect::DeleteHateOfMe { chance: 80 },
        );
        effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);

        let aggro = world.comp::<AggroList>(npc_oid);
        assert_eq!(
            aggro.0[&3001].hate, 0.0,
            "only the caster's own hate is zeroed"
        );
        assert_eq!(aggro.0[&DECOY].hate, 900.0, "the decoy's hate is untouched");
        assert_eq!(
            world.comp::<NpcAi>(npc_oid).intention,
            NpcIntention::Active,
            "the AI still disengages wholesale, matching Java"
        );
    }
}

#[test]
fn healing_beside_a_fighting_mob_draws_its_hate_onto_the_healer() {
    use model::npc::{AggroList, NpcAi, NpcIntention};

    let (mut world, ..) = cast_test_world();
    let mut healer_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _tank_rx = ingame_caster(&mut world, 2, 3002, 60, 0);
    let mob = NPC_OID;
    add_test_npc(&mut world, mob, 20001, "Monster", 10, 80, 0, 0);
    world.comp_mut::<NpcAi>(mob).intention = NpcIntention::Attack;
    crate::game_loop::npc::minions::add_hate(&mut world, mob, 3002, 500.0);
    assert_eq!(
        world
            .objects
            .get_component::<AggroList>(&mob)
            .and_then(data::model::npc::AggroList::most_hated),
        Some(3002),
        "the mob is on the tank to begin with"
    );
    let hate_on_healer = |w: &World| -> f64 {
        w.objects
            .get_component::<AggroList>(&mob)
            .and_then(|a| a.0.get(&3001).map(|i| i.hate))
            .unwrap_or(0.0)
    };
    assert_eq!(
        hate_on_healer(&world),
        0.0,
        "the healer has drawn no hate yet"
    );

    set_target(&mut world, 1, 3001, Some(3002));
    drain(&mut healer_rx);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));
    advance_ticks(&mut world, 45);

    let after = hate_on_healer(&world);
    assert!(
        after > 0.0,
        "the mob noticed the heal and now hates the healer ({after})"
    );
}
