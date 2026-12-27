//! Static layout coverage. A name in another domain, a comment or a test
//! fixture cannot claim a new control. Runtime binding still depends on the
//! displayed page, the current publication and the effective mod layout.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    sync::OnceLock,
};

const WINDOWS: &[(&str, &str)] = &[
    ("countrycourtview", "governance"),
    ("countrygovernmentview", "governance"),
    ("countryestatesview", "governance"),
    ("countryeconomyview", "development"),
    ("countrytechnologyview", "development"),
    ("countryideasview", "development"),
    ("countryreligionview", "internal"),
    ("countrydecisionsview", "internal"),
    ("countrystabilityview", "internal"),
    ("countrymilitaryview", "internal"),
    ("countrydiplomacyview", "foreign"),
    ("countrytradeview", "foreign"),
    ("countrysubjectview", "foreign"),
    ("topbar", "topbar"),
    ("provinceview", "provinces"),
];

#[derive(Default)]
struct Window<'a> {
    name: &'a str,
    controls: Vec<&'a str>,
    children: Vec<Self>,
}

enum Token<'a> {
    Assign,
    Open,
    Close,
    Value(&'a str),
}

// Both "type = {" and "type {" occur in layout fragments. Keep punctuation
// inside quoted values opaque, including comment and brace characters.
fn tokens(mut input: &str) -> impl Iterator<Item = Token<'_>> {
    std::iter::from_fn(move || loop {
        input = input.trim_start_matches(|c: char| c.is_ascii_whitespace());
        let (&first, _) = input.as_bytes().split_first()?;
        match first {
            b'#' => input = input.split_once('\n').map_or("", |(_, tail)| tail),
            b'=' => {
                input = &input[1..];
                return Some(Token::Assign);
            }
            b'{' | b'}' => {
                input = &input[1..];
                return Some(if first == b'{' { Token::Open } else { Token::Close });
            }
            b'"' => {
                input = &input[1..];
                let mut end = 0;
                while end < input.len() {
                    match input.as_bytes()[end] {
                        b'"' => break,
                        b'\\' if end + 1 < input.len() => end += 2,
                        _ => end += 1,
                    }
                }
                let value = &input[..end];
                input = input.get(end + 1..).unwrap_or_default();
                return Some(Token::Value(value));
            }
            _ => {
                let end = input.as_bytes().iter().position(|b| b.is_ascii_whitespace() || b"{}=\"#".contains(b)).unwrap_or(input.len());
                let (word, rest) = input.split_at(end);
                input = rest;
                return Some(Token::Value(word));
            }
        }
    })
}

// Parse an entire block before assigning it to its owner. In particular,
// name may follow the controls and nested blocks may have names of their own.
fn parse(input: &str) -> Vec<Window<'_>> {
    let mut stack = vec![("", Window::default())];
    let mut key = "";
    let mut assigned = false;
    for token in tokens(input.trim_start_matches('\u{feff}')) {
        match token {
            Token::Assign => assigned = true,
            Token::Value(word) if assigned => {
                if key.eq_ignore_ascii_case("name") {
                    stack.last_mut().unwrap().1.name = word;
                }
                key = "";
                assigned = false;
            }
            Token::Value(word) => key = word,
            Token::Open => {
                assigned = false;
                stack.push((key, Window::default()));
                key = "";
            }
            Token::Close => {
                assigned = false;
                key = "";
                assert!(stack.len() > 1, "unmatched closing brace");
                let (kind, block) = stack.pop().unwrap();
                let parent = &mut stack.last_mut().unwrap().1;
                if kind.eq_ignore_ascii_case("windowType") {
                    parent.children.push(block);
                } else if kind.eq_ignore_ascii_case("guiButtonType") || kind.eq_ignore_ascii_case("checkboxType") {
                    parent.controls.push(block.name);
                } else {
                    parent.controls.extend(block.controls);
                    parent.children.extend(block.children);
                }
            }
        }
    }
    assert_eq!(stack.len(), 1, "unterminated layout block");
    stack.pop().unwrap().1.children
}

#[derive(Default)]
struct Claims {
    names: BTreeSet<String>,
    published_focus: bool,
}

impl Claims {
    fn read(&mut self, path: &Path) {
        if path.is_dir() {
            for entry in fs::read_dir(path).unwrap() {
                let path = entry.unwrap().path();
                if path.file_stem().is_some_and(|s| s != "tests") && (path.is_dir() || path.extension().is_some_and(|s| s == "rs")) {
                    self.read(&path);
                }
            }
            return;
        }
        let source = fs::read_to_string(path).unwrap();
        for line in source.lines() {
            let code = line.split("//").next().unwrap().trim();
            if code.starts_with("mod tests {") {
                break;
            }
            self.published_focus |= code.contains("CString::new(focus.button.as_bytes())");
            let mut parts = code.split('"');
            while let (Some(prefix), Some(name)) = (parts.next(), parts.next()) {
                if prefix.ends_with("format!(") && name.starts_with("{prefix}_sort_") {
                    // Both culture lists share the same two column templates.
                    for prefix in ["accepted", "non_accepted"] {
                        self.names.insert(name.replace("{prefix}", prefix));
                    }
                } else if prefix.ends_with(['c', 'b']) || name.ends_with("_btn") {
                    self.names.insert(name.to_owned());
                }
            }
        }
    }

