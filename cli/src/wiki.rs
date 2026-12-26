//! `eu4-harmony wiki`: the reference, made from the framework's own
//! descriptions (`eu4_harmony_remote` and `eu4_harmony_core_script`)
//! (ADR one-capability-catalogue). Topics nest: `wiki`, `wiki army`, `wiki army
//! move`.
use eu4_harmony_core_script::{Category, CATALOGUE};
use eu4_harmony_remote::{capabilities, groups, lua, prose, signals::SIGNALS, Capability, Code, Group, API_VERSION};
use std::fmt::Write as _;

/// The page for `topics`, or why there is none.
pub fn page(topics: &[String]) -> Result<String, String> {
    let words: Vec<&str> = topics.iter().flat_map(|t| t.split('.')).filter(|w| !w.is_empty()).collect();
    match words.as_slice() {
        [] => Ok(index()),
        ["remote"] => Ok(remote()),
        ["lua"] => Ok(lua_page()),
        ["manifest"] => Ok(manifest_page()),
        ["errors"] => Ok(errors()),
        ["signals"] => Ok(signals()),
        [group] => match groups().into_iter().find(|g| g.name == *group) {
            Some(g) => Ok(group_page(&g)),
            None => Err(format!("no topic {group}; eu4-harmony wiki lists them")),
        },
        [group, rest @ ..] => {
            if let ("script", [topic, path @ ..]) = (*group, rest) {
                if let Some(category) = CATALOGUE.iter().find(|c| c.topic == *topic) {
                    return script_page(category, path);
                }
            }
            let name = format!("{group}.{}", rest.join("."));
            match capabilities().into_iter().find(|c| c.name() == name) {
                Some(c) => Ok(capability_page(&c)),
                None => Err(format!("no capability {name}; eu4-harmony wiki {group} lists the group's")),
            }
        }
    }
}

fn group_description(group: &Group) -> String {
    if group.name == "script" {
        "On actions, flags, variables and events.".to_owned()
    } else {
        prose(group.about)
    }
}

fn index() -> String {
    let mut text = format!(
        "\
eu4-harmony wiki: the reference for capability catalogue {API_VERSION}

usage: eu4-harmony wiki [<topic>...]

topics:
  lua       what a mod's Lua has: handlers, globals, the sandbox
  manifest  eu4-harmony/manifest.toml, and the permissions it declares
  remote    how a remote client plays a game, and the command line's exit codes
  errors    the codes a failed capability answers
  signals   what extensions hear and remote control numbers, and reading them

capability groups (eu4-harmony wiki <group>, then <group> <capability>):
"
    );
    let width = groups().iter().map(|g| g.name.len()).max().unwrap_or(0) + 2;
    for g in groups() {
        let _ = writeln!(text, "  {:<width$}{}", g.name, group_description(&g));
    }
    text
}

/// A group's capabilities; a capability the group's name alone names (such
/// as `screenshot`) has its whole page first.
fn group_page(group: &Group) -> String {
    let (unnamed, named): (Vec<_>, Vec<_>) = capabilities().into_iter().filter(|c| c.group == group.name).partition(|c| c.action.is_empty());
    let mut text = match unnamed.first() {
        Some(c) if named.is_empty() => return capability_page(c),
        Some(c) => format!("{}\n", capability_page(c)),
        None => format!("{}: {}\n\n", group.name, group_description(group)),
    };
    for c in named {
        let side = match (c.extensions, c.as_game) {
            (false, _) => "  (remote control only)",
            (true, true) => "  (as the game)",
            (true, false) => "",
        };
        let _ = writeln!(text, "  {}{side}", c.name());
        let _ = writeln!(text, "      {}", first_sentence(c.about));
    }
    if group.name == "script" {
        text.push_str("\nHarmony adds these on actions to Paradox script. No Lua or manifest is needed.\n");
        for category in CATALOGUE {
            let _ = writeln!(text, "  eu4-harmony wiki script {}    {} in {}", category.topic, category.title, category.files);
        }
    }
    text
}

