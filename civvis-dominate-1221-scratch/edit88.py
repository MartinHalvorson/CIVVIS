import re
def sub(path, pairs):
    t=open(path).read()
    for a,b,*n in pairs:
        n=n[0] if n else 1
        assert t.count(a)==n, (path, t.count(a), a[:90])
        t=t.replace(a,b)
    open(path,'w').write(t)
sub('src/rules.rs',[('''    pub charges: usize,
    #[serde(default)]
    pub effects: BTreeMap<String, f64>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GovernorPromotionSpec {''','''    pub charges: usize,
    #[serde(default)]
    pub effects: BTreeMap<String, f64>,
    #[serde(default)]
    pub gifts: Option<Box<GreatPersonGifts>>,
}

/// What a Great Person hands over that an amount alone cannot name.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GreatPersonGifts {
    /// `ActionRequiresCompletedDistrictType`, when it is not the City Center.
    pub district: Option<Name>,
    /// A unit, in the owner's own version of it.
    pub unit: Option<Name>,
    /// The newest unit of a promotion class the owner can train.
    pub unit_class: Option<String>,
    /// Whether that unit has its first promotion earned.
    pub unit_promoted: bool,
    /// Building families one city gets, where it lacks them.
    pub buildings: Vec<Name>,
    /// Technologies whose Eureka is earned.
    pub eurekas: Vec<Name>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GovernorPromotionSpec {''')])
