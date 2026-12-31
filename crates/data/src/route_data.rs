use crate::xml;
use quick_xml::events::Event;
use rustc_hash::FxHashMap;
use tracing::info;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "lowercase")]
pub enum RepeatStyle {
    #[strum(serialize = "back")]
    GoBack,
    #[strum(serialize = "cycle")]
    GoFirst,
    #[strum(serialize = "conveyor")]
    TeleportFirst,
    Random,
    None,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WalkNode {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// Seconds.
    pub delay: i32,
    pub run: bool,
    pub chat: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WalkRoute {
    pub name: String,
    pub repeat: bool,
    pub repeat_style: RepeatStyle,
    pub nodes: Vec<WalkNode>,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct RouteData {
    pub routes: Vec<WalkRoute>,
    /// npc id -> spawn point -> index into [`Self::routes`]: a route is chosen
    /// per spawn point, and a later target on the same point wins.
    by_npc: FxHashMap<i32, FxHashMap<(i32, i32, i32), usize>>,
}

impl RouteData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let path = format!("{file_path}data/Routes.xml");
        let Ok(content) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let data = Self::parse_str(&content);
        info!(
            "RouteData: Loaded {} walking routes for {} NPCs.",
            data.routes.len(),
            data.by_npc.len()
        );
        data
    }

    fn parse_str(content: &str) -> Self {
        let mut routes: Vec<WalkRoute> = Vec::new();
        let mut by_npc: FxHashMap<i32, FxHashMap<(i32, i32, i32), usize>> = FxHashMap::default();
        let mut cur: Option<WalkRoute> = None;

        for event in xml::events(content) {
            let e = match event {
                Event::Start(e) | Event::Empty(e) => e,
                Event::End(e) => {
                    if e.name().as_ref() == "route"
                        && let Some(r) = cur.take()
                    {
                        if r.nodes.is_empty() {
                            // A dropped route's targets must walk nothing, not
                            // the next route.
                            for points in by_npc.values_mut() {
                                points.retain(|_, &mut idx| idx < routes.len());
                            }
                        } else {
                            routes.push(r);
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            match e.name().as_ref() {
                "route" => {
                    let repeat = xml::attr_str_ci(&e, "repeat").as_deref() == Some("true");
                    let repeat_style = xml::attr_str_ci(&e, "repeatStyle")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(RepeatStyle::None);
                    cur = Some(WalkRoute {
                        name: xml::attr_str_ci(&e, "name").unwrap_or_default(),
                        repeat,
                        repeat_style,
                        nodes: Vec::new(),
                    });
                }
                "target" => {
                    let num = |k: &str| xml::attr_str_ci(&e, k).and_then(|v| v.parse::<i32>().ok());
                    if let (Some(id), Some(x), Some(y), Some(z)) =
                        (num("id"), num("spawnX"), num("spawnY"), num("spawnZ"))
                    {
                        // The route is pushed at `</route>`, so its index is
                        // the current length.
                        by_npc
                            .entry(id)
                            .or_default()
                            .insert((x, y, z), routes.len());
                    }
                }
                "point" => {
                    if let Some(r) = cur.as_mut() {
                        r.nodes.push(WalkNode {
                            x: attr_i(&e, "X"),
                            y: attr_i(&e, "Y"),
                            z: attr_i(&e, "Z"),
                            delay: xml::attr_str_ci(&e, "delay")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(0),
                            run: xml::attr_str_ci(&e, "run").as_deref() == Some("true"),
                            chat: xml::attr_str_ci(&e, "string").unwrap_or_default(),
                        });
                    }
                }
                _ => {}
            }
        }

        by_npc.retain(|_, points| !points.is_empty());
        Self { routes, by_npc }
    }

    #[must_use]
    pub fn route_for_spawn(
        &self,
        npc_id: i32,
        spawn_loc: (i32, i32, i32),
    ) -> Option<(usize, &WalkRoute)> {
        let idx = *self.by_npc.get(&npc_id)?.get(&spawn_loc)?;
        Some((idx, self.routes.get(idx)?))
    }

    #[must_use]
    pub fn is_targeted(&self, npc_id: i32) -> bool {
        self.by_npc.contains_key(&npc_id)
    }

    #[must_use]
    pub fn get(&self, idx: usize) -> Option<&WalkRoute> {
        self.routes.get(idx)
    }

    #[doc(hidden)]
    pub fn attach_for_test(&mut self, npc_id: i32, spawn_loc: (i32, i32, i32), route_idx: usize) {
        self.by_npc
            .entry(npc_id)
            .or_default()
            .insert(spawn_loc, route_idx);
    }

    #[must_use]
    pub fn attached_npcs(&self) -> usize {
        self.by_npc.len()
    }
}

fn attr_i(e: &quick_xml::events::BytesStart, key: &str) -> i32 {
    xml::attr_str_ci(e, key)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_chosen_by_the_spawn_point() {
        let d = RouteData::parse_str(
            r#"<routes>
                <route name="patrol" repeat="true" repeatStyle="back">
                    <target id="1" spawnX="10" spawnY="20" spawnZ="30" />
                    <target id="2" spawnX="10" spawnY="20" />
                    <point X="1" Y="2" Z="3" delay="4" run="true" string="Halt!" />
                    <point x="5" y="6" z="7" />
                </route>
                <route name="tour" repeat="false" repeatStyle="cycle">
                    <target id="1" spawnX="11" spawnY="21" spawnZ="31" />
                    <point X="8" Y="9" Z="10" />
                </route>
            </routes>"#,
        );
        assert!(d.is_targeted(1));
        assert!(!d.is_targeted(2), "its target has no z");

        let (idx, patrol) = d.route_for_spawn(1, (10, 20, 30)).expect("patrol");
        assert_eq!(
            (idx, patrol.name.as_str(), patrol.repeat),
            (0, "patrol", true)
        );
        let [first, second] = patrol.nodes.as_slice() else {
            panic!("two nodes, got {}", patrol.nodes.len());
        };
        assert_eq!((first.x, first.y, first.z, first.delay), (1, 2, 3, 4));
        assert!(first.run);
        assert_eq!(first.chat, "Halt!");
        assert_eq!((second.x, second.y, second.z, second.delay), (5, 6, 7, 0));
        assert!(!second.run && second.chat.is_empty());

        let (_, tour) = d.route_for_spawn(1, (11, 21, 31)).expect("tour");
        assert_eq!(tour.name, "tour");
        assert!(!tour.repeat);
        assert!(d.route_for_spawn(1, (0, 0, 0)).is_none());
    }

    #[test]
    fn repeat_styles_follow_javas_names() {
        for (name, style) in [
            ("back", RepeatStyle::GoBack),
            ("cycle", RepeatStyle::GoFirst),
            ("conveyor", RepeatStyle::TeleportFirst),
            ("random", RepeatStyle::Random),
            ("none", RepeatStyle::None),
        ] {
            let d = RouteData::parse_str(&format!(
                r#"<route name="r" repeatStyle="{name}"><point X="1" Y="1" Z="1" /></route>"#
            ));
            assert_eq!(d.routes[0].repeat_style, style, "{name}");
        }
    }

    #[test]
    fn the_target_of_an_empty_route_walks_nothing() {
        let d = RouteData::parse_str(
            r#"<routes>
                <route name="empty" repeatStyle="none">
                    <target id="1" spawnX="10" spawnY="20" spawnZ="30" />
                </route>
                <route name="tour" repeatStyle="none">
                    <target id="2" spawnX="10" spawnY="20" spawnZ="30" />
                    <point X="1" Y="1" Z="1" />
                </route>
            </routes>"#,
        );
        assert_eq!(d.routes.len(), 1);
        assert!(d.route_for_spawn(2, (10, 20, 30)).is_some());
        assert!(d.route_for_spawn(1, (10, 20, 30)).is_none());
    }
}
