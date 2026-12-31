use super::super::value_at;
use super::effect::Cx;
use super::semicolon_list;
use crate::model::skill;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx {
        xml_name,
        params,
        level,
        ..
    } = cx;

    Some(match xml_name.as_str() {
        "DispelBySlotMyself" => value_at(params, "dispel", level).map_or_default(|d| {
            vec![skill::effects::SkillEffect::DispelBySlotMyself {
                dispel: d
                    .split(';')
                    .map(|t| t.trim().to_string())
                    .filter(|t| !t.is_empty())
                    .collect(),
            }]
        }),
        "DispelBySlotProbability" => {
            let dispel = semicolon_list(params, "dispel", level);
            if dispel.is_empty() {
                return Some(Vec::new());
            }
            let rate = cx.int_param("rate", 100);
            vec![skill::effects::SkillEffect::DispelBySlotProbability { dispel, rate }]
        }
        "DispelBySlot" => match value_at(params, "dispel", level) {
            Some(spec) if !spec.is_empty() => {
                let dispel = spec
                    .split(';')
                    .filter_map(|pair| {
                        let mut it = pair.split(',');
                        let ty = it.next()?.trim().to_string();
                        let lvl = it.next()?.trim().parse::<i32>().ok()?;
                        Some((ty, lvl))
                    })
                    .collect::<Vec<_>>();

                if dispel.is_empty() {
                    Vec::new()
                } else {
                    vec![skill::effects::SkillEffect::DispelBySlot { dispel }]
                }
            }
            _ => Vec::new(),
        },
        "DispelByCategory" | "StealAbnormal" => {
            let slot = cx
                .parsed("slot")
                .unwrap_or(skill::effects::DispelSlot::Buff);
            let rate = cx.int_param("rate", 0);
            let max = cx.int_param("max", 0);
            vec![if xml_name == "StealAbnormal" {
                skill::effects::SkillEffect::StealAbnormal { slot, rate, max }
            } else {
                skill::effects::SkillEffect::DispelByCategory { slot, rate, max }
            }]
        }
        "DispelAll" => vec![skill::effects::SkillEffect::DispelAll],
        "AbnormalTimeChange" => {
            let debuff = match value_at(params, "mode", level).unwrap_or("DEBUFF") {
                "DIFF" => false,
                "DEBUFF" => true,
                _ => return Some(Vec::new()),
            };
            vec![skill::effects::SkillEffect::AbnormalTimeChange {
                slots: value_at(params, "slot", level)
                    .unwrap_or("")
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect(),
                time: cx.int_param("time", -1),
                debuff,
            }]
        }
        _ => return None,
    })
}