sub('src/validate.rs',[('''        if spec.charges == 0 && spec.effects.is_empty() {
            check.warn(&subject, "has no charges and no effects");
        }
''','''        if spec.charges == 0 && spec.effects.is_empty() {
            check.warn(&subject, "has no charges and no effects");
        }
        if let Some(gifts) = &spec.gifts {
            let rules = check.rules;
            for (named, known) in [
                (&gifts.district, gifts.district.is_none_or(|n| rules.districts.contains_key(n))),
                (&gifts.unit, gifts.unit.is_none_or(|n| rules.units.contains_key(n))),
            ] {
                if let Some(name) = named.filter(|_| !known) {
                    check.error(&subject, format!("gives {name:?}, which no rule defines"));
                }
            }
            for &building in &gifts.buildings {
                if !rules.buildings.contains_key(building) {
                    check.error(&subject, format!("gives an unknown building {building:?}"));
                }
            }
            for &tech in &gifts.eurekas {
                if !rules.techs.contains_key(tech) {
                    check.error(&subject, format!("gives an unknown Eureka {tech:?}"));
                }
            }
        }
''')])
flags=[('WONDER_PROD',0),('CAMPUS_TOURISM',1),('IZ_TOURISM',2),('TRADE_CITY',3),('LAND_PROMO',4),('LAND_FORMATION',5),('NAVAL_FORMATION',6),('SPACEPORT',7)]
p=[('const GP_REQ_%s: u8 = 1 << %d;'%f,'const GP_REQ_%s: u16 = 1 << %d;'%f) for f in flags]
p[-1]=(p[-1][0],p[-1][1]+'\nconst GP_REQ_NAVAL_PROMO: u16 = 1 << 8;\nconst GP_REQ_SPACE_PROJECT: u16 = 1 << 9;')
p+=[('''struct GpActivationReqs {
    flags: u8,''','''struct GpActivationReqs {
    flags: u16,'''),
('''                (19, b'l') if s == "land_unit_formation" => {''','''                (26, b'n') if s == "naval_unit_promotion_level" => reqs.flags |= GP_REQ_NAVAL_PROMO,
                (21, b's') if s == "space_race_production" => reqs.flags |= GP_REQ_SPACE_PROJECT,
                (19, b'l') if s == "land_unit_formation" => {'''),
('''use super::*;

#[cfg(test)]
mod space_race;
''','''use super::*;

mod gifts;
#[cfg(test)]
mod space_race;
'''),
('''    NeedsPromotableLandUnit,
    NeedsLandFormationUnit,''','''    NeedsPromotableLandUnit,
    NeedsPromotableSeaUnit,
    NeedsSpaceRaceProject,
    NeedsDistrict(Name),
    NeedsLandFormationUnit,'''),
('''            Self::NeedsLandFormationUnit => {''','''            Self::NeedsPromotableSeaUnit => {
                "this Great Admiral requires a promotable military sea unit".into()
            }
            Self::NeedsSpaceRaceProject => {
                "this Great Person requires a Space Race project under construction".into()
            }
            Self::NeedsDistrict(district) => format!(
                "this Great Person requires an active {}",
                pretty(district.as_str())
            ),
            Self::NeedsLandFormationUnit => {'''),
('const LASTING_EFFECTS: [(&str, &str); 11] = [','const LASTING_EFFECTS: [(&str, &str); 18] = ['),
('''    ("workshops_culture", "great_person:workshop_culture"),
];''','''    ("workshops_culture", "great_person:workshop_culture"),
    ("factories_production", "great_person:factory_production"),
    ("coal_per_turn", "great_person:coal_per_turn"),
    (
        "military_unit_production_pct",
        "great_person:military_unit_production_pct",
    ),
    (
        "naval_raider_production_pct",
        "great_person:naval_raider_production_pct",
    ),
    (
        "war_weariness_reduction_pct",
        "great_person:war_weariness_reduction_pct",
    ),
    (
        "diplomatic_visibility",
        "great_person:diplomatic_visibility",
    ),
    (
        "trade_partner_tourism_pct",
        "great_person:trade_partner_tourism_pct",
    ),
];'''),
('''        let reqs = if live_named_offer || spec.effects.is_empty() {''','''        // Where a person with gifts may retire is written with the gifts and
        // replaces the class-wide Campus and Industrial Zone rules.
        let gifts = spec.gifts.as_deref().filter(|_| !live_named_offer);
        if let Some(district) = gifts.and_then(|gifts| gifts.district) {
            if !self.has_great_person_district(pid, district) {
                return Err(GpActivationBlocker::NeedsDistrict(district));
            }
        }
        let class_district = !live_named_offer && gifts.is_none();
        let reqs = if live_named_offer || spec.effects.is_empty() {'''),
('''        if !live_named_offer
            && !needs_spaceport
            && kind == "scientist"''','''        if class_district
            && !needs_spaceport
            && kind == "scientist"'''),
('''        if !live_named_offer
            && !needs_spaceport
            && kind == "engineer"''','''        if class_district
            && !needs_spaceport
            && kind == "engineer"'''),
('''        if !live_named_offer && has_land_promo && !self.has_great_person_promotion_unit(pid) {
            return Err(GpActivationBlocker::NeedsPromotableLandUnit);
        }
''','''        if !live_named_offer
            && has_land_promo
            && self.great_person_promotion_unit(pid, false).is_none()
        {
            return Err(GpActivationBlocker::NeedsPromotableLandUnit);
        }
        if (reqs.flags & GP_REQ_NAVAL_PROMO) != 0
            && self.great_person_promotion_unit(pid, true).is_none()
        {
            return Err(GpActivationBlocker::NeedsPromotableSeaUnit);
        }
        if (reqs.flags & GP_REQ_SPACE_PROJECT) != 0 && self.space_race_city(pid).is_none() {
            return Err(GpActivationBlocker::NeedsSpaceRaceProject);
        }
'''),
('''            self.players[pid].gold += *amount;
        }
        if let Some(amount) = spec.effects.get("envoys") {''','''            self.players[pid].gold += self.game_speed.scale(*amount);
        }
        self.grant_great_person_gifts(pid, spec);
        if let Some(amount) = spec.effects.get("envoys") {'''),
('''                let Some(unit) = self.great_person_promotion_unit(pid) else {
                    break;
                };
                let level = self.units[&unit].level;
                self.units.get_mut(&unit).unwrap().xp =
                    Self::promotion_threshold(level).max(self.units[&unit].xp);
''','''                let Some(unit) = self.great_person_promotion_unit(pid, false) else {
                    break;
                };
                self.earn_next_promotion(unit);
'''),
('''                self.cities.get_mut(&city).unwrap().production += amount * multiplier;
''','''                self.hurry_production(pid, city, amount * multiplier);
'''),
('''    fn great_person_promotion_unit(&self, pid: usize) -> Option<u32> {''','''    fn great_person_promotion_unit(&self, pid: usize, sea: bool) -> Option<u32> {'''),
]
sub('src/game/great_people.rs',p)
t=open('src/game/great_people.rs').read()
# the two promotion scans: drop the bool twin, let the other take the domain
a=t.index('    fn has_great_person_promotion_unit('); b=t.index('    fn great_person_promotion_unit(')
t=t[:a]+t[b:]
old='''                    spec.class == "military"
                        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                        && spec.earns_xp'''