fn script_page(category: &Category, rest: &[&str]) -> Result<String, String> {
    let command = format!("eu4-harmony wiki script {}", category.topic);
    if rest.is_empty() {
        let mut text = format!("{} in {}\n\n", category.title, category.files);
        let width = category.entries.iter().map(|e| e.name.len()).max().unwrap_or(0) + 2;
        for entry in category.entries {
            let _ = writeln!(text, "  {:<width$}{}", entry.name, entry.summary);
        }
        let _ = writeln!(text, "\nFor scopes and an example, run {command} <name>.");
        return Ok(text);
    }
    let name = rest.join(".");
    let Some(entry) = category.entries.iter().find(|entry| entry.name == name) else {
        return Err(format!("Unknown script entry {name}. Run {command} to list available entries."));
    };
    let mut text = format!("{}\n\n{}\n{}\n\n", entry.name, entry.summary, entry.details);
    for scope in entry.scopes {
        let _ = writeln!(text, "  {} ({})    {}", scope.name, scope.kind, scope.role);
    }
    let _ = writeln!(text, "\nExample for {}\n\n{} = {{", category.files, entry.name);
    for line in entry.example_body.lines() {
        let _ = writeln!(text, "    {line}");
    }
    text.push_str("}\n");
    Ok(text)
}

/// One capability: what it does, how it is called from Lua and from the
/// command line, its arguments and its result.
pub fn capability_page(c: &Capability) -> String {
    let mut text = format!("{}\n\n{}\n", c.name(), prose(c.about));
    let _ = writeln!(text, "{}", if c.in_game { "Only while a game is going on." } else { "In the main menu too." });
    if c.country {
        let _ = writeln!(
            text,
            "It acts as a country: the one the player plays, or in observe mode the country in view; with none in view it fails with no_country."
        );
    }
    if c.as_country {
        let _ = writeln!(
            text,
            "Supports acting as a specific country: in Lua via game.as(\"TAG\").{}, or on the command line with --as-game --as-country TAG (\"as\": \"game\", \"as_country\": \"TAG\" on the pipe).",
            c.name()
        );
    }
    if c.as_game {
        let _ = writeln!(
            text,
            "It does or reads what no player could: a remote client asks for it as the game (--as-game); a request as the player fails with as_the_game."
        );
    }
    let _ = writeln!(text, "\ncalled:");
    if c.extensions {
        let _ = writeln!(text, "  Lua:          {}", lua_call(c));
    }
    let as_game = if c.as_game { "--as-game " } else { "" };
    let _ = writeln!(text, "  command line: eu4-harmony game {as_game}{}", command(c));
    if !c.extensions {
        let _ = writeln!(text, "  Remote control only.");
    }
    if !c.args.is_empty() {
        let _ = writeln!(text, "\narguments:");
        for arg in c.args {
            let optional = if arg.optional { ", optional" } else { "" };
            let _ = writeln!(text, "  {} ({}{optional}): {}", arg.name, arg.kind.name(), prose(arg.about));
        }
    }
    let _ = writeln!(text, "\nresult: {}", c.result);
    text
}

/// How Lua calls it: the required arguments in order, the optional ones in
/// a table last.
fn lua_call(c: &Capability) -> String {
    let mut args: Vec<String> = c.args.iter().filter(|a| !a.optional).map(|a| a.name.to_string()).collect();
    let optional: Vec<String> = c.args.iter().filter(|a| a.optional).map(|a| format!("{} = ...", a.name)).collect();
    if !optional.is_empty() {
        args.push(format!("{{ {} }}", optional.join(", ")));
    }
    // Texts are not the game's state: Lua has them as the global `text`.
    let owner = if c.group == "text" { "" } else { "game." };
    format!("{owner}{}.{}({})", c.group, c.action, args.join(", "))
}

/// How the command line names it, with its arguments.
fn command(c: &Capability) -> String {
    let signature = crate::game::signature(c);
    let space = if signature.is_empty() { "" } else { " " };
    format!("{}{space}{signature}", c.name().replace('.', " "))
}

fn first_sentence(about: &str) -> String {
    let text = prose(about);
    match text.find(". ") {
        Some(end) => text[..=end].to_string(),
        None => text,
    }
}

