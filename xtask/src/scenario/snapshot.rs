//! Shared two-tier `WorldSnapshot` for deterministic state equivalence and
//! player-centric data sanity assertions across scenarios.
//!
//! Snapshots split into:
//! - `deterministic`: historical and rules-determined campaign state that must
//!   match field-for-field across vanilla vs Harmony, cold start vs in-process
//!   return restart, and save-load round trips regardless of RNG draws;
//! - `rng_dependent`: opening-RNG fields (rivals, available advisor pool) that
//!   match strictly when RNG is identical (save-load round trips, fixed-seed
//!   dev equivalence) and are checked for structural hygiene otherwise.
use super::{Game, Played};
use eu4_harmony_remote::{
    advisors::{AdvisorOption, AdvisorRequest},
    ages::{Age, AgeRequest},
    armies::{Army, ArmyKind, ArmyRequest},
    celestial_empire::{CelestialEmpireRequest, CelestialReforms},
    countries::{Budget, Country, CountryRequest, Modifiers, RelationKind},
    decisions::{Decision, DecisionRequest},
    empire::{EmpireReforms, EmpireRequest},
    institutions::{InstitutionOption, InstitutionRequest},
    missions::{Mission, MissionRequest},
    provinces::{Province, ProvinceKind, ProvinceRequest, ProvinceSnapshot},
    session::Session,
    CountryTag, ProvinceId, Words,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Representative countries sampled across Europe, East Asia and the Near East.
pub const DEFAULT_COUNTRIES: [&str; 5] = ["FRA", "MNG", "TUR", "HAB", "CAS"];

/// Representative capital provinces corresponding to [`DEFAULT_COUNTRIES`] plus London.
pub const DEFAULT_PROVINCES: [u32; 6] = [183, 1816, 151, 134, 217, 236];

/// Key country modifiers checked against the game's modifier totals.
const SNAPSHOT_MODIFIERS: &[&str] = &[
    "discipline",
    "land_morale",
    "global_tax_modifier",
    "production_efficiency",
    "trade_efficiency",
    "global_manpower_modifier",
    "diplomatic_reputation",
    "core_creation",
    "land_forcelimit_modifier",
    "governing_capacity_modifier",
];

/// Two-tier campaign state snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub deterministic: DeterministicSnapshot,
    pub rng_dependent: RngDependentSnapshot,
}

/// Core world state independent of opening RNG draws.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeterministicSnapshot {
    pub date: String,
    pub observing: bool,
    pub player: Option<String>,
    pub countries: BTreeMap<String, CountryDeterministic>,
    pub provinces: BTreeMap<u32, ProvinceSummary>,
    pub player_armies: Vec<ArmySummary>,
    pub institutions: Vec<InstitutionSummary>,
    pub empire: Option<EmpireSummary>,
    pub celestial: Option<CelestialSummary>,
    pub age: Option<AgeSummary>,
    pub decisions: Vec<String>,
    pub missions_count: usize,
    pub missions_completed: usize,
    pub land_provinces_owned: usize,
    pub distinct_owners: usize,
}