assert t.count(old)==1
t=t.replace(old,'''                    spec.class == "military"
                        && spec.domain.as_deref() != Some("air")
                        && (spec.domain.as_deref() == Some("sea")) == sea
                        && spec.earns_xp''')
# one lookup of the owner's version of a building
look='''self
                        .rules
                        .buildings
                        .iter()
                        .find(|(_, candidate)| {
                            candidate.replaces == Some(Name::new(family))
                                && candidate
                                    .unique_to
                                    .as_deref()
                                    .is_some_and(|owner| self.owns_civ_unique(pid, owner))
                        })
                        .map(|(name, _)| Name::new(name))
                        .unwrap_or_else(|| Name::new(family));'''
assert t.count(look)==1
t=t.replace(look,'self.player_building_of_family(pid, Name::new(family));')
look2='''self
            .rules
            .buildings
            .iter()
            .find(|(_, candidate)| {
                candidate.replaces == Some(Name::new(family))
                    && candidate
                        .unique_to
                        .as_deref()
                        .is_some_and(|owner| self.owns_civ_unique(pid, owner))
            })
            .map(|(name, _)| Name::new(name))
            .unwrap_or_else(|| Name::new(family));'''
assert t.count(look2)==1
t=t.replace(look2,'self.player_building_of_family(pid, Name::new(family));')
t=t.replace('''    pub(super) fn grant_free_building_family(''','''    fn player_building_of_family(&self, pid: usize, family: Name) -> Name {
        self.rules
            .buildings
            .iter()
            .find(|(_, candidate)| {
                candidate.replaces == Some(family)
                    && candidate
                        .unique_to
                        .as_deref()
                        .is_some_and(|owner| self.owns_civ_unique(pid, owner))
            })
            .map_or(family, |(name, _)| Name::new(name))
    }

    pub(super) fn grant_free_building_family(''',1)
open('src/game/great_people.rs','w').write(t)
sub('src/game.rs',[('const RULE_HOT_GREAT_WORK: u16 = 1 << 11;\n','const RULE_HOT_GREAT_WORK: u16 = 1 << 11;\nconst RULE_HOT_GP_FACTORY: u16 = 1 << 12;\n'),
('''    RULE_HOT_GP_LIBRARY | RULE_HOT_GP_UNIVERSITY | RULE_HOT_GP_RESEARCH_LAB | RULE_HOT_GP_WORKSHOP;''','''    RULE_HOT_GP_LIBRARY
        | RULE_HOT_GP_UNIVERSITY
        | RULE_HOT_GP_RESEARCH_LAB
        | RULE_HOT_GP_WORKSHOP
        | RULE_HOT_GP_FACTORY;'''),
('''                    b"workshop_culture" => RULE_HOT_GP_WORKSHOP,
''','''                    b"workshop_culture" => RULE_HOT_GP_WORKSHOP,
                    b"factory_production" => RULE_HOT_GP_FACTORY,
'''),
('''    /// `university_science`, `research_lab_science`, `workshop_culture`) may exist.''','''    /// `university_science`, `research_lab_science`, `workshop_culture`,
    /// `factory_production`) may exist.'''),
('''        let reduction = self.policy_effect(pid, crate::name!("war_weariness_reduction_pct"))
''','''        let reduction = self.policy_effect(pid, crate::name!("war_weariness_reduction_pct"))
            + self.great_person_bonus(pid, "great_person:war_weariness_reduction_pct")
'''),
('''                if spec.promotion_class == "naval_ranged" && !player.counters.is_empty() {
                    bonus += player
                        .counters
                        .get("great_person:naval_ranged_production_pct")
                        .copied()
                        .unwrap_or(0) as f64
                        / 100.0;
                }
''','''                if spec.class == "military" && !player.counters.is_empty() {
                    let of = |key: &str| self.great_person_bonus(pid, key) / 100.0;
                    bonus += of("great_person:military_unit_production_pct");
                    match spec.promotion_class.as_str() {
                        "naval_ranged" => {
                            bonus += of("great_person:naval_ranged_production_pct");
                        }
                        "naval_raider" => {
                            bonus += of("great_person:naval_raider_production_pct");
                        }
                        _ => {}
                    }
                }
'''),
])
sub('src/game/player_view.rs',[('''                (0x1007, "emergency_city_state_route_gold"),
''','''                (0x1007, "emergency_city_state_route_gold"),
                (0x1008, "great_person:factory_production"),
''')])
sub('src/game/visibility.rs',[('''        self.tree_effect(source, "diplomatic_visibility")
''','''        self.tree_effect(source, "diplomatic_visibility")
            + self.great_person_bonus(source, "great_person:diplomatic_visibility")
''')])
sub('src/game/tourism.rs',[('''            percent += 25.0 + self.policy_effect(source, crate::name!("trade_partner_tourism_pct"));
''','''            percent += 25.0
                + self.policy_effect(source, crate::name!("trade_partner_tourism_pct"))
                + self.great_person_bonus(source, "great_person:trade_partner_tourism_pct");
''')])
s=open('src/game/strategic_resources.rs').read()
s,n1=re.subn(r'''let great_person = if resource == names\.oil && !player\.counters\.rules\(\)\.is_empty\(\) \{.*?\} else \{\s*0\.0\s*\};''','''let great_person = if resource == names.oil {
            self.great_person_bonus(pid, "great_person:oil_per_turn")
        } else if resource == names.coal {
            self.great_person_bonus(pid, "great_person:coal_per_turn")
        } else {
            0.0
        };''',s,flags=re.S); print('strategic',n1)