/// What a mod's Lua has besides the capabilities.
fn lua_page() -> String {
    let mut text = String::from(
        "\
lua: what a mod's Lua has

main.lua runs once, at startup, and returns a table of handlers, one for
each signal the mod hears. Each handler call runs as a task, which may wait
for an answer (a function marked \"waits\") while the game goes on; game, the
same table every time, reaches the capabilities as game.<group>.<name>(...)
(eu4-harmony wiki <group>) only while a handler or a task runs, and
game.as(\"TAG\").<group>.<name>(...) runs supported country capabilities as
that country instead of the player's. A capability or function that fails as
the game or the system may make it fail returns nil, err; one called wrongly
raises an error, which ends the handler's call, is logged, and the mod is
called again with the next signal.

Custom effects (experimental)

  return { effects = {
    my_effect = function(game, value, scope) log(scope.country, value) end,
    my_reward = {
      args = { target = \"country\", amount = \"number\", notify = \"boolean?\", places = { \"province\" } },
      run = function(game, args, scope)
        log(args.target, args.amount, args.notify, args.places[1])
      end,
    },
  } }

Use a lowercase ASCII letter first, then lowercase letters, digits or
underscores, up to 127 characters. Use a prefix unique to your mod. A name
already registered by another extension prevents the later extension from
loading. Extension reload can replace functions. Changing effect names,
argument types, scope requirements, constraints, defaults, tooltip keys
or bindings takes a restart.

To restrict an effect to the current scope, add scope = \"country\" or
scope = \"province\" beside args. A province with an owner is a province
scope. Omit scope to accept either. ROOT and FROM do not change this check.

  give_reward = {
    scope = \"country\",
    args = {
      amount = { type = \"number\", min = 0, max = 10000, default = 10 },
      notify = { type = \"boolean\", default = true },
      category = { type = \"enum\", values = { \"gold\", \"silver\" }, default = \"gold\" },
      bonus = { type = \"block\", optional = true, fields = { rank = \"integer\" } },
      ports = { type = \"list\", optional = true, items = \"province\" },
    },
    run = function(game, args, scope) log(scope.country, args.amount) end,
  }

Bounds on integer and number are inclusive. Enum values are unique,
case-sensitive strings. Defaults apply to omitted named scalars in both Lua
and tooltip text, including false (no). An explicit invalid value is an error.
An optional block or list is nil when omitted. Nested defaults apply only
inside a supplied block. Keep the short form for unconstrained scalars.

In a running game, use .txt files directly under these folders of the
same unpacked mod. Only the file that wins in the playset is edited.

  events/                  country or province event immediate, option, after
  decisions/               country decision effect
  missions/                mission effect
  common/on_actions/       direct effects of an on action
  common/scripted_effects/ body of a scripted effect

Built-in script keywords and names defined in the active scripted effect
files take precedence, ignoring ASCII case. Harmony logs the conflict and
leaves those statements to the game. If the name check fails, all statements
stay unchanged. The dynamic country flag prefix __eu4h_effect_ is reserved.
In a scripted effect, use $PARAMETER$ in scalar arguments, named fields
and list items. For example, in common/scripted_effects/rewards.txt:

  grant_reward = {
    my_effect = $AMOUNT$
    my_reward = {
      target = $WHO$ amount = $AMOUNT$ notify = yes places = { $PORT$ }
    }
  }

  # In an event's immediate block
  grant_reward = { WHO = ROOT AMOUNT = 10 PORT = 183 }

Keep the Lua effect name fixed. The game selects conditional blocks and
substitutes its case-sensitive parameters for each use. Harmony checks the
result against the declaration before queuing that statement. Scope
references still resolve when the effect runs. A missing parameter gives
empty text under the game's rules. Use a conditional block to omit a field.
Use [[SHOW]notify = yes] or [[!SHOW]notify = no] for presence or absence.
Keep these blocks separate. Nested conditions are unsupported. An invalid
argument block skips that call. An invalid enclosing condition can skip
its whole guarded range, through the enclosing brace if unclosed.
The prefix __eu4h_param_ is reserved for this step.

Bound tooltips follow calls through scripted effects in the same mod,
including across files. Each layer can rename parameters, pass constants
and select optional arguments with [[ARG] ... ] or [[!ARG] ... ].

  # In common/scripted_effects/rewards.txt, alongside grant_reward
  pay_port = {
    grant_reward = { WHO = $RECIPIENT$ AMOUNT = $GOLD$ PORT = 183 }
  }
  pay_ally = {
    pay_port = { RECIPIENT = FROM GOLD = $VALUE$ }
  }

  # In an event's immediate block
  pay_ally = { VALUE = 25 }

The preview for my_reward uses FROM, 25 and 183. Use fixed effect names
and start with concrete scalar arguments in a supported file. Localisation
loads first. Harmony follows up to 32 scripted effects per chain and skips
cycles. Calls the preview cannot resolve can still run without a bound
description. Static tooltip keys need no preview.

For a visible description, add tooltip = \"MY_REWARD_TT\" beside args
and run. Supply that key in eu4-harmony/localisation/ (up to 127 ASCII
letters, digits, underscores, periods or hyphens). The game displays its
custom_tooltip wherever it shows effect descriptions. Viewing the tooltip
does not run Lua. Omit the key to keep the effect hidden.

To fill a description from the arguments of each call, use this field
in my_reward instead of the bare key.

  tooltip = {
    key = \"MY_REWARD_TT\",
    values = { TARGET = \"target\", AMOUNT = \"amount\", PORT = \"places.1\" },
  },

  # In eu4-harmony/localisation/rewards_l_english.yml
  l_english:
   MY_REWARD_TT:0 \"Give $TARGET$ §G$AMOUNT$§! ducats at $PORT$.\"

Each placeholder maps to a scalar. Use reward.amount for a nested field,
places.1 for the first list item and value when args itself is a scalar.
Omitted optional fields and absent list items contribute empty text.
Country and province parameters use the game's GetName in the preview
scope. A saved target must already be available when the game shows the
description. Other types keep their script spelling, including yes/no.

Bindings are checked when the extension loads. Use up to 32 per effect,
with paths up to 256 bytes. Keep literals within 512 bytes and free of
localisation markup, quotes, backslashes and control characters. A dotted
event target cannot be bound. If a description cannot be prepared, Harmony
logs the problem and leaves the effect active without that description.
Templates and filled descriptions are limited to 4096 bytes each. All
mods share 16384 generated descriptions and 4 MiB of localisation lines.
Restart the game to refresh the generated descriptions.

  immediate = {
    my_effect = 10
    183 = { save_event_target_as = port }
    my_reward = {
      target = ROOT amount = -2.5 notify = yes places = { 1 event_target:port }
    }
  }

Country and province arguments accept THIS, ROOT, FROM, PREV and
event_target:name. They resolve at the statement's position. The handler
receives game, the converted argument and a scope table at the next safe
frame. The table holds country or province, root, from and prev when
available, and targets for referenced event targets. Up to 32 distinct
target names per call may contain ASCII letters, digits, _, . and -
(1 to 127 bytes). A string field keeps literal text, including ROOT.
The game checks targets again before starting each handler. A country
acting as the current scope or passed as a country argument must own
land and cannot be REB, NAT or PIR. Parent scopes can describe historical
or special countries. A province remains a province regardless of owner.
Invalid arguments or a missing required target skip that call and produce
a log entry. Later native statements in the script run before Lua.

Supported containers include hidden_effect, if/else_if/else, while, random,
integer-weight branches of random_list, country tags, province numbers,
ROOT, FROM, PREV, owner, controller, overlord, emperor, capital_scope and
event_target:name. The every_ and random_ loops cover country, province,
owned_province, neighbor_country, neighbor_province and subject_country.

The first playable frame accepts on_new_game and on_save_loaded effects.
Earlier calls are ignored. Harmony snapshots the queue before polling Lua.
After on_session and other signals, handlers start in script order across
all mods, before on_frame. A handler that fires another event queues its
effects for a later frame. A task that yields can finish out of order.

The live game keeps up to 16 MiB of compiled statements. One queue across
mods holds up to 4096 calls within a 4 MiB estimated budget, including
carryover. At 1024 calls Harmony warns. Excess calls are dropped and logged.
Each nonempty batch starts at least one call. A soft 4 ms budget covers
argument conversion, target checks and Lua turns. Remaining calls keep
their order and captured scopes for later frames. Ending the session
discards the queue. The usual timeout still applies to each Lua turn.

The function shorthand accepts one scalar. Numeric text becomes a number,
other text stays a string. To choose a type, use args and run. For example,
args = \"boolean\" turns yes and no into true and false. Available types are
integer, number (finite), boolean, string, country (tag), province (positive
number) and date (year.month.day, received as eu4.Date).

A table of named fields declares a block. Fields may nest. Append ? to a
scalar field's type to allow omission (nil). A one-item table declares a
list. Repeated assignments to a list field keep their order. Other duplicate
fields and unknown fields are errors. In the fake game, supply scopes
explicitly when testing the same statements.

  mod:session()
  mod:effect_script([[
    my_effect = 10
    my_reward = { target = ROOT amount = 2.5 notify = yes places = { 1 2 } }
  ]], { country = \"FRA\" })
  mod:frame()

Only registered effect statements are parsed. A bad statement rejects the
whole input. Each call starts a task in order before on_frame. Country and
province arguments accept THIS, ROOT, FROM, PREV and event_target:name using
the supplied test scope. ROOT defaults to THIS. Missing targets fail.
The fake game rejects REB, NAT and PIR as acting countries or typed country
arguments even without mod:world. With a world, ordinary tags and provinces
must exist when queued and again when the task starts. A stale call is
skipped and logged. A partial fake world cannot establish land ownership.

Each fake extension can queue 4096 calls with a combined argument budget of
4 MiB (estimated from values, keys and scope targets). At 1024 calls in
one frame the extension logs a warning. Excess submissions fail as a
whole. A script can contain up to 256 KiB. Calls raised during dispatch
wait for the next frame. Ending a session drops pending calls and tasks.
Compatible reloads keep pending calls and use the new handlers. Effects
share the extension's permissions, time limits and error reporting.
Completed changes are not rolled back on a later handler error.

handlers (each gets game first):
",
    );
    for h in lua::handlers() {
        let args: Vec<&str> = std::iter::once("game").chain(h.args.iter().map(|a| a.name)).collect();
        let returns = h.returns.as_ref().map_or(String::new(), |r| format!(" -> {}", r.name));
        let _ = writeln!(text, "  {}({}){returns}\n      {}", h.name, args.join(", "), h.about);
        for a in h.args.iter().chain(h.returns.iter()) {
            let _ = writeln!(text, "      {}: {}", a.name, a.about);
        }
    }
    let _ = writeln!(text, "\nglobals:");
    let line = |text: &mut String, name: &str, f: &lua::Function| {
        let args: Vec<String> = f.args.iter().map(|a| if a.optional { format!("[{}]", a.name) } else { a.name.to_string() }).collect();
        let returns: Vec<&str> = f.returns.iter().map(|r| r.name).collect();
        let returns = if returns.is_empty() { String::new() } else { format!(" -> {}", returns.join(", ")) };
        let mut marks = Vec::new();
        if f.waits {
            marks.push("waits".to_string());
        }
        if let Some(p) = f.permission {
            marks.push(format!("needs {p}"));
        }
        let marks = if marks.is_empty() { String::new() } else { format!("  ({})", marks.join("; ")) };
        let _ = writeln!(text, "  {name}({}){returns}{marks}\n      {}", args.join(", "), f.about);
    };
    for f in lua::FUNCTIONS {
        line(&mut text, f.name, f);
    }
    let _ = writeln!(text, "\na task's methods (t = spawn(fn), or an async function's call; eu4-harmony skills tasks):");
    for f in lua::TASK_METHODS {
        line(&mut text, &format!("t:{}", f.name), f);
    }
    let _ = write!(text, "\ninterface elements:\n  {}\n\nthe sandbox:\n  {}\n", lua::ELEMENTS, lua::SANDBOX);
    text
}

/// The manifest's fields and the permissions it may declare.
fn manifest_page() -> String {
    let mut text = String::from("manifest: eu4-harmony/manifest.toml, what cannot be told from where the mod's files are\n\nfields:\n");
    for f in lua::MANIFEST {
        let required = if f.required { "required" } else { "optional" };
        let _ = writeln!(text, "  {} ({required})\n      {}\n      {}", f.name, f.about, f.example);
    }
    let _ = writeln!(
        text,
        "\npermissions: the sensitive capabilities a mod may use beyond the game. Using one\nthe manifest does not declare raises an error; the player sees each in the mods window.\n"
    );
    for p in lua::PERMISSIONS {
        let _ = writeln!(text, "  {}: {}\n      gives {}; declared as {}", p.name, p.about, p.gives, p.declared);
    }
    text
}

fn remote() -> String {
    "\
remote: playing a game through remote control

A remote client uses the running game through the framework's capabilities
over the named pipe \\\\.\\pipe\\eu4-harmony; the command line is eu4-harmony game
(eu4-harmony game -h for its form). Remote control is off by default: enable
it in Harmony settings -> Advanced and restart the game, or launch the game
with eu4-harmony start (which passes -harmony_remote for that run).

as the player or as the game:
  A request acts as the player unless it asks to act as the game: it reads
  the player's view, the map under fog of war and of other countries what
  their panels show, and does only what the player could; its orders are the
  player's. A request as the game (--as-game; \"as\": \"game\" beside its
  capability on the pipe) reads everything the game keeps, and may also do
  what the game's and the mods' scripts do, which no player could; a
  capability that does so says it, and a request as the player asking for it
  fails with as_the_game. For capabilities that support acting as a specific
  country, --as-game --as-country <tag> (\"as_country\": \"<tag>\" on the pipe)
  runs the capability as that country instead of the player's; a request as
  the player supplying --as-country fails with as_the_game. A program that
  should know only what the player knows, such as an AI judged on its play,
  sends requests as the player.

how a game goes:
  menu says where the game is and which process answers. From the main
  menu, menu.saves lists the saves, and menu.load <save> or
  menu.start <country> goes into a game, answering once it is ready. There
  session.get, country.get, province.get, army.list and screenshot show the
  game; question.list and offer.list what waits for the player's answer,
  which question.answer, offer.accept and offer.decline give. time.advance
  <days> lets time run and pauses the game again, stopping early for a
  question: answer it, and advance again. Orders (army.move, recruit.order,
  diplomacy) are given while the game is paused too. menu.return goes back
  to the main menu; with the framework settings returning without
  restarting it answers from the same process, otherwise ask menu until its
  process differs and its place is main_menu.

exit codes of eu4-harmony game:
  0  the game answered; the result is printed
  1  the game answered with an error, printed as {\"code\": ..., \"message\": ...}
     (eu4-harmony wiki errors)
  2  the command line is wrong; nothing was sent
  3  no answer: the game's pipe did not open in time, is not served by the
     game run by this Windows user, broke, or the time ran out; the line the
     game sent is no answer (not JSON, or not of an answer's shape); or the
     bytes in the answer could not be written
"
    .to_string()
}

fn errors() -> String {
    let mut text = String::from("errors: the codes a failed capability answers, with its message\n\n");
    for code in Code::ALL {
        let _ = writeln!(text, "  {:<18}{}", code.name(), code.about());
    }
    text
}

fn signals() -> String {
    let mut text = String::from("signals: what extensions hear (as on_<signal> handlers) and remote control numbers\n\n");
    for (kind, about) in SIGNALS {
        let _ = writeln!(text, "  {kind:<24}{}", prose(about));
        for field in kind.fields() {
            let _ = writeln!(text, "      {}: {}", field.name, field.about);
        }
    }
    let _ = write!(text, "\nA remote client reads them with the capability below.\n\n{}", group_page(&group("signals")));
    text
}

fn group(name: &str) -> Group {
    groups().into_iter().find(|g| g.name == name).expect("a group of the catalogue")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn every_group_and_capability_has_a_page() {
        assert!(page(&[]).unwrap().contains("army"));
        for g in groups() {
            assert!(page(&words(g.name)).unwrap().starts_with(g.name));
        }
        for c in capabilities() {
            let page = page(&words(&c.name().replace('.', " "))).unwrap();
            let shown = format!("\n{}\n", c.name());
            assert!(page.starts_with(&shown[1..]) || page.contains(&shown), "{page}");
            assert_eq!(page.contains("Lua:"), c.extensions, "{page}");
        }
    }

    #[test]
    fn script_reference_lists_each_entry_and_its_scopes_without_shadowing_capabilities() {
        let overview = page(&words("script")).unwrap();
        let description = overview.lines().next().unwrap().strip_prefix("script: ").unwrap();
        assert!(description.contains("On actions") && index().contains(description));
        let mut topics = std::collections::HashSet::new();
        for category in CATALOGUE {
            assert!(topics.insert(category.topic));
            assert!(overview.contains(&format!("wiki script {}", category.topic)));
            let list = page(&words(&format!("script {}", category.topic))).unwrap();
            assert!(list.contains(category.files));
            let mut names = std::collections::HashSet::new();
            let mut columns = std::collections::HashSet::new();
            for entry in category.entries {
                let row = list.lines().find(|s| s.split_whitespace().next() == Some(entry.name)).unwrap();
                columns.insert(row.strip_suffix(entry.summary).unwrap().len());
                assert!(names.insert(entry.name));
                assert!(list.contains(entry.name) && list.contains(entry.summary));
                let path = format!("script {} {}", category.topic, entry.name);
                let detail = page(&words(&path)).unwrap();
                assert_eq!(detail, page(&words(&path.replace(' ', "."))).unwrap());
                assert!(detail.contains(&format!("{} = {{", entry.name)));
                assert!(detail.contains(entry.details) && detail.contains(category.files));
                for scope in entry.scopes {
                    assert!(detail.contains(&format!("{} ({})", scope.name, scope.kind)));
                    assert!(detail.contains(scope.role));
                }
            }
            assert_eq!(columns.len(), 1);
        }
        assert!(page(&words("script fire_event")).unwrap().contains("game.script.fire_event"));
    }

    #[test]
    fn on_action_lookup_requires_an_exact_name() {
        let detail = page(&words("script on_actions on_war_declared")).unwrap();
        assert!(detail.contains("ROOT (country)") && detail.contains("FROM (country)"));
        assert!(detail.contains("change_variable"));
        let assault = page(&words("script on_actions on_assault_started")).unwrap();
        assert!(assault.contains("ROOT (province)") && assault.contains("FROM (country)") && assault.contains("leading besieger"));
        for path in ["script on_actions unknown", "script on_actions on_war_declared extra"] {
            assert!(page(&words(path)).unwrap_err().contains("wiki script on_actions"));
        }
    }

    #[test]
    fn a_capability_is_found_by_its_dotted_name_too() {
        assert_eq!(page(&words("army.move")), page(&words("army move")));
    }

    #[test]
    fn lua_takes_required_arguments_in_order_and_optional_ones_in_a_table() {
        let declare = capabilities().into_iter().find(|c| c.name() == "diplomacy.declare_war").unwrap();
        assert_eq!(lua_call(&declare), "game.diplomacy.declare_war(country, casus_belli, { war_goal = ..., province = ..., target = ..., call_allies = ... })");
        let get = capabilities().into_iter().find(|c| c.name() == "session.get").unwrap();
        assert_eq!(lua_call(&get), "game.session.get()");
        let language = capabilities().into_iter().find(|c| c.name() == "text.language").unwrap();
        assert_eq!(lua_call(&language), "text.language()");
    }

    #[test]
    fn the_lua_and_manifest_topics_name_every_handler_global_field_and_permission() {
        let lua_page = page(&words("lua")).unwrap();
        assert!(lua::handlers().iter().all(|h| lua_page.contains(&format!("  {}(game", h.name))), "{lua_page}");
        assert!(lua::FUNCTIONS.iter().all(|f| lua_page.contains(&format!("  {}(", f.name))), "{lua_page}");
        assert!(lua::TASK_METHODS.iter().all(|f| lua_page.contains(&format!("  t:{}(", f.name))), "{lua_page}");
        assert!(lua_page.contains("http.fetch(url, [options]) -> response, err  (waits; needs network)"), "{lua_page}");
        let manifest = page(&words("manifest")).unwrap();
        assert!(lua::MANIFEST.iter().all(|f| manifest.contains(&format!("  {} (", f.name))), "{manifest}");
        assert!(lua::PERMISSIONS.iter().all(|p| manifest.contains(&format!("  {}: ", p.name))), "{manifest}");
    }

    #[test]
    fn unknown_topics_are_refused() {
        assert!(page(&words("armee")).is_err());
        assert!(page(&words("army fly")).is_err());
    }

    #[test]
    fn every_error_code_and_signal_is_explained() {
        let errors = page(&words("errors")).unwrap();
        assert!(Code::ALL.iter().all(|c| errors.contains(c.name())));
        let signals = page(&words("signals")).unwrap();
        assert!(signals.contains("session_ended"));
        // Each signal's fields, with what each is.
        assert!(signals.contains("      attacker_losses: What the attackers lost"), "{signals}");
    }
}