/// Fields affected by opening RNG draws when starting a fresh campaign without
/// a shared RNG seed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RngDependentSnapshot {
    pub rivals: BTreeMap<String, Vec<String>>,
    pub available_advisors: Vec<AdvisorSummary>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CountryDeterministic {
    pub treasury_milli: Option<i64>,
    pub manpower: i32,
    pub max_manpower: i32,
    pub stability_milli: i64,
    pub prestige_milli: i64,
    pub power: Option<[i32; 3]>,
    pub technology: [i32; 3],
    pub ideas: Vec<(String, i32, bool)>,
    pub governing_capacity_milli: Option<[i64; 2]>,
    pub inflation_milli: Option<i64>,
    pub mercantilism_milli: Option<i64>,
    pub loans: Option<(i32, i64)>,
    pub corruption_milli: Option<i64>,
    pub absolutism_milli: Option<i64>,
    pub army_tradition_milli: i64,
    pub navy_tradition_milli: i64,
    pub army_professionalism_milli: Option<i64>,
    pub ruler: Option<PersonSummary>,
    pub heir: Option<PersonSummary>,
    pub consort: Option<PersonSummary>,
    pub legitimacy: Option<(String, i64, i64)>,
    pub non_rival_relations: Vec<(String, String, Option<String>)>,
    pub wars: Vec<(String, Vec<String>, Vec<String>)>,
    pub named_modifiers: Option<Vec<(String, Option<String>)>>,
    pub budget_income_milli: Option<Vec<(String, i64)>>,
    pub budget_expenses_milli: Option<Vec<(String, i64)>>,
    pub modifiers_milli: Option<BTreeMap<String, i64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonSummary {
    pub name: String,
    pub dynasty: Option<String>,
    pub adm: i32,
    pub dip: i32,
    pub mil: i32,
    pub age: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvinceSummary {
    pub name: String,
    pub owner: Option<String>,
    pub controller: Option<String>,
    pub development_milli: [i64; 3],
    pub terrain: Option<String>,
    pub buildings: Vec<String>,
    pub autonomy_milli: i64,
    pub culture: Option<String>,
    pub religion: Option<String>,
    pub trade_good: Option<String>,
    pub cores: Vec<String>,
    pub claims: Vec<String>,
    pub constructions: Option<Vec<(String, Option<String>)>>,
    pub devastation_milli: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ArmySummary {
    pub kind: String,
    pub province: Option<u32>,
    pub regiments: u32,
    pub strength_milli: i64,
    pub morale_milli: i64,
    pub route: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstitutionSummary {
    pub institution: String,
    pub embraced: bool,
    pub share_milli: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmpireSummary {
    pub emperor: Option<String>,
    pub authority_milli: i64,
    pub passed_reforms: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CelestialSummary {
    pub emperor: Option<String>,
    pub mandate_milli: i64,
    pub passed_reforms: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgeSummary {
    pub age: String,
    pub splendor_milli: i64,
    pub taken_abilities: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AdvisorSummary {
    pub kind: String,
    pub power: String,
    pub skill: u32,
    pub salary_milli: i64,
}

/// Compact world-liveness metrics sampled during long observe runs to detect
/// silent simulation stalls (AI freeze, zero armies, flat economy/wars).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldLiveness {
    pub date: String,
    pub land_provinces_owned: usize,
    pub distinct_owners: usize,
    pub sample_wars: usize,
    pub sample_total_manpower: i64,
    pub sample_tech_sum: i64,
    pub sample_treasury_sum_milli: i64,
    pub owner_fingerprint: BTreeMap<u32, Option<String>>,
}

fn milli(v: f64) -> i64 {
    if v.is_finite() {
        (v * 1000.0).round() as i64
    } else {
        i64::MIN
    }
}

fn parse_tag(tag: &str) -> CountryTag {
    CountryTag::parse(tag).expect("valid 3-letter country tag")
}

/// Captures a structured [`WorldSnapshot`] using existing `remote` read
/// capabilities. Works both for played countries and observe mode.
pub fn capture(game: &mut Game, countries: &[&str], provinces: &[u32]) -> Played<WorldSnapshot> {
    let session: Session = game.session()?;
    let mut country_tags: Vec<String> = countries.iter().map(|s| (*s).to_string()).collect();
    if let Some(player) = session.player {
        let p = player.to_string();
        if !country_tags.contains(&p) {
            country_tags.insert(0, p);
        }
    }

    let mut det_countries = BTreeMap::new();
    let mut rivals = BTreeMap::new();
    let mod_keys = Words(SNAPSHOT_MODIFIERS.iter().map(|s| (*s).to_string()).collect());
    for tag_str in &country_tags {
        let tag = parse_tag(tag_str);
        let Ok(c) = game.try_ask::<Country>(&CountryRequest::Get { country: tag }, std::time::Duration::from_secs(30))? else {
            continue;
        };
        let budget = game.try_ask::<Budget>(&CountryRequest::Budget { country: tag }, std::time::Duration::from_secs(30))?.ok();
        let mods = game.try_ask::<Modifiers>(&CountryRequest::Modifiers { country: tag, keys: mod_keys.clone() }, std::time::Duration::from_secs(30))?.ok();

        let mut country_rivals: Vec<String> = c.relations.iter().filter(|r| r.kind == RelationKind::Rival).map(|r| r.country.to_string()).collect();
        country_rivals.sort();
        rivals.insert(tag_str.clone(), country_rivals);

        let mut non_rival_relations: Vec<(String, String, Option<String>)> = c
            .relations
            .iter()
            .filter(|r| r.kind != RelationKind::Rival)
            .map(|r| (format!("{:?}", r.kind), r.country.to_string(), r.subject_type.clone()))
            .collect();
        non_rival_relations.sort();

        let mut wars: Vec<(String, Vec<String>, Vec<String>)> = c
            .wars
            .iter()
            .map(|w| (w.name.clone(), w.attackers.iter().map(ToString::to_string).collect(), w.defenders.iter().map(ToString::to_string).collect()))
            .collect();
        wars.sort();

        let mut ideas: Vec<(String, i32, bool)> = c.ideas.iter().map(|i| (i.group.clone(), i.ideas, i.national)).collect();
        ideas.sort();

        let named_modifiers = c.named_modifiers.map(|list| {
            let mut v: Vec<(String, Option<String>)> = list.into_iter().map(|m| (m.key, m.expires.map(|d| d.to_string()))).collect();
            v.sort();
            v
        });

        let person =
            |p: eu4_harmony_remote::countries::Person| PersonSummary { name: p.name, dynasty: p.dynasty, adm: p.adm, dip: p.dip, mil: p.mil, age: p.age };

        let modifiers_milli = mods.and_then(|m| m.values.map(|vals| vals.into_iter().map(|mv| (mv.modifier, milli(mv.value))).collect::<BTreeMap<_, _>>()));

        det_countries.insert(
            tag_str.clone(),
            CountryDeterministic {
                treasury_milli: c.treasury.map(milli),
                manpower: c.manpower,
                max_manpower: c.max_manpower,
                stability_milli: milli(c.stability),
                prestige_milli: milli(c.prestige),
                power: c.power.map(|p| [p.adm, p.dip, p.mil]),
                technology: [c.technology.adm, c.technology.dip, c.technology.mil],
                ideas,
                governing_capacity_milli: c.governing_capacity.map(|g| [milli(g.used), milli(g.max)]),
                inflation_milli: c.inflation.map(milli),
                mercantilism_milli: c.mercantilism.map(milli),
                loans: c.loans.map(|l| (l.count, milli(l.ducats))),
                corruption_milli: c.corruption.map(milli),
                absolutism_milli: c.absolutism.map(milli),
                army_tradition_milli: milli(c.army_tradition),
                navy_tradition_milli: milli(c.navy_tradition),
                army_professionalism_milli: c.army_professionalism.map(milli),
                ruler: c.ruler.map(person),
                heir: c.heir.map(person),
                consort: c.consort.map(person),
                legitimacy: c.legitimacy.map(|l| (format!("{:?}", l.kind), milli(l.value), milli(l.max))),
                non_rival_relations,
                wars,
                named_modifiers,
                budget_income_milli: budget.as_ref().and_then(|b| b.income.as_ref().map(|e| e.iter().map(|x| (x.category.clone(), milli(x.ducats))).collect())),
                budget_expenses_milli: budget
                    .as_ref()
                    .and_then(|b| b.expenses.as_ref().map(|e| e.iter().map(|x| (x.category.clone(), milli(x.ducats))).collect())),
                modifiers_milli,
            },
        );
    }

    let mut det_provinces = BTreeMap::new();
    for &id in provinces {
        if let Ok(p) = game.try_ask::<ProvinceSnapshot>(&ProvinceRequest::Get { province: ProvinceId(id) }, std::time::Duration::from_secs(30))? {
            let mut buildings = p.buildings;
            buildings.sort();
            let mut cores: Vec<String> = p.cores.into_iter().map(|t| t.to_string()).collect();
            cores.sort();
            let mut claims: Vec<String> = p.claims.into_iter().map(|t| t.to_string()).collect();
            claims.sort();
            let constructions = p.constructions.map(|cs| {
                let mut v: Vec<(String, Option<String>)> = cs.into_iter().map(|c| (c.kind, c.makes)).collect();
                v.sort();
                v
            });
            det_provinces.insert(
                id,
                ProvinceSummary {
                    name: p.name,
                    owner: p.owner.map(|t| t.to_string()),
                    controller: p.controller.map(|t| t.to_string()),
                    development_milli: [milli(p.development.tax), milli(p.development.production), milli(p.development.manpower)],
                    terrain: p.terrain,
                    buildings,
                    autonomy_milli: milli(p.autonomy),
                    culture: p.culture,
                    religion: p.religion,
                    trade_good: p.trade_good,
                    cores,
                    claims,
                    constructions,
                    devastation_milli: milli(p.devastation),
                },
            );
        }
    }

    let all_provs: Vec<Province> = game.ask(&ProvinceRequest::List { provinces: None })?;
    let mut owners = std::collections::BTreeSet::new();
    let mut land_provinces_owned = 0usize;
    for p in &all_provs {
        if p.kind == ProvinceKind::Land {
            if let Some(owner) = p.owner {
                land_provinces_owned += 1;
                owners.insert(owner);
            }
        }
    }

    let mut player_armies = Vec::new();
    let mut institutions = Vec::new();
    let mut empire = None;
    let mut celestial = None;
    let mut age = None;
    let mut decisions = Vec::new();
    let mut missions_count = 0usize;
    let mut missions_completed = 0usize;
    let mut available_advisors = Vec::new();

    if session.player.is_some() {
        if let Ok(armies) = game.try_ask::<Vec<Army>>(&ArmyRequest::List {}, std::time::Duration::from_secs(30))? {
            player_armies = armies
                .into_iter()
                .map(|a| ArmySummary {
                    kind: match a.kind {
                        ArmyKind::Army => "army".into(),
                        ArmyKind::Navy => "navy".into(),
                    },
                    province: a.province.map(|p| p.0),
                    regiments: a.regiments,
                    strength_milli: milli(a.strength),
                    morale_milli: milli(a.morale),
                    route: a.route.into_iter().map(|p| p.0).collect(),
                })
                .collect();
            player_armies.sort();
        }
        if let Ok(insts) = game.try_ask::<Vec<InstitutionOption>>(&InstitutionRequest::List {}, std::time::Duration::from_secs(30))? {
            institutions =
                insts.into_iter().map(|i| InstitutionSummary { institution: i.institution, embraced: i.embraced, share_milli: milli(i.share) }).collect();
        }
        if let Ok(emp) = game.try_ask::<EmpireReforms>(&EmpireRequest::Reforms {}, std::time::Duration::from_secs(30))? {
            empire = Some(EmpireSummary {
                emperor: emp.emperor.map(|t| t.to_string()),
                authority_milli: milli(emp.authority),
                passed_reforms: emp.reforms.into_iter().filter(|r| r.passed).map(|r| r.reform).collect(),
            });
        }
        if let Ok(cel) = game.try_ask::<CelestialReforms>(&CelestialEmpireRequest::Reforms {}, std::time::Duration::from_secs(30))? {
            celestial = Some(CelestialSummary {
                emperor: cel.emperor.map(|t| t.to_string()),
                mandate_milli: milli(cel.mandate),
                passed_reforms: cel.reforms.into_iter().filter(|r| r.passed).map(|r| r.reform).collect(),
            });
        }
        if let Ok(a) = game.try_ask::<Age>(&AgeRequest::Get {}, std::time::Duration::from_secs(30))? {
            age = Some(AgeSummary { age: a.age, splendor_milli: milli(a.splendor), taken_abilities: Vec::new() });
        }
        if let Ok(decs) = game.try_ask::<Vec<Decision>>(&DecisionRequest::List {}, std::time::Duration::from_secs(30))? {
            decisions = decs.into_iter().map(|d| d.decision).collect();
            decisions.sort();
        }
        if let Ok(miss) = game.try_ask::<Vec<Mission>>(&MissionRequest::List {}, std::time::Duration::from_secs(30))? {
            missions_count = miss.len();
            missions_completed = miss.iter().filter(|m| m.completed).count();
        }
        if let Ok(advs) = game.try_ask::<Vec<AdvisorOption>>(&AdvisorRequest::Options {}, std::time::Duration::from_secs(30))? {
            available_advisors = advs
                .into_iter()
                .map(|a| AdvisorSummary {
                    kind: a.advisor.kind,
                    power: format!("{:?}", a.advisor.power),
                    skill: a.advisor.skill,
                    salary_milli: milli(a.advisor.salary),
                })
                .collect();
            available_advisors.sort();
        }
    }

    Ok(WorldSnapshot {
        deterministic: DeterministicSnapshot {
            date: session.date.to_string(),
            observing: session.observing,
            player: session.player.map(|t| t.to_string()),
            countries: det_countries,
            provinces: det_provinces,
            player_armies,
            institutions,
            empire,
            celestial,
            age,
            decisions,
            missions_count,
            missions_completed,
            land_provinces_owned,
            distinct_owners: owners.len(),
        },
        rng_dependent: RngDependentSnapshot { rivals, available_advisors },
    })
}

/// Captures compact AI world-liveness indicators (works in observe mode with
/// no player country in view).
pub fn capture_liveness(game: &mut Game, sample_countries: &[&str], sample_provinces: &[u32]) -> Played<WorldLiveness> {
    let session: Session = game.session()?;
    let all_provs: Vec<Province> = game.ask(&ProvinceRequest::List { provinces: None })?;
    let mut owners = std::collections::BTreeSet::new();
    let mut land_provinces_owned = 0usize;
    let mut owner_fingerprint = BTreeMap::new();
    for p in &all_provs {
        if p.kind == ProvinceKind::Land {
            if let Some(owner) = p.owner {
                land_provinces_owned += 1;
                owners.insert(owner);
            }
        }
        if sample_provinces.contains(&p.id.0) {
            owner_fingerprint.insert(p.id.0, p.owner.map(|t| t.to_string()));
        }
    }
    let mut war_names = std::collections::BTreeSet::new();
    let mut sample_total_manpower = 0i64;
    let mut sample_tech_sum = 0i64;
    let mut sample_treasury_sum_milli = 0i64;
    for tag_str in sample_countries {
        if let Ok(c) = game.try_ask::<Country>(&CountryRequest::Get { country: parse_tag(tag_str) }, std::time::Duration::from_secs(30))? {
            for w in &c.wars {
                war_names.insert(w.name.clone());
            }
            sample_total_manpower += i64::from(c.manpower);
            sample_tech_sum += i64::from(c.technology.adm + c.technology.dip + c.technology.mil);
            if let Some(t) = c.treasury {
                sample_treasury_sum_milli += milli(t);
            }
        }
    }
    Ok(WorldLiveness {
        date: session.date.to_string(),
        land_provinces_owned,
        distinct_owners: owners.len(),
        sample_wars: war_names.len(),
        sample_total_manpower,
        sample_tech_sum,
        sample_treasury_sum_milli,
        owner_fingerprint,
    })
}

/// Computes precise field-path diffs between two [`DeterministicSnapshot`]s.
pub fn diff_deterministic(left: &DeterministicSnapshot, right: &DeterministicSnapshot) -> Vec<String> {
    let a = serde_json::to_value(left).expect("snapshot JSON");
    let b = serde_json::to_value(right).expect("snapshot JSON");
    let mut diffs = Vec::new();
    diff_json("deterministic", &a, &b, &mut diffs);
    diffs
}

/// Computes field-path diffs between two independently seeded new-game
/// [`DeterministicSnapshot`]s (player build without `fixed-rng-seed`),
/// excluding or bounding only the vanilla day-0 RNG-derived fields:
/// - `ruler.age` / `heir.age` / `consort.age` (historical monarchs without a
///   scripted `birth_date`, e.g. Ming's Zhu Qizhen in `MNG - Ming.txt`);
/// - `budget_income_milli` and `treasury_milli` (day-0 trade/embargo income
///   shifts slightly with day-0 AI rival picks);
/// - `prestige_milli` (`0x773b20` runs `MonthlyUpdate` (`0x75d690`) twice
///   during new-game setup after `0x75bbe0`, so unseeded day-0 AI rival /
///   power-projection / advisor choices shift initial monthly prestige by
///   ~0.1; bounded within ±0.5 prestige here so real state leaks still fail).
///
/// `checked` verifies all of these strictly under `fixed-rng-seed`.
pub fn diff_unseeded_new_game(left: &DeterministicSnapshot, right: &DeterministicSnapshot) -> Vec<String> {
    let mut diffs: Vec<String> = diff_deterministic(left, right)
        .into_iter()
        .filter(|path| {
            let key = path.split(':').next().unwrap_or(path);
            !(key.ends_with(".ruler.age")
                || key.ends_with(".heir.age")
                || key.ends_with(".consort.age")
                || key.contains(".budget_income_milli")
                || key.ends_with(".treasury_milli")
                || key.ends_with(".prestige_milli"))
        })
        .collect();
    for (tag, a) in &left.countries {
        if let Some(b) = right.countries.get(tag) {
            if (a.prestige_milli - b.prestige_milli).abs() > 500 {
                diffs.push(format!("deterministic.countries.{tag}.prestige_milli: left={}, right={}", a.prestige_milli, b.prestige_milli));
            }
        }
    }
    diffs
}

/// Computes field-path diffs across a save-then-load round-trip.
///
/// EU4 `.eu4` saves do not serialize cached values computed by
/// `CCountry::UpdateModifiers()`; loading a save immediately runs
/// `UpdateModifiers()`, whereas an in-memory mid-month country still holds its
/// prior monthly-tick modifier cache after mid-month estate/autonomy/event
/// changes (e.g. a mid-month `add_inflation = 0.5` event shifting `advisor_cost`
/// by +0.5% on reload). Every other field (both deterministic and RNG-dependent)
/// must match strictly; `max_manpower` is bounded within ~16% and each
/// `available_advisors[*].salary_milli` within ~10% (both remaining positive).
pub fn diff_save_load(before: &WorldSnapshot, after: &WorldSnapshot) -> Vec<String> {
    let mut diffs: Vec<String> = diff_full(before, after)
        .into_iter()
        .filter(|path| {
            let key = path.split(':').next().unwrap_or(path);
            !key.ends_with(".max_manpower") && !(key.starts_with("snapshot.rng_dependent.available_advisors[") && key.ends_with("].salary_milli"))
        })
        .collect();
    for (tag, left) in &before.deterministic.countries {
        if let Some(right) = after.deterministic.countries.get(tag) {
            if left.max_manpower > 0 {
                let delta = (left.max_manpower - right.max_manpower).abs();
                let limit = (left.max_manpower / 6).max(1000);
                if right.max_manpower <= 0 || delta > limit {
                    diffs.push(format!("snapshot.deterministic.countries.{tag}.max_manpower: left={}, right={}", left.max_manpower, right.max_manpower));
                }
            }
        }
    }
    if before.rng_dependent.available_advisors.len() == after.rng_dependent.available_advisors.len() {
        for (i, (left, right)) in before.rng_dependent.available_advisors.iter().zip(after.rng_dependent.available_advisors.iter()).enumerate() {
            if left.salary_milli > 0 {
                let delta = (left.salary_milli - right.salary_milli).abs();
                let limit = (left.salary_milli / 10).max(50);
                if right.salary_milli <= 0 || delta > limit {
                    diffs
                        .push(format!("snapshot.rng_dependent.available_advisors[{i}].salary_milli: left={}, right={}", left.salary_milli, right.salary_milli));
                }
            }
        }
    }
    diffs
}

/// Computes precise field-path diffs across both deterministic and
/// RNG-dependent layers of two [`WorldSnapshot`]s.
pub fn diff_full(left: &WorldSnapshot, right: &WorldSnapshot) -> Vec<String> {
    let a = serde_json::to_value(left).expect("snapshot JSON");
    let b = serde_json::to_value(right).expect("snapshot JSON");
    let mut diffs = Vec::new();
    diff_json("snapshot", &a, &b, &mut diffs);
    diffs
}

fn diff_json(path: &str, left: &Value, right: &Value, out: &mut Vec<String>) {
    if left == right || out.len() >= 64 {
        return;
    }
    match (left, right) {
        (Value::Object(a), Value::Object(b)) => {
            let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                let child = format!("{path}.{key}");
                match (a.get(key), b.get(key)) {
                    (Some(av), Some(bv)) => diff_json(&child, av, bv, out),
                    (Some(av), None) => out.push(format!("{child}: left={av}, right=<missing>")),
                    (None, Some(bv)) => out.push(format!("{child}: left=<missing>, right={bv}")),
                    (None, None) => {}
                }
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (i, (av, bv)) in a.iter().zip(b.iter()).enumerate() {
                diff_json(&format!("{path}[{i}]"), av, bv, out);
            }
        }
        _ => out.push(format!("{path}: left={left}, right={right}")),
    }
}

/// Checks baseline 1444.11.11 opening sanity for a fresh full-DLC game played
/// as France (`FRA`), catching corrupted initial data, missing DLC mechanics,
/// or raw localisation key leaks.
pub fn check_1444_fra_sanity(snap: &WorldSnapshot) -> Vec<String> {
    let mut issues = Vec::new();
    let d = &snap.deterministic;
    if d.date != "1444.11.11" {
        issues.push(format!("expected start date 1444.11.11, got {}", d.date));
    }
    if d.player.as_deref() != Some("FRA") || d.observing {
        issues.push(format!("expected player FRA not observing, got player={:?} observing={}", d.player, d.observing));
    }
    // In FRA's 1444.11.11 player view (under fog of war), Europe/Mediterranean/MENA
    // reveals ~937 owned land provinces across ~186 countries.
    if d.land_provinces_owned < 800 || d.distinct_owners < 150 {
        issues.push(format!("unexpectedly sparse 1444 world: {} owned land provinces across {} countries", d.land_provinces_owned, d.distinct_owners));
    }
    match d.countries.get("FRA") {
        None => issues.push("FRA missing from snapshot".into()),
        Some(fra) => {
            if fra.treasury_milli.is_none_or(|t| t <= 0 || t == i64::MIN) {
                issues.push(format!("FRA treasury invalid: {:?}", fra.treasury_milli));
            }
            if fra.manpower <= 0 || fra.max_manpower < fra.manpower {
                issues.push(format!("FRA manpower invalid: {}/{}", fra.manpower, fra.max_manpower));
            }
            if fra.technology != [3, 3, 3] {
                issues.push(format!("FRA starting tech expected [3, 3, 3], got {:?}", fra.technology));
            }
            if fra.power.is_none_or(|p| p.iter().any(|&v| v < 0)) {
                issues.push(format!("FRA monarch power invalid: {:?}", fra.power));
            }
            if fra.ruler.is_none() {
                issues.push("FRA starting ruler missing".into());
            }
            let subjects = fra.non_rival_relations.iter().filter(|(k, _, _)| k == "Subject").count();
            if subjects == 0 {
                issues.push("FRA expected starting subjects (appanages/vassals) in 1444".into());
            }
            if fra.budget_income_milli.as_ref().is_none_or(|v| v.is_empty()) {
                issues.push("FRA budget income empty".into());
            }
            // `country.modifiers` returns bonus modifiers (0.0 = +0% discipline at 1444 start).
            let mods_ok = fra.modifiers_milli.as_ref().is_some_and(|m| {
                m.get("discipline").is_some_and(|&v| (0..=500).contains(&v)) && m.get("land_morale").is_some_and(|&v| (-500..=1000).contains(&v))
            });
            if !mods_ok {
                issues.push(format!("FRA opening modifiers invalid: {:?}", fra.modifiers_milli));
            }
        }
    }
    if d.player_armies.is_empty() {
        issues.push("FRA has no starting armies/navies".into());
    }
    if d.provinces.get(&183).and_then(|p| p.owner.as_deref()) != Some("FRA") {
        issues.push(format!("Paris (183) expected owned by FRA, got {:?}", d.provinces.get(&183)));
    }
    if d.provinces.get(&183).is_some_and(|p| p.name.is_empty() || p.name.starts_with("PROV")) {
        issues.push(format!("Paris (183) localisation looks broken: {:?}", d.provinces.get(&183).map(|p| &p.name)));
    }
    if d.empire.as_ref().and_then(|e| e.emperor.as_deref()) != Some("HAB") {
        issues.push(format!("HRE emperor expected HAB in 1444, got {:?}", d.empire));
    }
    if d.celestial.as_ref().and_then(|c| c.emperor.as_deref()) != Some("MNG") {
        issues.push(format!("Celestial emperor expected MNG in 1444, got {:?}", d.celestial));
    }
    if d.age.as_ref().map(|a| a.age.as_str()) != Some("age_of_discovery") {
        issues.push(format!("Starting age expected age_of_discovery, got {:?}", d.age));
    }
    if d.missions_count == 0 || d.decisions.is_empty() {
        issues.push(format!("expected nonempty missions ({}) and decisions ({})", d.missions_count, d.decisions.len()));
    }
    if snap.rng_dependent.available_advisors.is_empty() {
        issues.push("expected nonempty starting advisor pool".into());
    }
    issues
}

/// Checks structural hygiene of the `rng_dependent` layer after an in-process
/// return to menu and fresh 1444 start (no stale/corrupt entries).
pub fn check_rng_layer_hygiene(rng: &RngDependentSnapshot) -> Vec<String> {
    let mut issues = Vec::new();
    if rng.available_advisors.is_empty() {
        issues.push("available advisor pool empty after fresh start".into());
    }
    for adv in &rng.available_advisors {
        if adv.kind.is_empty() || adv.skill == 0 || adv.skill > 5 || adv.salary_milli <= 0 {
            issues.push(format!("corrupt advisor entry: {adv:?}"));
        }
    }
    for (tag, list) in &rng.rivals {
        if list.len() > 3 {
            issues.push(format!("{tag} has more than 3 rivals: {list:?}"));
        }
        if list.iter().any(|r| r == tag) {
            issues.push(format!("{tag} lists itself as rival: {list:?}"));
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot() -> WorldSnapshot {
        let mut countries = BTreeMap::new();
        countries.insert(
            "FRA".into(),
            CountryDeterministic {
                treasury_milli: Some(150_000),
                manpower: 25_000,
                max_manpower: 35_000,
                stability_milli: 0,
                prestige_milli: 10_000,
                power: Some([50, 50, 50]),
                technology: [3, 3, 3],
                ideas: vec![("FRA_ideas".into(), 0, true)],
                governing_capacity_milli: Some([200_000, 400_000]),
                inflation_milli: Some(0),
                mercantilism_milli: Some(10_000),
                loans: Some((0, 0)),
                corruption_milli: Some(0),
                absolutism_milli: Some(0),
                army_tradition_milli: 10_000,
                navy_tradition_milli: 5_000,
                army_professionalism_milli: Some(0),
                ruler: Some(PersonSummary { name: "Charles VII".into(), dynasty: Some("de Valois".into()), adm: 4, dip: 2, mil: 4, age: 41 }),
                heir: None,
                consort: None,
                legitimacy: Some(("Legitimacy".into(), 100_000, 100_000)),
                non_rival_relations: vec![("Subject".into(), "ORL".into(), Some("appanage".into()))],
                wars: Vec::new(),
                named_modifiers: Some(Vec::new()),
                budget_income_milli: Some(vec![("INCOMETAX".into(), 5_000)]),
                budget_expenses_milli: Some(vec![("EXPENSEARMY".into(), 3_000)]),
                modifiers_milli: Some(BTreeMap::from([("discipline".into(), 0), ("land_morale".into(), 107)])),
            },
        );
        let mut provinces = BTreeMap::new();
        provinces.insert(
            183,
            ProvinceSummary {
                name: "Paris".into(),
                owner: Some("FRA".into()),
                controller: Some("FRA".into()),
                development_milli: [8_000, 8_000, 7_000],
                terrain: Some("farmlands".into()),
                buildings: Vec::new(),
                autonomy_milli: 0,
                culture: Some("cosmopolitan_french".into()),
                religion: Some("catholic".into()),
                trade_good: Some("paper".into()),
                cores: vec!["FRA".into()],
                claims: Vec::new(),
                constructions: Some(Vec::new()),
                devastation_milli: 0,
            },
        );
        WorldSnapshot {
            deterministic: DeterministicSnapshot {
                date: "1444.11.11".into(),
                observing: false,
                player: Some("FRA".into()),
                countries,
                provinces,
                player_armies: vec![ArmySummary {
                    kind: "army".into(),
                    province: Some(183),
                    regiments: 15,
                    strength_milli: 15_000,
                    morale_milli: 3_000,
                    route: Vec::new(),
                }],
                institutions: vec![InstitutionSummary { institution: "feudalism".into(), embraced: true, share_milli: 100_000 }],
                empire: Some(EmpireSummary { emperor: Some("HAB".into()), authority_milli: 10_000, passed_reforms: Vec::new() }),
                celestial: Some(CelestialSummary { emperor: Some("MNG".into()), mandate_milli: 80_000, passed_reforms: Vec::new() }),
                age: Some(AgeSummary { age: "age_of_discovery".into(), splendor_milli: 0, taken_abilities: Vec::new() }),
                decisions: vec!["adopt_aristocratic_administration".into()],
                missions_count: 20,
                missions_completed: 0,
                land_provinces_owned: 2500,
                distinct_owners: 400,
            },
            rng_dependent: RngDependentSnapshot {
                rivals: BTreeMap::from([("FRA".into(), vec!["BUR".into(), "ENG".into()])]),
                available_advisors: vec![AdvisorSummary { kind: "philosopher".into(), power: "Adm".into(), skill: 1, salary_milli: 1_000 }],
            },
        }
    }

    #[test]
    fn snapshot_diff_reports_exact_field_paths_and_separates_tiers() {
        let a = sample_snapshot();
        let mut b = a.clone();
        assert!(diff_full(&a, &b).is_empty());
        assert!(check_1444_fra_sanity(&a).is_empty());
        assert!(check_rng_layer_hygiene(&a.rng_dependent).is_empty());

        // Mutating an RNG-dependent field keeps deterministic diff empty.
        b.rng_dependent.rivals.get_mut("FRA").unwrap().push("CAS".into());
        assert!(diff_deterministic(&a.deterministic, &b.deterministic).is_empty());
        let full = diff_full(&a, &b);
        assert_eq!(full.len(), 1);
        assert!(full[0].contains("snapshot.rng_dependent.rivals.FRA"), "{full:?}");

        // Mutating a deterministic field reports the exact path.
        b.deterministic.countries.get_mut("FRA").unwrap().manpower = 12_345;
        let det = diff_deterministic(&a.deterministic, &b.deterministic);
        assert_eq!(det.len(), 1);
        assert!(det[0].contains("deterministic.countries.FRA.manpower"), "{det:?}");
    }

    #[test]
    fn diff_save_load_bounds_modifier_cache_refreshes() {
        let a = sample_snapshot();
        let mut b = a.clone();
        b.rng_dependent.available_advisors[0].salary_milli = 1_005;
        assert!(diff_save_load(&a, &b).is_empty());

        b.rng_dependent.available_advisors[0].salary_milli = 1_500;
        let diffs = diff_save_load(&a, &b);
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].contains("available_advisors[0].salary_milli"), "{diffs:?}");
    }

    #[test]
    fn diff_unseeded_new_game_bounds_day0_prestige() {
        let a = sample_snapshot();
        let mut b = a.clone();
        b.deterministic.countries.get_mut("FRA").unwrap().prestige_milli = 26_900;
        let mut a2 = a.clone();
        a2.deterministic.countries.get_mut("FRA").unwrap().prestige_milli = 27_000;
        assert!(diff_unseeded_new_game(&a2.deterministic, &b.deterministic).is_empty());

        b.deterministic.countries.get_mut("FRA").unwrap().prestige_milli = 20_000;
        let diffs = diff_unseeded_new_game(&a2.deterministic, &b.deterministic);
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].contains("countries.FRA.prestige_milli"), "{diffs:?}");
    }
}
