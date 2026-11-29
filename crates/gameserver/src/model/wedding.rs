//! The wedding mod's state (Java `Couple` and the `Player` wedding fields);
//! the behavior is in `game_loop::character::wedding`.

/// Java `Couple`: one `mods_wedding` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Couple {
    pub id: i32,
    pub player1_id: i32,
    pub player2_id: i32,
    /// `_maried`, read back with `Boolean.parseBoolean` (see the module's
    /// quirks).
    pub married: bool,
    pub affianced_date: i64,
    pub wedding_date: i64,
}

/// The `Player` wedding fields: `_married`, `_partnerId`, `_coupleId`,
/// `_engagerequest`/`_engageid`, `_marryrequest`, `_marryaccepted`, and the
/// pending `PlayerAction.USER_ENGAGE` dialog.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WeddingState {
    pub married: bool,
    pub partner_id: i32,
    pub couple_id: i32,
    pub engage_request: bool,
    pub engage_id: i32,
    pub marry_request: bool,
    pub marry_accepted: bool,
    pub engage_dialog: bool,
    /// The `.gotolove` teleport armed last (`EscapeFinalizer` holds the
    /// `Player`, so a relog drops it).
    pub teleport_token: u64,
}