open('src/game/strategic_resources.rs','w').write(s)
y=open('src/game/city/yield_sources.rs').read()
def one(a,b):
    global y
    assert y.count(a)==1,(y.count(a),a[:80]); y=y.replace(a,b)
one('const BY_HAS_EXTRA_EFFECTS: u16 = 1 << 12;\n','const BY_HAS_EXTRA_EFFECTS: u16 = 1 << 12;\nconst BY_GP_FACTORY: u16 = 1 << 13;\n')
one('''                flags |= BY_GP_WORKSHOP;
            }
''','''                flags |= BY_GP_WORKSHOP;
            }
            if bfam == names.factory {
                flags |= BY_GP_FACTORY;
            }
''')
one('    workshop: Name,\n','    workshop: Name,\n    factory: Name,\n')
one('        workshop: Name::new("workshop"),\n','        workshop: Name::new("workshop"),\n        factory: Name::new("factory"),\n')
one('''                    & (BY_GP_LIBRARY | BY_GP_UNIVERSITY | BY_GP_RESEARCH_LAB | BY_GP_WORKSHOP))
                    != 0
            {
''','''                    & (BY_GP_LIBRARY
                        | BY_GP_UNIVERSITY
                        | BY_GP_RESEARCH_LAB
                        | BY_GP_WORKSHOP
                        | BY_GP_FACTORY))
                    != 0
            {
                if (flags & BY_GP_FACTORY) != 0 {
                    yields.production +=
                        self.great_person_bonus(city.owner, "great_person:factory_production");
                }
''')
one('''        let any_gp_building = gp_library != 0.0
''','''        let gp_factory = self.great_person_bonus(city.owner, "great_person:factory_production");
        let any_gp_building = gp_library != 0.0
            || gp_factory != 0.0
''')
one('''                if gp_workshop != 0.0 && self.building_is_family(b, names.workshop) {
''','''                if gp_factory != 0.0 && self.building_is_family(b, names.factory) {
                    yields.production += gp_factory;
                }
                if gp_workshop != 0.0 && self.building_is_family(b, names.workshop) {
''')
open('src/game/city/yield_sources.rs','w').write(y)
g=open('src/game/great_people/gifts.rs').read()
g=g.replace('''impl Game {
    pub(super) fn grant_great_person_gifts(''','''impl Game {
    /// A lasting bonus Great People left this empire, or 0.
    pub(in crate::game) fn great_person_bonus(&self, pid: usize, counter: &str) -> f64 {
        let counters = self.players[pid].counters.rules();
        if counters.is_empty() {
            return 0.0;
        }
        counters.get(counter).copied().unwrap_or(0) as f64
    }

    pub(super) fn grant_great_person_gifts(''',1)
open('src/game/great_people/gifts.rs','w').write(g)
