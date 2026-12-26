//! Script-visible state across sessions, owners and deferred callbacks.
use super::{Build, Game, Parameter, Parameters, Played, TypedScenario};
use eu4_harmony_remote::{
    menu::MenuRequest,
    script::{Scope, ScriptRequest, VariableState},
    session::Session,
    CountryTag,
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct CustomEffects;
const FRA: CountryTag = CountryTag(*b"FRA");

#[derive(Default, Serialize, Deserialize)]
pub struct Record {
    checks: usize,
    loads: usize,
    batch_ms: u128,
    #[serde(default)]
    flags_ms: Vec<u128>,
}

impl Record {
    fn expect(&mut self, game: &mut Game, key: &str, expected: u32) -> Played<()> {
        let request = ScriptRequest::Variable { scope: Scope::Country(FRA), name: format!("qa_{key}") };
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let state: VariableState = game.ask_as_game(&request)?;
            if state.value == f64::from(expected) {
                self.checks += 1;
                return Ok(());
            }
            game.check(Instant::now() < until, format!("qa_{key} expected {expected}, got {}", state.value))?;
        }
    }
}

fn fire(game: &mut Game, id: &str) -> Played<()> {
    game.ask_as_game(&ScriptRequest::FireEvent { scope: Scope::Country(FRA), id: id.into() })
}

impl TypedScenario for CustomEffects {
    type Record = Record;

    fn name(&self) -> &'static str {
        "custom-effects"
    }
    fn about(&self) -> &'static str {
        "Lua effects at session start, script expansion, target checks, ordering across mods and queue limits"
    }
    fn build(&self, _: &Parameters) -> Build {
        Build::Player
    }
    fn minutes(&self) -> u32 {
        8
    }
    fn parameters(&self) -> &'static [Parameter] {
        &[Parameter {
            name: "compare",
            default: "false",
            about: "time vanilla flags with and without registered effects in four alternating starts (use --exclusive)",
        }]
    }
    fn mods(&self, _: &Parameters) -> Vec<PathBuf> {
        let mods = crate::repo().join("xtask/src/scenario/mods");
        vec![mods.join("qa-effects-control"), mods.join("qa-effects"), mods.join("qa-effects-peer")]
    }

    fn play_record(&self, game: &mut Game, parameters: &Parameters, record: &mut Record) -> Played<()> {
        if parameters.flag("compare")? {
            for enabled in [false, true, false, true] {
                let mut mods = TypedScenario::mods(self, parameters);
                if !enabled {
                    mods.truncate(1);
                }
                game.mods(mods);
                game.restart()?;
                let _: Session = game.ask(&MenuRequest::Start { country: Some(FRA) })?;
                fire(game, "qaflags.1")?;
                let begin = Instant::now();
                for _ in 0..32 {
                    fire(game, "qaflags.1")?;
                }
                record.flags_ms.push(begin.elapsed().as_millis());
                record.expect(game, "rounds", 33)?;
                if enabled {
                    record.expect(game, "started", 1)?;
                }
            }
        } else {
            let _: Session = game.ask(&MenuRequest::Start { country: Some(FRA) })?;
        }
        for key in ["before", "after", "started"] {
            record.expect(game, key, 1)?;
        }
        fire(game, "qaeffects.1")?;
        record.expect(game, "sequence", 12345)?;
        for key in ["deferred", "left", "right", "valid"] {
            record.expect(game, key, 1)?;
        }
        record.expect(game, "granted", 37)?;
        let begin = Instant::now();
        fire(game, "qaeffects.3")?;
        record.expect(game, "ticks", 4096)?;
        record.batch_ms = begin.elapsed().as_millis();
        let user = game.user()?;
        let log = super::logs::Mark::default().messages(&user.core_log(), eu4_harmony_logging::CORE);
        for expected in ["dropped 1 calls above the pending limit", "skipped expanded qa_grant", "malformed or nested conditional in effect arguments"] {
            game.check(log.iter().any(|line| line.contains(expected)), format!("missing diagnostic: {expected}"))?;
        }
        for expected in [11, 21] {
            game.autosave_and_load()?;
            record.loads += 1;
            record.expect(game, "started", expected)?;
            record.expect(game, "sequence", 12345)?;
        }
        Ok(())
    }

    fn report_record(&self, record: &Record) -> Vec<String> {
        let mut lines = vec![format!(
            "{} variable checks, {} loads. The 4096-call batch took {} ms including remote control.",
            record.checks, record.loads, record.batch_ms
        )];
        if !record.flags_ms.is_empty() {
            lines.push(format!("32 vanilla events of 4096 flags each, including remote control (off, on, off, on) in ms: {:?}", record.flags_ms));
        }
        lines
    }
}
