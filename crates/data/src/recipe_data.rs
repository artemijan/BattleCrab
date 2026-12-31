use crate::xml::XmlTable;
use commons::number::ToNumber;
use rustc_hash::FxHashMap;

use crate::xml;
use crate::xml::{attr_f64, attr_i32, attr_i64, attr_str};
use quick_xml::events::Event;
use tracing::warn;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RecipeProduct {
    pub item_id: i32,
    pub count: i64,
    pub chance: f64,
}

/// `id` is the recipe list id used in the book and packets; `recipe_item_id` is
/// the item that teaches it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RecipeHolder {
    pub id: i32,
    /// The create-item skill level needed to use the recipe.
    pub level: i32,
    pub recipe_item_id: i32,
    pub name: String,
    pub success_rate: f64,
    pub is_common_recipe: bool,
    pub max_offering_bonus: f64,
    /// 0 means the recipe takes no offering.
    pub max_offering: i64,
    pub materials: Vec<(i32, i64)>,
    pub product_group: Vec<RecipeProduct>,
    pub npc_fee: Vec<(i32, i64)>,
    pub stat_use: Vec<(String, f64)>,
}

impl RecipeHolder {
    #[must_use]
    pub fn is_dwarven(&self) -> bool {
        !self.is_common_recipe
    }

    #[must_use]
    pub fn stat_use(&self, stat: &str) -> f64 {
        self.stat_use
            .iter()
            .find(|(name, _)| name == stat)
            .map_or(0.0, |&(_, v)| v)
    }

