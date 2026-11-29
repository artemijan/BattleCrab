use gameserver::config::CharacterConfig;
use gameserver::data::GameData;
use gameserver::model::Player;
use gameserver::model::PlayerView;
use gameserver::model::components::space::{Collision, Position};
use gameserver::model::components::stats::{
    BaseStats, CombatStats, PlayerVitals, Speeds, StatModifiers, Vitals,
};
use gameserver::network::user_info::user_info;

#[tokio::test]
async fn user_info_test() {
    // Assuming you have your imports and a mock user object:
    // let user = User { id: "some_account_name".to_string() };
    // let object_id = 268_476_204;

    let player = Player {
        object_id: 268_476_204,
        name: "Adelante".to_string(),
        account: "Adelante".to_string(), // Maps to m.user_id
        title: "".to_string(),

        access_level: 0,
        name_color: gameserver::model::DEFAULT_NAME_COLOR,
        title_color: gameserver::model::DEFAULT_TITLE_COLOR,

        hero_aura: false,

        is_noble: false,

        class_index: 0,

        subclasses: Vec::new(),
        skills_by_index: Default::default(),
        team: 0,
        on_event: false,
        registered_on_event: false,
        clan_og: None,
        on_solo_event: false,
        hennas_by_index: Default::default(),
        shortcuts_by_index: Default::default(),

        base_level: 1,

        base_exp: 0,

        base_sp: 0,
        is_hero: false,
        true_hero: false,
        tele_mode: Default::default(),
        blink_active: false,
        falling_until_tick: 0,
        level: 1,
        class_id: 10,
        base_class_id: 10, // Defaulting to class_id
        race: 0,           // Maps to m.race_id
        is_female: true,

        exp: 0,
        sp: 0,
        reputation: 0,
        pk_kills: 0,
        pvp_kills: 0,
        total_kills: 0,
        total_deaths: 0,
        raidboss_points: 0,
        cursed_weapon_equipped_id: 0,
        combat_flag_equipped: false,
        // In the world, so the SLOTS counts come off the (empty) stats.
        entered_world: true,
        charges: 0,
        charges_seq: 0,
        light_souls: 0,
        shadow_souls: 0,
        souls_seq: 0,
        vitality_points: 0,
        pccafe_points: 0,
        faction: 0,
        pc_cafe_seq: 0,
        online_time_seq: 0,
        uptime: 0,
        prime_points: 0,
        fame: 0,
        // The golden packet below was captured with recom-left/have = 0.
        rec_have: 0,
        rec_left: 0,
        reco_two_hours_given: false,
        reco_give_seq: 0,

        // Extracted from your m.variables JSON string / sample fields
        clan_id: 0,
        clan_privs: 0,
        clan_leader: false,
        pledge_class: 0,
        clan_create_expiry_time: 0,
        clan_join_expiry_time: 0,
        create_date: String::new(),
        power_grade: 0,
        ally_id: 0,
        siege_state: 0,
        siege_side: 0,
        pledge_type: 0,
        lvl_joined_academy: 0,
        apprentice: 0,
        sponsor: 0,
        clan_crest_id: 0,
        clan_crest_large_id: 0,
        ally_crest_id: 0,
        face: 1,       // m.face / visualFaceId
        hair_style: 3, // visualHairStyleId
        hair_color: 2, // visualHairColorId

        cast_seq: 0,
        pending_revive: false,
        teleporting: false,
        jailed: false,
        sitting: false,
        selling_buffs: false,
        sell_buff_list: Vec::new(),
        last_petition_gm_name: None,
        snoop_listeners: Vec::new(),
        message_refusal: false,
        silence_mode_excluded: Vec::new(),
        whisperers: Vec::new(),
        offline_trade_dialog: false,
        offline_play_dialog: false,
        lang: None,
        offline_play: None,
        snooped: Vec::new(),
        gm_hidden: false,
        quest_zone_id: 0,
        charged_shots: 0,
        auto_shots: Vec::new(),
        mount_type: 0,
        mount_npc_id: 0,
        mount_level: 0,
        mount_feed: 0,
        mount_collar_object_id: 0,
        char_info_pending: false,
        einhasad_overseeing_level: 0,
        trade_refusal: false,
        transform_id: 0,
        transform_display_id: 0,
        agathion_id: 0,
        store_type: 0,
        spawn_protect_end_tick: 0,
        lost_exp_on_death: 0,
        revive_request: None,
        summon_request: None,
        pending_pet_collar: None,
        pending_mercenary_ticket: None,
    };
    let position = Position {
        x: -90939,
        y: 248_138,
        z: -3563,
        heading: 0,
    };
    let vitals = Vitals {
        max_hp: 98,
        cur_hp: 98.0,
        max_mp: 59,
        cur_mp: 59.0,
        dead: false,
    };
    let pvitals = PlayerVitals {
        max_cp: 49,
        cur_cp: 49.0,
    };
    let base = BaseStats::composed([22, 21, 27, 41, 20, 39]);
    let speeds = Speeds {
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
    let collision = Collision {
        radius: 0.0,
        height: 0.0,
    };
    let combat = CombatStats {
        accuracy: 31,
        magic_accuracy: 31,
        ..Default::default()
    };
    let inventory = gameserver::model::inventory::Inventory::default();
    let mods = StatModifiers::default();
    let skills = gameserver::model::components::skills::SkillBook::default();
    let view = PlayerView {
        p: &player,
        pos: &position,
        vitals: &vitals,
        pvitals: &pvitals,
        base: &base,
        speeds: &speeds,
        collision: &collision,
        combat: &combat,
        inventory: &inventory,
        pvp_flag: 0,
        in_matching_room: false,
        mods: &mods,
        skills: &skills,
        cursed_weapon_level: 0,
        in_water: false,
        variables: None,
        afk_animation: 0,
        invisible_gm: false,
        spirits: None,
        rank_crown: 0,
        vehicle: None,
        mercenary_name: None,
    };
    let gd = GameData::load_from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../dist/game/"));
    let cfg = CharacterConfig::default();
    // clan_id 0 + empty inventory → relation 0 and weapon-enchant 0, so the
    // golden bytes below are unchanged by the ENCHANTLEVEL/RELATION fills.
    let packet = user_info(&view, &gd, &cfg, 0);
    // `isGM() && isInvisible()`: the title is shown as `[Invisible]`, and the
    // block sizes follow it.
    let hidden = user_info(
        &PlayerView {
            invisible_gm: true,
            ..view
        },
        &gd,
        &cfg,
        0,
    );
    let marker: Vec<u8> = "[Invisible]"
        .encode_utf16()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    assert!(hidden.windows(marker.len()).any(|w| w == marker));
    assert!(!packet.windows(marker.len()).any(|w| w == marker));
    assert_eq!(hidden.len(), packet.len() + marker.len());
    // The expected bytes follow Essence `UserInfo.writeImpl` block by block,
    // filled with this character's values.
    let t = gd.player_templates.get(10).expect("Human Mystic template");
    let mut e = Expected::default();
    e.u8(0x32).i32(268_476_204).i32(548).i16(30);
    e.bytes(&[0xFF, 0xFF, 0xFF, 0xFC]);
    e.i32(0); // RELATION
    e.i16(23 + 16).sized("Adelante").u8(0).u8(0).u8(1); // BASIC_INFO
    e.i32(10).i32(10).i32(1).i32(10);
    e.i16(18); // BASE_STATS
    for stat in [22, 21, 27, 41, 20, 39, 0, 0] {
        e.i16(stat);
    }
    e.i16(14).i32(98).i32(59).i32(49); // MAX_HPCPMP
    e.i16(39)
        .i32(98)
        .i32(59)
        .i32(49)
        .i64(0)
        .i64(0)
        .f64(0.0)
        .u8(0); // CURRENT_HPMPCP_EXP_SP
    e.i16(7).bytes(&[0; 5]); // ENCHANTLEVEL
    e.i16(19).i32(3).i32(2).i32(1).u8(1).i32(3); // APPAREANCE: hair colour + 1
    e.i16(6).bytes(&[0; 4]); // STATUS
    e.i16(76).i16(40).i64(0).i32(0).i32(0).i32(0).i32(31).i32(0); // STATS
    e.i64(0).i32(0).i32(0).i32(0).i32(0).i32(31).i32(0);
    e.i32(0).i32(0).i32(0);
    e.i16(14).bytes(&[0; 12]); // ELEMENTALS
    e.i16(18).i32(-90939).i32(248_138).i32(-3563).i32(0); // POSITION
    e.i16(18).bytes(&[0; 16]); // SPEED
    e.i16(18).f64(1.0).f64(0.0); // MULTIPLIER
    e.i16(18).f64(0.0).f64(0.0); // COL_RADIUS_HEIGHT
    e.i16(5).u8(0).i16(0); // ATK_ELEMENTAL
    e.i16(32)
        .sized("")
        .i16(0)
        .bytes(&[0; 16])
        .u8(0)
        .i32(0)
        .i32(0)
        .u8(0); // CLAN
    e.i16(34).u8(0).i32(0).u8(0).u8(0).u8(0).i32(0).i32(0); // SOCIAL
    e.i16(0).i16(0).i32(0).i32(0).i32(0);
    e.i16(19).i32(0).u8(0).i32(0).i32(0).u8(0).i16(0).u8(0); // VITA_FAME
    e.i16(16).bytes(&[0; 3]).i32(0).bytes(&[0; 3]).i32(0); // SLOTS
    e.i16(4).u8(0).u8(1); // MOVEMENTS
    e.i16(10).i32(0xFF_FFFF).i32(0xEC_F9A2); // COLOR
    e.i16(17).i16(0).i32(80).u8(0).i32(0).i32(0); // INVENTORY_LIMIT
    e.i16(9).i32(0).i16(0).u8(0); // TRUE_HERO
    e.i16(34).bytes(&[0; 32]); // ATT_SPIRITS
    e.i16(6).i32(0); // RANKING
    e.i16(28).bytes(&[0; 26]); // STAT_POINTS
    e.i16(18); // STAT_ABILITIES
    let template_base = [
        t.base_str, t.base_dex, t.base_con, t.base_int, t.base_wit, t.base_men,
    ];
    for (stat, base) in [22, 21, 27, 41, 20, 39].into_iter().zip(template_base) {
        e.i16(stat - base);
    }
    e.i16(0).i16(0);
    e.i16(0).i16(0); // ELIXIR_USED, no length
    e.u8(1); // VANGUARD_MOUNT, no length: a root class
    assert_eq!(packet.len(), e.0.len(), "length");
    assert_eq!(e.0, packet);
}

/// A little-endian byte builder for the expected packet.
#[derive(Default)]
struct Expected(Vec<u8>);

impl Expected {
    fn bytes(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend_from_slice(b);
        self
    }
    fn u8(&mut self, v: u8) -> &mut Self {
        self.bytes(&[v])
    }
    fn i16(&mut self, v: i32) -> &mut Self {
        self.bytes(&(v as i16).to_le_bytes())
    }
    fn i32(&mut self, v: i32) -> &mut Self {
        self.bytes(&v.to_le_bytes())
    }
    fn i64(&mut self, v: i64) -> &mut Self {
        self.bytes(&v.to_le_bytes())
    }
    fn f64(&mut self, v: f64) -> &mut Self {
        self.bytes(&v.to_le_bytes())
    }
    fn sized(&mut self, text: &str) -> &mut Self {
        let units: Vec<u16> = text.encode_utf16().collect();
        self.i16(units.len() as i32);
        for unit in units {
            self.bytes(&unit.to_le_bytes());
        }
        self
    }
}