    fn accounts_for(&self, window: &str, owner: &str, name: &str) -> bool {
        if name.is_empty() {
            return false;
        }
        if self.names.contains(name) {
            return true;
        }
        match (window, owner, name) {
            // The obsolete button sits at x = 99393. The two visible
            // defender controls have separate receivers.
            ("countryreligionview", "countryreligionview", "become_Defender_of_the_Faith") => true,
            // These draggable window backgrounds have no panel action.
            ("provinceview", "history_window" | "transfer_occupation_window", "background") => true,
            // The publication supplies the six names from the game's
            // military focus table for both group and single selections.
            ("countrysubjectview", "subject_military_focus_window" | "selected_subject_window", _) if self.published_focus => {
                matches!(name.strip_prefix("focus_select_button_"), Some("no_focus" | "supportive" | "aggressive" | "passive" | "defensive" | "siege"))
            }
            _ => false,
        }
    }
}

fn claims(domain: &str) -> &'static Claims {
    static CLAIMS: OnceLock<BTreeMap<&str, Claims>> = OnceLock::new();
    &CLAIMS.get_or_init(|| {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut map = BTreeMap::new();
        for &(_, domain) in WINDOWS {
            map.entry(domain).or_insert_with(|| {
                let mut claims = Claims::default();
                claims.read(&src.join(format!("{domain}.rs")));
                claims.read(&src.join(domain));
                if domain != "provinces" {
                    claims.read(&src.join("navigation.rs"));
                    claims.names.extend(crate::TABS.iter().map(|tab| tab.to_str().unwrap().to_owned()));
                }
                claims
            });
        }
        map
    })[domain]
}

impl Window<'_> {
    fn check(&self, window: &str, domain: &str, missing: &mut Vec<String>) -> usize {
        let claims = claims(domain);
        for name in &self.controls {
            if !claims.accounts_for(window, self.name, name) {
                missing.push(format!("{window} / {} / {name}", self.name));
            }
        }
        self.controls.len() + self.children.iter().map(|child| child.check(window, domain, missing)).sum::<usize>()
    }

    fn audit(&self, counts: &mut BTreeMap<&'static str, usize>, missing: &mut Vec<String>) {
        if let Some(&(name, domain)) = WINDOWS.iter().find(|(name, _)| *name == self.name) {
            *counts.entry(name).or_default() += self.check(name, domain, missing);
        }
        for child in &self.children {
            child.audit(counts, missing);
        }
    }
}

#[test]
fn fixture_checks_nested_buttons_and_checkboxes_even_without_the_game() {
    let fixture = r#"
        guiTypes = {
            windowType = {
                # guiButtonType = { name = "ignored" }
                guiButtonType { name = "close_button" }
                windowType = {
                    name = "culture"
                    iconType = { name = "not_a_button" text = "} # {" }
                    guiButtonType = { name = "accepted_sort_dev_btn" buttonText = "NAME" buttonFont = "vic_18" }
                }
                name = "countrygovernmentview"
            }
            windowType = { name = "countrymilitaryview"
                checkBoxType = { position = { x = 1 y = 2 } name = "automatic_full_maintenance_checkbox" }
            }
            windowType = { name = "topbar" guiButtonType = { name = "player_shield" } }
        }
    "#;
    let check = |text: &str, expected| {
        let windows = parse(text);
        assert_eq!(windows.len(), 3);
        assert_eq!(windows[0].children[0].name, "culture");
        let mut counts = BTreeMap::new();
        let mut missing = Vec::new();
        for window in windows {
            window.audit(&mut counts, &mut missing);
        }
        assert_eq!(counts["countrymilitaryview"], 1);
        assert_eq!(counts["topbar"], 1);
        assert_eq!(counts["countrygovernmentview"], expected);
        missing
    };
    assert!(check(fixture, 2).is_empty());
    // A control known only to the economy page cannot satisfy this claim.
    let wrong_page = fixture.replace("accepted_sort_dev_btn", "take_loan");
    assert_eq!(check(&wrong_page, 2), ["countrygovernmentview / culture / take_loan"]);
    let injected = fixture.replace("iconType", r#"guiButtonType { name = "unclaimed_regression_btn" } iconType"#);
    assert_eq!(check(&injected, 3), ["countrygovernmentview / culture / unclaimed_regression_btn"]);
}

#[test]
fn installed_country_and_hud_windows_account_for_every_interactive_control() {
    let Ok(game) = eu4_harmony_folders::game_dir(None) else { return };
    let interface = game.join("interface");
    if !interface.try_exists().unwrap() {
        return;
    }
    let mut counts = BTreeMap::new();
    let mut missing = Vec::new();
    for file in fs::read_dir(interface).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|s| s.eq_ignore_ascii_case("gui")) {
            let bytes = fs::read(&path).unwrap();
            for window in parse(&String::from_utf8_lossy(&bytes)) {
                window.audit(&mut counts, &mut missing);
            }
        }
    }
    for &(name, _) in WINDOWS {
        assert!(counts.get(name).is_some_and(|n| *n > 0), "missing window or empty control list: {name}");
    }
    eprintln!("{} interactive controls in {} windows: {counts:?}", counts.values().sum::<usize>(), counts.len());
    assert!(missing.is_empty(), "unclaimed controls: {missing:#?}");
}