    /// `roll` is in 0..100; `None` when the chances add up to no more than it.
    #[must_use]
    pub fn random_product(&self, roll: f64) -> Option<RecipeProduct> {
        let mut random = roll;
        for product in &self.product_group {
            if product.chance > random {
                return Some(*product);
            }
            random -= product.chance;
        }
        None
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct RecipeData {
    recipes: FxHashMap<i32, RecipeHolder>,
    by_item: FxHashMap<i32, i32>,
}

impl XmlTable for RecipeData {
    const FILE: &'static str = "data/Recipes.xml";
    const NAME: &'static str = "RecipeData";
    const ENTRIES: &'static str = "recipes";

    fn parse(&mut self, content: &str) {
        #[derive(Clone, Copy)]
        enum List {
            Materials,
            Product,
            NpcFee,
        }
        let mut cur: Option<RecipeHolder> = None;
        let mut list: Option<List> = None;
        let mut first_seen: Vec<i32> = Vec::new();
        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                    "recipe" => {
                        let (Some(id), Some(level), Some(recipe_item_id), Some(success_rate)) = (
                            attr_i32(&e, "id"),
                            attr_i32(&e, "level"),
                            attr_i32(&e, "itemId"),
                            attr_f64(&e, "successRate"),
                        ) else {
                            warn!("RecipeData: recipe missing a required attribute, skipping");
                            cur = None;
                            continue;
                        };
                        cur = Some(RecipeHolder {
                            id,
                            level,
                            recipe_item_id,
                            name: attr_str(&e, "name").unwrap_or_default(),
                            success_rate,
                            is_common_recipe: attr_str(&e, "isCommonRecipe").as_deref()
                                == Some("true"),
                            max_offering_bonus: attr_f64(&e, "maxOfferingBonus")
                                .unwrap_or((100.0 - success_rate).max(0.0)),
                            max_offering: attr_i64(&e, "maxOffering").unwrap_or(0),
                            materials: Vec::new(),
                            product_group: Vec::new(),
                            npc_fee: Vec::new(),
                            stat_use: Vec::new(),
                        });
                    }
                    "materials" => list = Some(List::Materials),
                    "product" => list = Some(List::Product),
                    "npcFee" => list = Some(List::NpcFee),
                    "item" => {
                        let (Some(r), Some(which), Some(item_id), Some(count)) = (
                            cur.as_mut(),
                            list,
                            attr_i32(&e, "id"),
                            attr_i64(&e, "count"),
                        ) else {
                            continue;
                        };
                        match which {
                            List::Materials => r.materials.push((item_id, count)),
                            List::NpcFee => r.npc_fee.push((item_id, count)),
                            List::Product => r.product_group.push(RecipeProduct {
                                item_id,
                                count,
                                chance: attr_f64(&e, "chance").unwrap_or(100.0),
                            }),
                        }
                    }
                    "stat" => {
                        if let (Some(r), Some(name), Some(val)) =
                            (cur.as_mut(), attr_str(&e, "name"), attr_f64(&e, "val"))
                        {
                            r.stat_use.retain(|(n, _)| *n != name);
                            r.stat_use.push((name, val));
                        }
                    }
                    _ => {}
                },
                Event::End(e) => match e.name().as_ref() {
                    "materials" | "product" | "npcFee" => list = None,
                    "recipe" => {
                        if let Some(r) = cur.take() {
                            if !self.recipes.contains_key(&r.id) {
                                first_seen.push(r.id);
                            }
                            self.recipes.insert(r.id, r);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        self.index_by_item(&first_seen);
    }

    fn entries(&self) -> usize {
        self.recipes.len()
    }
}

impl RecipeData {
    #[must_use]
    pub fn load_from(root: &str) -> Self {
        Self::read(root)
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, recipe: RecipeHolder) {
        self.by_item.insert(recipe.recipe_item_id, recipe.id);
        self.recipes.insert(recipe.id, recipe);
    }

    #[must_use]
    pub fn get(&self, list_id: i32) -> Option<&RecipeHolder> {
        self.recipes.get(&list_id)
    }

    #[must_use]
    pub fn by_recipe_item_id(&self, item_id: i32) -> Option<&RecipeHolder> {
        let id = self.by_item.get(&item_id)?;
        self.recipes.get(id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.recipes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.recipes.is_empty()
    }

    /// An item taught by two recipes resolves to the first by hash bucket (`id
    /// & (capacity - 1)`), then by first insertion: item 5008 must give recipe
    /// 138.
    fn index_by_item(&mut self, first_seen: &[i32]) {
        let mut capacity: i64 = 16;
        while self.recipes.len().to_i64() > capacity * 3 / 4 {
            capacity *= 2;
        }
        let mut order: Vec<(i64, usize, i32)> = first_seen
            .iter()
            .enumerate()
            .map(|(at, &id)| (i64::from(id) & (capacity - 1), at, id))
            .collect();
        order.sort_unstable();
        self.by_item.clear();
        for (_, _, id) in order {
            if let Some(r) = self.recipes.get(&id) {
                self.by_item.entry(r.recipe_item_id).or_insert(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipes(xml: &str) -> RecipeData {
        xml::parsed(RecipeData::parse, xml)
    }

    #[test]
    fn a_recipe_reads_its_lists_and_defaults() {
        let data = recipes(
            r#"<list>
                <recipe id="1" level="9" itemId="901" successRate="10"></recipe>
                <recipe id="1" level="2" itemId="900" name="mk_arrow" successRate="70">
                    <materials><item id="10" count="4" /><item id="11" count="2" /></materials>
                    <product><item id="12" count="500" /><item id="13" count="1" chance="5" /></product>
                    <npcFee><item id="57" count="200" /></npcFee>
                    <statUse><stat name="CUR_MP" val="30" /><stat name="CUR_MP" val="40" /></statUse>
                </recipe>
                <recipe id="2" level="1" itemId="902">
                    <materials><item id="99" count="1" /></materials>
                </recipe>
                <recipe id="3" level="1" itemId="903" successRate="70" isCommonRecipe="true"
                        maxOfferingBonus="5" maxOffering="1000">
                </recipe>
            </list>"#,
        );
        assert_eq!(data.len(), 2);

        let r = data.get(1).expect("recipe 1");
        assert_eq!(
            (r.level, r.recipe_item_id, r.name.as_str()),
            (2, 900, "mk_arrow")
        );
        assert!(r.is_dwarven());
        assert_eq!(r.max_offering_bonus, 30.0, "100 - successRate");
        assert_eq!(r.max_offering, 0);
        assert_eq!(r.materials, [(10, 4), (11, 2)]);
        let product = |item_id, count, chance| RecipeProduct {
            item_id,
            count,
            chance,
        };
        assert_eq!(
            r.product_group,
            [product(12, 500, 100.0), product(13, 1, 5.0)]
        );
        assert_eq!(r.npc_fee, [(57, 200)]);
        assert_eq!(r.stat_use("CUR_MP"), 40.0, "the last row wins");
        assert_eq!(r.stat_use("CUR_HP"), 0.0);

        let common = data.get(3).expect("recipe 3");
        assert!(!common.is_dwarven());
        assert_eq!(
            (common.max_offering_bonus, common.max_offering),
            (5.0, 1000)
        );

        assert_eq!(data.by_recipe_item_id(900).map(|r| r.id), Some(1));
        assert!(
            data.by_recipe_item_id(901).is_none(),
            "taught by the replaced recipe"
        );
    }

    /// 17 wins over 2 because it falls in an earlier hash bucket.
    #[test]
    fn an_item_teaching_two_recipes_gives_the_first_bucket() {
        let data = recipes(
            r#"<list>
                <recipe id="2" level="1" itemId="900" successRate="100"></recipe>
                <recipe id="17" level="1" itemId="900" successRate="100"></recipe>
            </list>"#,
        );
        assert_eq!(data.by_recipe_item_id(900).map(|r| r.id), Some(17));
    }

    #[test]
    fn random_product_walks_the_group_by_chance() {
        let p = |item_id, chance| RecipeProduct {
            item_id,
            count: 1,
            chance,
        };
        let r = RecipeHolder {
            id: 1,
            level: 1,
            recipe_item_id: 1,
            name: String::new(),
            success_rate: 100.0,
            is_common_recipe: false,
            max_offering_bonus: 0.0,
            max_offering: 0,
            materials: Vec::new(),
            product_group: vec![p(10, 60.0), p(11, 30.0)],
            npc_fee: Vec::new(),
            stat_use: Vec::new(),
        };
        assert_eq!(r.random_product(0.0).map(|p| p.item_id), Some(10));
        assert_eq!(r.random_product(59.0).map(|p| p.item_id), Some(10));
        assert_eq!(r.random_product(60.0).map(|p| p.item_id), Some(11));
        assert_eq!(r.random_product(95.0), None, "the group sums to 90");
    }
}
