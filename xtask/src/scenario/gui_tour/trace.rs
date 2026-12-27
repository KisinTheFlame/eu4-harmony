//! Publication receipts and native command evidence from a single process.
use super::super::{
    command_log::{Log, Mode, SEED},
    logs::Mark,
    Game, Played, Stop,
};
use eu4_harmony_logging::CORE;
use std::collections::BTreeMap;

pub(crate) fn options(mode: Mode, types: &[&str]) -> String {
    let mut s = String::from("[command-log]\nenabled = true\n");
    if !types.is_empty() {
        s.push_str(&format!("types = {types:?}\n"));
    }
    if !matches!(mode, Mode::Main) {
        s.push_str("[thread-boundary]\nenabled = true\n");
    }
    s.push_str("[test-switches]\n");
    if matches!(mode, Mode::Main) {
        s.push_str("game-paths = [\"drawing-thread\"]\n");
    }
    s
}

/// None retains the standard day trace, an empty slice selects every command.
pub(crate) fn start(game: &mut Game, mode: Mode, types: Option<&[&str]>) -> Played<Mark> {
    let Some(types) = types else { return mode.start(game) };
    let mark = Mark::of(&game.user()?);
    game.options(Some(options(mode, types)));
    game.restart_with_seed(Some(SEED))?;
    Ok(mark)
}

pub(crate) fn finish(game: &mut Game, mode: Mode, mark: Mark, min_commands: usize) -> Played<Log> {
    let user = game.user()?;
    let log = mode.finish(game, mark.clone())?;
    let messages = mark.messages(&user.core_log(), CORE);
    let trace = PublicationTrace::parse(&messages);
    trace.audit(mode, &messages, min_commands).map_err(Stop::Failed)?;
    Ok(log)
}

pub(crate) fn stream(log: &Log, expected_ticks: usize) -> Played<Vec<String>> {
    let mut ticks = vec![];
    let mut saves = 0;
    for (index, c) in log.commands.iter().enumerate() {
        if c.tid != log.owner {
            return Err(Stop::Failed(format!("expected thread {}, got {} for {}", log.owner, c.tid, c.text)));
        }
        match c.kind.as_str() {
            "daily_tick" => ticks.push(index),
            "autosave" | "save" | "save_game" => saves += 1,
            _ => {}
        }
    }
    if ticks.len() != expected_ticks || saves > 1 {
        return Err(Stop::Failed(format!("expected {expected_ticks} ticks and at most one save, got ticks at {ticks:?}, saves={saves}")));
    }
    Ok(log.commands.iter().map(|c| c.text.clone()).collect())
}

pub(crate) fn player_command(text: &str, tag: &str) -> bool {
    text.split_ascii_whitespace().any(|s| s == "sender=1")
        && text.split_ascii_whitespace().any(|s| {
            s.split_once('=')
                .is_some_and(|(key, value)| matches!(key, "actor" | "country" | "dummy" | "from" | "player" | "tag") && value.trim_matches('"') == tag)
        })
}

/// 0xc7c40 writes FROM, the name, ROOT and the province under the same
/// key. Searching the whole payload for a tag would also match the target.
pub(crate) fn country_button(text: &str, actor: &str, button: &str, target: &str) -> bool {
    let mut values = text.split_ascii_whitespace().filter_map(|token| token.strip_prefix("dummy=")).map(|s| s.trim_matches('"'));
    player_command(text, actor) && values.next() == Some(actor) && values.next() == Some(button) && values.next() == Some(target) && values.next() == Some("-1")
}

#[derive(Default, Debug)]
struct Ticket {
    admitted: Option<usize>,
    posted: Option<usize>,
    terminals: Vec<(usize, String)>,
    postponements: u32,
    orig: Option<usize>,
    incoming: Option<usize>,
    exec: Option<usize>,
    orig_destroyed: bool,
    incoming_destroyed: bool,
    exec_destroyed: bool,
    invalid: bool,
}

fn parse_destroyed_val(v: &str) -> Option<bool> {
    match v {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")).map_or_else(|| v.parse::<u64>(), |hex| u64::from_str_radix(hex, 16)).ok().map(|n| n != 0),
    }
}

impl Ticket {
    fn set_destroyed(&mut self, value: bool) {
        self.orig_destroyed = value;
        self.incoming_destroyed = value;
        self.exec_destroyed = value;
    }

