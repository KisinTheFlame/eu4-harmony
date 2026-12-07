//! `quarantine`: use-after-free gate for all native repairs (`core/repairs/src/`)
//! on the developer build with `[heap-census] enabled = true` and
//! `memory.quarantine` enabled.
//!
//! Exercises session resets, in-game loads, `supporters` subject teardown, and
//! reformation-center replacement while every block freed by a repair is
//! poisoned with `0xdd` and periodically checked for post-free writes. Any
//! UAF read faults immediately; any UAF write fails `written.is_empty()`.
use super::{text, Build, Game, Parameter, Parameters, Played, Scenario};
use eu4_harmony_remote::{
    memory::{MemoryRequest, Quarantine as QuarantineReport},
    menu::MenuRequest,
    questions::{Question, QuestionRequest},
    session::Session,
    time::TimeRequest,
    CountryTag,
};
use serde_json::{json, Value};
use std::{path::PathBuf, time::Duration};

pub struct Quarantine;

impl Scenario for Quarantine {
    fn name(&self) -> &'static str {
        "quarantine"
    }

    fn about(&self) -> &'static str {
        "repairs UAF gate: poisons blocks freed by native repairs with 0xdd across session resets and targeted repairs, asserting zero post-free writes"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Dev
    }

    fn options(&self, _: &Parameters) -> Option<String> {
        Some("[heap-census]\nenabled = true\n".into())
    }

    fn minutes(&self) -> u32 {
        4
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[
            Parameter { name: "first_save", default: "test-regular-1444", about: "first save loaded under quarantine" },
            Parameter { name: "second_save", default: "test-中文-1444", about: "second save loaded in-game under quarantine" },
        ]
    }

    fn saves(&self, parameters: &Parameters) -> Vec<String> {
        vec![parameters.text("first_save"), parameters.text("second_save")]
    }

    fn mods(&self, _: &Parameters) -> Vec<PathBuf> {
        vec![crate::repo().join("xtask/src/scenario/mods/qa-repairs")]
    }

    fn play(&self, game: &mut Game, parameters: &Parameters, record: &mut Value) -> Played<()> {
        let first = crate::saves::save_name(&parameters.text("first_save"));
        let second = crate::saves::save_name(&parameters.text("second_save"));

        let armed: QuarantineReport = game.ask(&MemoryRequest::Quarantine { on: Some(true) })?;
        game.check(armed.on, "memory.quarantine failed to turn on")?;

        // 1. Session transitions + world resets under quarantine.
        let _: Session = game.ask(&MenuRequest::Load { save: first })?;
        game.run(10)?;
        let _: Session = game.ask(&MenuRequest::Load { save: second })?;
        game.run(10)?;
        game.return_to_menu()?;

        // 2. Targeted gameplay repairs under quarantine: `supporters` teardown
        // (Orleans with 3 independence supporters released) + reformation center.
        let _: Session = game.ask(&MenuRequest::Start { country: Some(CountryTag(*b"FRA")) })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        answer_questions(game)?;
        game.console("event qa_repairs.4")?;
        std::thread::sleep(Duration::from_millis(250));
        answer_questions(game)?;
        game.run(15)?;
        let _ = game.autosave_and_load()?;
        game.run(10)?;
        game.return_to_menu()?;

        // 3. One more fresh session & return so deferred `waiting` repair frees
        // settle and are checked by the quarantine scanner.
        let _: Session = game.ask(&MenuRequest::Start { country: Some(CountryTag(*b"FRA")) })?;
        game.run(5)?;
        game.return_to_menu()?;
        std::thread::sleep(Duration::from_secs(3));

        let final_report: QuarantineReport = game.ask(&MemoryRequest::Quarantine { on: Some(false) })?;
        let total_kept = final_report.blocks + final_report.freed;
        *record = json!({
            "checks": final_report.checks,
            "blocks_remaining": final_report.blocks,
            "blocks_recycled": final_report.freed,
            "total_kept_blocks": total_kept,
            "bytes": final_report.bytes,
            "repairs": final_report.repairs.iter().map(|r| json!({ "repair": r.repair, "blocks": r.blocks, "bytes": r.bytes })).collect::<Vec<_>>(),
            "written": final_report.written,
        });

        game.check(final_report.checks > 0, "quarantine performed zero pattern scans")?;
        game.check(total_kept > 0 && !final_report.repairs.is_empty(), format!("quarantine captured zero blocks from repairs: {final_report:?}"))?;
        game.check(final_report.written.is_empty(), format!("use-after-free writes detected on quarantined repair blocks: {:?}", final_report.written))
    }

    fn report(&self, record: &Value) -> Vec<String> {
        let repairs_count = record["repairs"].as_array().map_or(0, Vec::len);
        let written_count = record["written"].as_array().map_or(0, Vec::len);
        vec![
            "### Repairs UAF quarantine".into(),
            String::new(),
            format!(
                "Scans: {}. Quarantined blocks: {} across {} repair(s). Post-free writes (UAF): {}.",
                text(&record["checks"]),
                text(&record["total_kept_blocks"]),
                repairs_count,
                written_count,
            ),
        ]
    }
}

fn answer_questions(game: &mut Game) -> Played<()> {
    let questions: Vec<Question> = game.ask(&QuestionRequest::List {})?;
    for q in questions {
        if let Some(first) = q.options.first() {
            let () = game.ask(&QuestionRequest::Answer { question: q.id, option: first.option })?;
        }
    }
    Ok(())
}
