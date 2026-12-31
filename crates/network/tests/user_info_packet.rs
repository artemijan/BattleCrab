use data::GameData;
use data::config::CharacterConfig;
use data::enums::UserInfoType as T;
use data::model::Player;
use data::model::char_data::CharData;
use data::model::components::space::{Collision, Position};
use data::model::components::stats::{BaseStats, CombatStats, PlayerVitals, Speeds, Vitals};
use network::user_info::user_info;

/// The Interlude Java dump of a level 1 Human Mystic with Salvation's wire
/// changes applied: the mask-bit count is 24, an absent attack element writes
/// NONE, the SLOTS block is 11 bytes and `BASE_STATS` carries LUC and CHA.
/// Compared block by block, so a failure names the block.
#[test]
fn user_info_test() {
    let gd = GameData::for_test();
    let mut bundle = Player::from_char(
        &gd,
        &CharData {
            object_id: 268_476_204,
            name: "Adelante".into(),
            level: 1,
            class_id: 10,
            base_class_id: 10,
            sex: 1,
            face: 1,
            hair_style: 3,
            hair_color: 2,
            title_color: data::model::DEFAULT_TITLE_COLOR,
            ..Default::default()
        },
    );
    // In the world, so the SLOTS counts come off the (empty) stats.
    bundle.player.entered_world = true;
    bundle.position = Position {
        x: -90939,
        y: 248_138,
        z: -3563,
        heading: 0,
    };
    bundle.vitals = Vitals {
        max_hp: 98,
        cur_hp: 98.0,
        max_mp: 59,
        cur_mp: 59.0,
        dead: false,
    };
    bundle.player_vitals = PlayerVitals {
        max_cp: 49,
        cur_cp: 49.0,
    };
    bundle.base_stats = BaseStats::composed([22, 21, 27, 41, 20, 39, 34, 41]);
    bundle.speeds = Speeds {
        run_spd: 0.0,
        walk_spd: 0.0,
        swim_run_spd: 0.0,
        swim_walk_spd: 0.0,
        move_multiplier: 1.0,
        base_run_spd: 0.0,
        base_walk_spd: 0.0,
        base_swim_run_spd: 0.0,
        base_swim_walk_spd: 0.0,
        running: true,
        swimming: false,
        swamp_multiplier: 1.0,
    };
    bundle.collision = Collision {
        radius: 0.0,
        height: 0.0,
    };
    bundle.combat = CombatStats {
        accuracy: 31,
        magic_accuracy: 31,
        ..Default::default()
    };

    // Opcode, object id, init size, mask-bit count, mask.
    let header: [u8; 14] = [50, 44, 159, 0, 16, 137, 1, 0, 0, 24, 0, 255, 255, 254];
    #[rustfmt::skip]
    let blocks: Vec<(T, Vec<u8>)> = vec![
        (T::Relation, vec![0, 0, 0, 0]),
        (T::BasicInfo, vec![32, 0, 8, 0, 65, 0, 100, 0, 101, 0, 108, 0, 97, 0, 110, 0, 116, 0, 101, 0, 0, 0, 1, 10, 0, 0, 0, 10, 0, 0, 0, 1]),
        // LUC 34 and CHA 41, the Human Mystic template's
        (T::BaseStats, vec![18, 0, 22, 0, 21, 0, 27, 0, 41, 0, 20, 0, 39, 0, 34, 0, 41, 0]),
        (T::MaxHpCpMp, vec![14, 0, 98, 0, 0, 0, 59, 0, 0, 0, 49, 0, 0, 0]),
        (T::CurrentHpMpCpExpSp, vec![38, 0, 98, 0, 0, 0, 59, 0, 0, 0, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        (T::EnchantLevel, vec![4, 0, 0, 0]),
        (T::Appearance, vec![15, 0, 3, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 1]),
        (T::Status, vec![6, 0, 0, 0, 0, 0]),
        (T::Stats, vec![56, 0, 40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 31, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 31, 0, 0, 0, 0, 0, 0, 0]),
        (T::Elementals, vec![14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        (T::Position, vec![18, 0, 197, 156, 254, 255, 74, 201, 3, 0, 21, 242, 255, 255, 0, 0, 0, 0]),
        (T::Speed, vec![18, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        (T::Multiplier, vec![18, 0, 0, 0, 0, 0, 0, 0, 240, 63, 0, 0, 0, 0, 0, 0, 0, 0]),
        (T::ColRadiusHeight, vec![18, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        // no attack element: NONE (-2)
        (T::AtkElemental, vec![5, 0, 254, 0, 0]),
        (T::Clan, vec![32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        (T::Social, vec![22, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        (T::VitaFame, vec![15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        // 11 bytes, though the init size counts 9
        (T::Slots, vec![11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        (T::Movements, vec![4, 0, 0, 1]),
        (T::Color, vec![10, 0, 255, 255, 255, 0, 119, 255, 255, 0]),
        (T::InventoryLimit, vec![9, 0, 0, 0, 0, 0, 80, 0, 0]),
        (T::TrueHero, vec![9, 0, 0, 0, 0, 0, 0, 0, 0]),
    ];

    // Clan id 0 and an empty inventory: relation 0 and weapon enchant 0.
    let packet = user_info(&bundle.view(), &gd, &CharacterConfig::default(), 0);
    let (got, mut rest) = packet.split_at(header.len());
    assert_eq!(got, header, "header");
    assert_eq!(blocks.len(), T::VALUES.len(), "a full update");
    for (block, want) in &blocks {
        let (got, tail) = rest.split_at(want.len().min(rest.len()));
        assert_eq!(got, want, "{block:?}");
        rest = tail;
    }
    assert!(rest.is_empty(), "after the last block: {rest:?}");
}