    fn observe(&mut self, line: usize, fields: &Fields) {
        let status = fields.get(&["status"]).unwrap_or_default();
        match status {
            "queued" | "admitted" => {
                self.admitted.get_or_insert(line);
            }
            "posted" => {
                self.posted.get_or_insert(line);
            }
            "executed" | "rejected" | "revoked" | "discarded" | "settled" => {
                let outcome = if status == "settled" { fields.get(&["outcome"]).unwrap_or_default() } else { status };
                self.invalid |= !matches!(outcome, "executed" | "rejected" | "revoked" | "discarded");
                self.terminals.push((line, outcome.into()));
            }
            "postponed" => self.postponements = self.postponements.saturating_add(1),
            _ => {}
        }
        if let Some(count) = fields.get(&["postponements", "postponed_count", "postponed"]).and_then(|n| n.parse().ok()) {
            self.postponements = count;
        }
        for (dst, names) in [
            (&mut self.orig, &["orig", "orig_cmd", "original", "submitted_cmd"][..]),
            (&mut self.incoming, &["incoming", "incoming_cmd", "queued_cmd", "session_cmd"]),
            (&mut self.exec, &["exec", "exec_cmd", "executed_cmd", "dispatched_cmd"]),
        ] {
            if let Some(s) = fields.get(names) {
                let value = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).map_or_else(|| s.parse(), |v| usize::from_str_radix(v, 16));
                match value {
                    Ok(0) => {}
                    Ok(n) => *dst = Some(n),
                    Err(_) => self.invalid = true,
                }
            }
        }
        if status == "destroyed" || fields.get(&["phase"]) == Some("destroyed") {
            self.set_destroyed(true);
        }
        for &(key, value) in &fields.0 {
            let field = match key {
                "destroyed" | "all_destroyed" => None,
                "orig_destroyed" => Some(&mut self.orig_destroyed),
                "incoming_destroyed" => Some(&mut self.incoming_destroyed),
                "exec_destroyed" => Some(&mut self.exec_destroyed),
                _ => continue,
            };
            let Some(value) = parse_destroyed_val(value) else {
                self.invalid = true;
                continue;
            };
            if let Some(field) = field {
                *field = value;
            } else {
                self.set_destroyed(value);
            }
        }
    }
}

