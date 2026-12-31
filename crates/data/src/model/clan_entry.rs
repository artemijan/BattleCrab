#[derive(Debug, Clone)]
pub struct PledgeWaitingInfo {
    pub player_id: i32,
    pub level: i32,
    pub karma: i32,
    pub class_id: i32,
    pub name: String,
}

/// `application_type`: 0 = the leader must approve, 1 = open (instant join).
/// `recruit_type` is always 0 (main clan).
#[derive(Debug, Clone)]
pub struct PledgeRecruitInfo {
    pub clan_id: i32,
    pub karma: i32,
    pub information: String,
    pub detailed_information: String,
    pub application_type: i32,
    pub recruit_type: i32,
}

#[derive(Debug, Clone)]
pub struct PledgeApplicantInfo {
    pub player_id: i32,
    pub name: String,
    pub level: i32,
    /// 0 until the applicant logs out after applying, then the class last seen.
    pub class_id: i32,
    pub karma: i32,
    pub clan_id: i32,
    pub message: String,
}

pub const APPLICATION_TYPE_OPEN: i32 = 1;

pub const LOCK_TIME_TICKS: u64 = 5 * 60 * 10;
