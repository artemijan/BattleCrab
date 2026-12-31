#[derive(Debug, Clone)]
pub struct GrandBoss {
    pub boss_id: i32,
    pub loc_x: i32,
    pub loc_y: i32,
    pub loc_z: i32,
    pub heading: i32,
    pub respawn_time: i64,
    pub current_hp: f64,
    pub current_mp: f64,
    /// Antharas, Valakas, Baium: 0 alive, 1 waiting, 2 in fight, 3 dead. Queen
    /// Ant, Orfen, Core: 0 alive, 1 dead.
    pub status: i32,
}