struct Fields<'a>(Vec<(&'a str, &'a str)>);
impl<'a> Fields<'a> {
    fn new(line: &'a str) -> Self {
        Self(line.split_ascii_whitespace().filter_map(|s| s.trim_end_matches([',', ';']).split_once('=')).collect())
    }
    fn get(&self, keys: &[&str]) -> Option<&'a str> {
        self.0.iter().find(|(k, _)| keys.contains(k)).map(|(_, v)| *v)
    }
    fn number(&self, keys: &[&str]) -> Option<u64> {
        self.get(keys)?.parse().ok()
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Root {
    session: Option<u64>,
    incarnation: Option<u64>,
    viewer: Option<u64>,
    revision: Option<u64>,
}
fn merge(field: &mut Option<u64>, value: Option<u64>) -> bool {
    if let Some(value) = value {
        return field.replace(value).is_none_or(|old| old == value);
    }
    true
}
impl Root {
    fn combine(&mut self, r: Self) -> bool {
        merge(&mut self.session, r.session)
            && merge(&mut self.incarnation, r.incarnation)
            && merge(&mut self.viewer, r.viewer)
            && merge(&mut self.revision, r.revision)
    }
    fn read(fields: &Fields) -> Option<Self> {
        let mut root = Self::default();
        for &(key, value) in &fields.0 {
            let key = key.rsplit(['.', '_']).next()?;
            let compatible = match key {
                "root" => {
                    let mut parts = value.split(':');
                    let mut next = || parts.next()?.parse().ok();
                    let other = Self { session: Some(next()?), incarnation: Some(next()?), viewer: Some(next()?), revision: Some(next()?) };
                    parts.next().is_none() && root.combine(other)
                }
                "session" => merge(&mut root.session, Some(value.parse().ok()?)),
                "incarnation" => merge(&mut root.incarnation, Some(value.parse().ok()?)),
                "viewer" => merge(&mut root.viewer, Some(value.parse().ok()?)),
                "revision" => merge(&mut root.revision, Some(value.parse().ok()?)),
                _ => true,
            };
            if !compatible {
                return None;
            }
        }
        Some(root)
    }
}

#[derive(Default, Debug)]
pub(crate) struct PublicationTrace {
    tickets: BTreeMap<u64, Ticket>,
    malformed: Option<String>,
    mixed: Option<String>,
    expenses: Option<u64>,
    fallbacks: Option<u64>,
    war_taxes: Option<u64>,
    scripted: Option<u64>,
    observations: Option<u64>,
    pub captures: Option<u64>,
    pub capture_us: Option<u64>,
    pub capture_bytes: Option<u64>,
    pub refusals: usize,
    pub custom_button_refusals: usize,
    pub roots_observed: usize,
    pub invalidations: usize,
}
fn maximum(field: &mut Option<u64>, value: Option<u64>) {
    *field = (*field).max(value);
}

fn invalidation(s: &str) -> bool {
    s.contains("rejected stale gui binding")
        || (s.contains("gui binding") && ["mismatch", "stale", "invalid", "reject", "cancel", "revok", "discard"].iter().any(|v| s.contains(v)))
        || ["binding mismatch", "binding_mismatch", "stale binding", "stale_binding", "press cancelled", "binding invalidated"].iter().any(|k| s.contains(k))
}

impl PublicationTrace {
    pub fn parse(messages: &[String]) -> Self {
        let mut trace = Self::default();
        let mut turns = BTreeMap::<u64, Root>::new();
        let mut previous = Root::default();
        for (index, line) in messages.iter().enumerate() {
            let lower = line.to_ascii_lowercase();
            if lower.contains("input_refused") && lower.contains("kind=custom_button") && lower.contains("reason=full") {
                trace.custom_button_refusals += 1;
            }
            if ["input_refused", "submitrefusal::full", "refusal=full", "capacityexceeded"].iter().any(|s| lower.contains(s)) {
                trace.refusals += 1;
            }
            if invalidation(&lower) {
                trace.invalidations += 1;
            }
            if ["viewer switch", "viewer_switch", "viewer changed", "viewer_changed", "world reset", "world_reset", "in-game load", "session started"]
                .iter()
                .any(|s| lower.contains(s))
            {
                previous = Root::default();
                turns.clear();
            }
            let Some(event) = line.strip_prefix("publication:").or_else(|| line.strip_prefix("tracking:")).map(str::trim_start) else { continue };
            let f = Fields::new(event);
            let ticket = f.get(&["order"]).or_else(|| f.get(&["ticket"])).or_else(|| {
                if event.starts_with("order ") || event.starts_with("ticket ") {
                    f.get(&["id"])
                } else {
                    None
                }
            });
            if let Some(id) = ticket {
                if let Ok(id) = id.parse() {
                    trace.tickets.entry(id).or_default().observe(index, &f);
                } else {
                    trace.malformed = Some(line.clone());
                }
            }
            if event.starts_with("sim_summary") {
                maximum(&mut trace.expenses, f.number(&["replacements_expenses", "expense_replacements"]));
                maximum(&mut trace.fallbacks, f.number(&["uninitialized_expense_fallbacks", "uninitialized_fallbacks"]));
                maximum(&mut trace.observations, f.number(&["observations_expenses"]));
            }
            if event.starts_with("gui_replacements") {
                maximum(&mut trace.war_taxes, f.number(&["war_taxes", "war_taxes_replacements"]));
                maximum(&mut trace.scripted, f.number(&["scripted", "scripted_replacements"]));
            }
            maximum(&mut trace.captures, f.number(&["captures"]));
            maximum(
                &mut trace.capture_us,
                f.number(&["capture_us", "capture_time_us"]).or_else(|| {
                    let ms = f.get(&["capture_ms"])?.parse::<f64>().ok()?;
                    (ms.is_finite() && ms >= 0.).then(|| (ms * 1000.).round() as u64)
                }),
            );
            maximum(&mut trace.capture_bytes, f.number(&["capture_bytes", "variable_bytes"]));
            let Some(root) = Root::read(&f) else {
                trace.mixed = Some(line.clone());
                continue;
            };
            if root == Root::default() {
                continue;
            }
            trace.roots_observed += 1;
            let same_turn = f.number(&["publication_seq", "seq"]).is_none_or(|seq| turns.entry(seq).or_default().combine(root));
            let monotone = previous.revision.zip(root.revision).is_none_or(|(a, b)| a <= b);
            if root.revision.is_some() {
                previous.revision = None;
            }
            if !same_turn || !monotone || !previous.combine(root) {
                trace.mixed = Some(line.clone());
            }
        }
        trace
    }

    pub fn verify_all_tickets_settled(&self) -> Result<(), String> {
        if let Some(bad) = &self.malformed {
            return Err(format!("invalid ticket: {bad}"));
        }
        for (id, t) in &self.tickets {
            if t.invalid || t.terminals.len() != 1 || t.admitted.is_some_and(|at| at >= t.terminals[0].0) {
                return Err(format!("invalid ticket {id} or missing unique settlement: {t:?}"));
            }
        }
        Ok(())
    }
    pub fn verify_executed_command_objects(&self, min: usize) -> Result<(), String> {
        self.verify_all_tickets_settled()?;
        let mut count = 0;
        for (id, t) in &self.tickets {
            let tracked_command = t.posted.is_some() || [t.orig, t.incoming, t.exec].iter().any(Option::is_some);
            if t.terminals[0].1 != "executed" || !tracked_command {
                continue;
            }
            if t.orig.is_none() || t.incoming.is_none() || t.exec.is_none() || !t.orig_destroyed || !t.incoming_destroyed || !t.exec_destroyed {
                return Err(format!("incomplete command lifetime for ticket {id}: {t:?}"));
            }
            count += 1;
        }
        if count < min {
            return Err(format!("tracked {count} executed commands, expected at least {min}"));
        }
        Ok(())
    }
    pub fn verify_no_mixed_roots(&self) -> Result<(), String> {
        if let Some(line) = &self.mixed {
            return Err(format!("inconsistent publication root: {line}"));
        }
        Ok(())
    }
    pub fn verify_reference_zero_replacements(&self) -> Result<(), String> {
        if self.expenses != Some(0)
            || !self.observations.is_some_and(|n| n > 0)
            || (self.war_taxes.unwrap_or(0), self.scripted) != (0, Some(0))
            || !self.tickets.is_empty()
        {
            return Err(format!(
                "expected native expense observations and no replacements or tickets, got {:?} observations, {:?} expense, {:?} tax, {:?} script, {} tickets",
                self.observations,
                self.expenses,
                self.war_taxes,
                self.scripted,
                self.tickets.len()
            ));
        }
        Ok(())
    }
    pub fn verify_simulation_clean(&self, messages: &[String]) -> Result<(), String> {
        if self.fallbacks != Some(0) {
            return Err(format!("expected zero uninitialized expense fallbacks, got {:?}", self.fallbacks));
        }
        verify_messages(messages)
    }
    pub fn audit(&self, mode: Mode, messages: &[String], min: usize) -> Result<(), String> {
        match mode {
            Mode::Main => self.verify_reference_zero_replacements(),
            Mode::Simulation => {
                self.verify_simulation_clean(messages)?;
                self.verify_no_mixed_roots()?;
                if self.roots_observed == 0 {
                    return Err("no publication roots logged".into());
                }
                self.verify_executed_command_objects(min)
            }
        }
    }

    /// Check native posts, not the relative completion times of commands
    /// that the session can postpone independently.
    pub fn verify_drain(&self) -> Result<(), String> {
        self.verify_all_tickets_settled()?;
        let mut ordered: Vec<_> = self
            .tickets
            .iter()
            .filter(|(_, t)| t.terminals[0].1 == "executed" && (t.posted.is_some() || t.orig.is_some()))
            .map(|(id, t)| ((t.admitted.unwrap_or(usize::MAX), *id), *id, t))
            .collect();
        ordered.sort_by_key(|entry| entry.0);
        let mut previous = None;
        for (_, id, t) in &ordered {
            if let (Some(at), Some(post)) = (t.admitted, t.posted) {
                if post <= at {
                    return Err(format!("ticket {id} posted before admission: {t:?}"));
                }
            }
            if let Some(post) = t.posted {
                if post >= t.terminals[0].0 || previous.is_some_and(|prev| post <= prev) {
                    return Err(format!("out-of-sequence post for ticket {id}: {t:?}"));
                }
                previous = Some(post);
            }
        }
        if ordered.is_empty() {
            return Err("no tracked command drained".into());
        }
        self.verify_executed_command_objects(ordered.len())
    }

    pub fn verify_hold(&self, held: usize, resumed: usize, min: usize) -> Result<(), String> {
        self.verify_all_tickets_settled()?;
        let mut count = 0;
        for (id, t) in &self.tickets {
            let first_seen = t.admitted.or(t.posted).unwrap_or(t.terminals[0].0);
            if first_seen <= held {
                continue;
            }
            if t.posted.is_some_and(|post| post <= resumed) || t.terminals[0].0 <= resumed {
                return Err(format!("ticket {id} posted or settled before hold release: {t:?}"));
            }
            if t.terminals[0].1 != "executed" {
                return Err(format!("ticket {id} did not execute after release: {t:?}"));
            }
            if t.posted.is_some() || t.orig.is_some() {
                count += 1;
            }
        }
        if count < min {
            return Err(format!("only {count} tracked commands executed after the hold, expected at least {min}"));
        }
        self.verify_drain()
    }
}

pub(crate) fn verify_messages(messages: &[String]) -> Result<(), String> {
    for line in messages {
        if line.contains("thread-boundary: violation") {
            return Err(line.clone());
        }
        let s = line.to_ascii_lowercase();
        let cancelled = ["reject", "revok", "cancel", "discard"].iter().any(|k| s.contains(k));
        if ["l2 yields", "world loan", "borrowed world", "source=hidden", "hidden country page"].iter().any(|k| s.contains(k))
            || invalidation(&s) && (!cancelled || s.contains("status=executed"))
        {
            return Err(format!("unexpected interface access or stale execution: {line}"));
        }
    }
    Ok(())
}

pub(crate) fn parse_latest_country_expenses(text: &str, country: &str) -> Option<f64> {
    const START: &str = "START OF ECONOMY STATISTICS FOR ";
    let country = country.strip_prefix(START).unwrap_or(country);
    let matches_country = |s: &str| {
        let line = s.trim();
        line == country || line.strip_prefix(country).is_some_and(|rest| rest.starts_with(' ') || rest.starts_with(':'))
    };
    let block = text.split(START).skip(1).filter(|block| block.lines().next().is_some_and(matches_country)).last()?;
    let (body, _) = block.split_once("END OF ECONOMY STATISTICS")?;
    body.lines().find_map(|s| s.split_once("Expenses last month:"))?.1.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DrawingWindowStats {
    pub gui_fps: f64,
    pub native_fps: f64,
    pub inline: u64,
    pub skipped: u64,
    pub held: u64,
}
pub(crate) fn parse_drawing_window_stats(msg: &str) -> Option<DrawingWindowStats> {
    let (gui, rest) = msg.strip_prefix("drawing: ")?.split_once(" GUI fps + ")?;
    let (native, rest) = rest.split_once(" native fps")?;
    let (_, rest) = rest.split_once('(')?;
    let (stats, _) = rest.split_once(')')?;
    let count = |name| stats.split(',').find_map(|v| v.trim().strip_suffix(name)?.trim().parse().ok());
    let fps = |value: &str| value.trim().parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.);
    Some(DrawingWindowStats {
        gui_fps: fps(gui)?,
        native_fps: fps(native)?,
        inline: count(" inline")?,
        skipped: count(" skipped")?,
        held: count(" held").unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_logging::redact;

    fn redacted(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| redact(line)).collect()
    }

    fn parse(lines: &[&str]) -> PublicationTrace {
        PublicationTrace::parse(&redacted(lines))
    }

    #[test]
    fn redacted_legacy_ticket_is_malformed() {
        let trace = parse(&["publication: ticket=17 status=posted"]);
        assert!(trace.tickets.is_empty());
        assert_eq!(trace.malformed.as_deref(), Some("publication: ticket=[redacted] status=posted"));
    }

    #[test]
    fn drawing_window_stats_parses_optional_held_count() {
        let unified = "drawing: 133.1 GUI fps + 0.0 native fps + 0.0 inline fps (0 inline, 61 skipped); frame dt p50 7.0 / p95 8.5 / max 48.9 ms";
        assert_eq!(parse_drawing_window_stats(unified), Some(DrawingWindowStats { gui_fps: 133.1, native_fps: 0.0, inline: 0, skipped: 61, held: 0 }));
        let with_held = "drawing: 120.0 GUI fps + 20.5 native fps + 0.0 inline fps (0 inline, 12 skipped, 3 held); frame dt p50 7.0 ms";
        assert_eq!(parse_drawing_window_stats(with_held), Some(DrawingWindowStats { gui_fps: 120.0, native_fps: 20.5, inline: 0, skipped: 12, held: 3 }));
    }

    #[test]
    fn button_payload_distinguishes_actor_and_target() {
        let line = r#"sender=1 members={ dummy="FRA" dummy="qa_pub_action" dummy="ORL" dummy=-1 }"#;
        let payload = redact(line);
        assert!(country_button(&payload, "FRA", "qa_pub_action", "ORL"));
        assert!(!country_button(&payload, "ORL", "qa_pub_action", "FRA"));
        assert!(!country_button(&payload, "FRA", "qa_pub_action", "FRA"));
        assert!(!country_button(&redact(&line.replace("-1", "183")), "FRA", "qa_pub_action", "ORL"));
    }

    #[test]
    fn drain_preserves_posts_even_when_an_earlier_command_is_postponed() {
        let mut lines = [
            "publication: order=1 status=admitted",
            "publication: order=2 status=admitted",
            "publication: order=1 status=posted",
            "publication: order=2 status=posted",
            "publication: order=1 status=postponed",
            "tracking: order=2 orig=4 incoming=5 exec=6 status=executed destroyed=yes",
            "tracking: order=1 orig=1 incoming=2 exec=3 status=executed destroyed=yes",
        ];
        parse(&lines).verify_drain().unwrap();
        assert!(parse(&lines[..6]).verify_drain().is_err());
        lines.swap(2, 3);
        assert!(parse(&lines).verify_drain().is_err());
    }

    #[test]
    fn lifetime_uses_all_three_objects_and_exactly_one_settlement() {
        let lines = [
            "publication: order id=17, status=admitted; submitted_cmd=0x10",
            "tracking: queued_cmd=42; order=17 status=posted",
            "publication: status=postponed order=17 postponed_count=4",
            "tracking: order=17 dispatched_cmd=0xF",
            "publication: outcome=executed order=17 status=settled",
            "tracking: phase=destroyed order=17",
        ];
        let good = parse(&lines);
        good.verify_executed_command_objects(1).unwrap();
        assert_eq!(good.tickets[&17].postponements, 4);
        assert!(good.verify_executed_command_objects(2).is_err());
        for index in [0, 1, 3, 4, 5] {
            let mut bad = lines;
            bad[index] = "";
            assert!(parse(&bad).verify_executed_command_objects(1).is_err());
        }
        for extra in [
            "publication: order=17 status=executed",
            "tracking: order=17 status=revoked",
            "publication: order=18 status=queued",
            "publication: order=18 status=settled outcome=lost",
            "tracking: order=x",
        ] {
            let mut bad = lines.to_vec();
            bad.push(extra);
            assert!(parse(&bad).verify_all_tickets_settled().is_err());
        }
    }

    #[test]
    fn aliases_cover_destruction_and_non_command_receipts() {
        for destroyed in ["destroyed=yes", "all_destroyed=1", "orig_destroyed=0x10 incoming_destroyed=2 exec_destroyed=true", "status=destroyed"] {
            let t = parse(&[
                "publication: order=2 orig_cmd=1 incoming_cmd=1 exec_cmd=3 status=executed",
                &format!("tracking: order=2 {destroyed}"),
                "publication: order=1 status=executed",
                "publication: order=3 original=0x123 status=rejected",
                "publication: order=4 status=discarded",
                "publication: order=5 status=settled outcome=revoked",
            ]);
            t.verify_executed_command_objects(1).unwrap();
        }
        for fields in ["orig=0 incoming=2 exec=3", "orig=1 incoming=0 exec=3", "orig=1 incoming=2 exec=0x0", "orig=xyz incoming=2 exec=3"] {
            let line = format!("tracking: order=1 status=executed {fields} destroyed=true");
            assert!(parse(&[&line]).verify_executed_command_objects(1).is_err(), "accepted {fields}");
        }
        let sim_loop_format = [
            "publication: order=1 status=posted postponements=0 orig=0x1100 incoming=0x2200 exec=0x0 orig_destroyed=true incoming_destroyed=false exec_destroyed=false",
            "publication: order=2 status=rejected postponements=0 orig=0x0 incoming=0x0 exec=0x0 orig_destroyed=false incoming_destroyed=false exec_destroyed=false",
            "publication: order=1 status=executed postponements=1 orig=0x1100 incoming=0x2200 exec=0x3300 orig_destroyed=true incoming_destroyed=true exec_destroyed=true",
        ];
        let sim = parse(&sim_loop_format);
        sim.verify_executed_command_objects(1).unwrap();
        sim.verify_hold(0, 0, 1).is_err().then_some(()).unwrap();
        let held_trace =
            ["gui tour: held batch 7", "gui tour: captured 8 stops on batch 7", "gui tour: resumed batch 7", sim_loop_format[0], sim_loop_format[2]];
        parse(&held_trace).verify_hold(0, 2, 1).unwrap();
    }

    #[test]
    fn terminal_fields_override_earlier_destruction_for_each_object() {
        let posted = "publication: order=1 status=posted orig=1 incoming=2 exec=3 all_destroyed=yes";
        let end = "publication: order=1 status=executed orig_destroyed=true incoming_destroyed=true exec_destroyed=true";
        parse(&[posted, end]).verify_executed_command_objects(1).unwrap();
        for name in ["orig", "incoming", "exec"] {
            for value in ["false", "no", "0", "0x0", "unknown"] {
                let bad = end.replace(&format!("{name}_destroyed=true"), &format!("{name}_destroyed={value}"));
                assert!(parse(&[posted, &bad]).verify_executed_command_objects(1).is_err(), "{bad}");
            }
        }
        for fields in ["exec_destroyed=true", "orig_destroyed=yes exec_destroyed=1", "destroyed=no", "all_destroyed=bad destroyed=yes"] {
            let line = format!("tracking: order=1 status=executed orig=1 incoming=2 exec=3 {fields}");
            assert!(parse(&[&line]).verify_executed_command_objects(1).is_err(), "{fields}");
        }
    }

    #[test]
    fn gui_sequences_can_start_over_only_after_a_transition() {
        let summary = "publication: sim_summary replacements_expenses=3 uninitialized_expense_fallbacks=0 observations_expenses=9 captures=7 capture_us=0 capture_bytes=128";
        let first = "publication: gui_root seq=1 root=1:1:1:2";
        for (transition, next) in [
            ("publication: transition kind=viewer_switch", "publication: gui_root seq=1 root=1:1:2:1"),
            ("publication: transition kind=world_reset", "publication: gui_root seq=1 root=2:2:1:0"),
        ] {
            let empty = parse(&[summary, transition]);
            assert_eq!(empty.roots_observed, 0);
            empty.verify_no_mixed_roots().unwrap();
            assert_eq!(empty.audit(Mode::Simulation, &[], 0).unwrap_err(), "no publication roots logged");
            assert!(parse(&[first, next]).verify_no_mixed_roots().is_err());
            let trace = parse(&[summary, first, transition, next]);
            assert_eq!(trace.roots_observed, 2);
            assert_eq!((trace.captures, trace.capture_us, trace.capture_bytes), (Some(7), Some(0), Some(128)));
            trace.audit(Mode::Simulation, &[], 0).unwrap();
        }
    }

    #[test]
    fn rejected_binding_payload_is_not_an_execution() {
        let line = "drawing: rejected stale GUI binding owner=123 expected=Ready(...) lifetime=BindingLifetime(4)";
        assert_eq!(parse(&[line]).invalidations, 1);
        verify_messages(&redacted(&[line, &line.replace("...", "Executed")])).unwrap();
        assert!(verify_messages(&[redact(&format!("{line} status=executed"))]).is_err());
        assert!(verify_messages(&[redact("drawing: stale GUI binding")]).is_err());
        assert!(verify_messages(&["thread-boundary: violation kind=main_world".into()]).is_err());
        assert!(verify_messages(&["thread-boundary: unbound button activated name=test".into()]).is_ok());
    }

    #[test]
    fn roots_agree_within_events_across_turns_and_until_explicit_transitions() {
        let first = "publication: PureDemand seq=7 root=1:2:3:4";
        for next in [
            "publication: projection publication_seq=7 revision=5",
            "publication: HoverResolved root=1:2:3:5 demand_root=1:2:3:6",
            "publication: seq=8 session=1 incarnation=2 viewer=3 revision=2",
            "publication: seq=8 root=1:2:4:6",
            "publication: projection session=1 session=2",
            "publication: root=1:2:3",
            "publication: seq=8 root=1:3:3:5",
        ] {
            assert!(parse(&[first, next]).verify_no_mixed_roots().is_err(), "{next}");
        }
        parse(&[
            first,
            "publication: seq=8 session=1 incarnation=2 viewer=3 revision=5",
            "publication: viewer_switch",
            "publication: root=1:2:4:1",
            "publication: world_reset",
            "publication: seq=7 root=2:3:5:0",
        ])
        .verify_no_mixed_roots()
        .unwrap();
    }

    #[test]
    fn replacement_summaries_are_required_and_cannot_hide_earlier_failures() {
        let sim = "publication: sim_summary expense_replacements=0 uninitialized_fallbacks=0 observations_expenses=17";
        let gui = "publication: gui_replacements scripted_replacements=0 war_taxes_replacements=0";
        let good = parse(&[sim, gui]);
        good.verify_reference_zero_replacements().unwrap();
        parse(&[sim, "publication: gui_replacements scripted=0"]).verify_reference_zero_replacements().unwrap();
        assert_eq!(good.observations, Some(17));
        good.verify_simulation_clean(&redacted(&[
            "publication: GUI binding installed",
            "publication: GUI binding mismatch status=rejected",
            "press cancelled",
        ]))
        .unwrap();
        for bad in [
            "publication: gui_replacements scripted=1 war_taxes=0",
            "publication: gui_replacements scripted=0 war_taxes=5",
            "publication: sim_summary replacements_expenses=1",
        ] {
            assert!(parse(&[bad, sim, gui]).verify_reference_zero_replacements().is_err());
        }
        assert!(parse(&[sim]).verify_reference_zero_replacements().is_err());
        assert!(parse(&[gui]).verify_reference_zero_replacements().is_err());
        for summary in [
            "publication: sim_summary replacements_expenses=0 observations_expenses=0",
            "publication: sim_summary replacements_expenses=0",
            "publication: sim_summary observations_expenses=1",
        ] {
            assert!(parse(&[summary, gui]).verify_reference_zero_replacements().is_err());
        }
        assert!(parse(&[sim, gui, "publication: order=1 status=rejected orig=0x0"]).verify_reference_zero_replacements().is_err());
        assert!(parse(&[gui]).verify_simulation_clean(&[]).is_err());
        assert!(parse(&["publication: sim_summary uninitialized_expense_fallbacks=1", sim]).verify_simulation_clean(&[]).is_err());
        for bad in [
            "drawing: L2 yields 0",
            "world loan",
            "borrowed world",
            "source=hidden",
            "hidden country page",
            "GUI binding mismatch status=executed",
            "stale_binding",
        ] {
            assert!(good.verify_simulation_clean(&[redact(bad)]).is_err(), "{bad}");
        }
    }

    #[test]
    fn measures_capture_cost_refusals_and_invalidations_independently() {
        let t = parse(&[
            "publication: sim_summary captures=10 capture_ms=1.25 variable_bytes=77",
            "publication: capture_us=700 capture_bytes=88",
            "SubmitRefusal::Full",
            "publication: refusal=full",
            "CapacityExceeded",
            "publication: input_refused kind=custom_button reason=full",
            "publication: input_refused kind=war_taxes reason=full",
            "publication: input_refused kind=economy_sliders reason=full",
            "publication: input_refused kind=custom_button reason=closed",
            "publication: input_refused kind=custom_button reason=full",
            "press cancelled",
        ]);
        assert_eq!(t.captures, Some(10));
        assert_eq!(t.capture_us, Some(1250));
        assert_eq!(t.capture_bytes, Some(88));
        assert_eq!(t.refusals, 8);
        assert_eq!(t.custom_button_refusals, 2);
        assert_eq!(t.invalidations, 1);
    }

    #[test]
    fn economy_statistics_are_scoped_to_the_latest_matching_complete_block() {
        let console_block = |c: &str, date: &str, income: &str, n: &str| {
            format!(
                "[ConsoleCmdImpl.cpp:826]: START OF ECONOMY STATISTICS FOR {c} {date}:\n\
                 [ConsoleCmdImpl.cpp:837]: Income last month: {income}\n\
                 [ConsoleCmdImpl.cpp:838]: Expenses last month: {n}\n\
                 [ConsoleCmdImpl.cpp:855]: END OF ECONOMY STATISTICS\n"
            )
        };
        let bare_block = |c: &str, n: &str| format!("[date] START OF ECONOMY STATISTICS FOR {c}\n[date] Expenses last month: {n}\nEND OF ECONOMY STATISTICS\n");
        let expenses = |text: &str, name: &str| parse_latest_country_expenses(&text.split_inclusive('\n').map(redact).collect::<String>(), name);
        let bare = bare_block("England", "28.41");
        assert_eq!(expenses(&bare, "England"), Some(28.41));
        let text = bare
            + &console_block("England", "11 November 1444", "32.206", "19.197")
            + &console_block("England", "1 December 1444", "33.100", "31.560")
            + &console_block("France", "1 December 1444", "40.000", "9.000");
        for name in ["England", "START OF ECONOMY STATISTICS FOR England"] {
            assert_eq!(expenses(&text, name), Some(31.56));
        }
        assert_eq!(expenses(&text, "Eng"), None);
        for tail in [
            console_block("England", "1 January 1445", "33.100", "NaN"),
            bare_block("England", "bad"),
            "[ConsoleCmdImpl.cpp:826]: START OF ECONOMY STATISTICS FOR England 11 November 1444:\n[ConsoleCmdImpl.cpp:838]: Expenses last month: 4".into(),
        ] {
            assert_eq!(expenses(&(text.clone() + &tail), "England"), None);
        }
    }

    #[test]
    fn full_stream_checks_every_thread_and_tick_and_rejects_duplicate_saves() {
        use super::super::super::command_log::Command;
        let make = |kind: &str| Command { tid: 7, kind: kind.into(), text: redact(kind) };
        let mut log = Log { owner: 7, commands: vec![make("autosave"), make("daily_tick"), make("other")] };
        assert_eq!(stream(&log, 1).unwrap(), ["autosave", "daily_tick", "other"]);
        assert!(stream(&log, 0).is_err());
        log.commands[2].tid = 8;
        assert!(stream(&log, 1).is_err());
        log.commands[2] = make("save_game");
        assert!(stream(&log, 1).is_err());
        for mode in [Mode::Main, Mode::Simulation] {
            let s = options(mode, &[]);
            assert!(!s.contains("types"));
            assert_eq!(s.contains("drawing-thread"), matches!(mode, Mode::Main));
        }
        assert!(player_command(&redact("sender=1 actor=\"FRA\""), "FRA"));
        assert!(!player_command(&redact("sender=10 actor=\"FRA\""), "FRA"));
        assert!(!player_command(&redact("sender=1 target=\"FRA\""), "FRA"));
    }
}
