use std::{fs, path::Path};

fn files(path: &Path, all: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, all)
        } else {
            all.push(path)
        }
    }
}

fn read(file: &str) -> String {
    fs::read_to_string(crate::repo().join("xtask/src/scenario/mods/qa-custom-gui").join(file)).unwrap()
}

#[test]
fn test_mod_encoding_and_inventory() {
    let mut all = vec![];
    files(&crate::repo().join("xtask/src/scenario/mods/qa-custom-gui"), &mut all);
    assert_eq!(all.len(), 8);
    for file in all {
        let s = fs::read_to_string(&file).unwrap();
        assert_eq!(s.starts_with('\u{feff}'), file.ends_with("localisation/qa_custom_gui_l_english.yml"), "{file:?}");
        assert!(!s.contains(['\r', '\u{fffd}', '¤']), "{file:?}");
    }
    assert_eq!(read("descriptor.mod"), "name=\"QA Custom GUI\"\nsupported_version=\"1.37.*.*\"\n");
    let text = read("localisation/qa_custom_gui_l_english.yml");
    for key in ["[Root.GetName]", "[From.GetName]", "£adm£", "£mil£", "£dip£", "@FRA", "@ENG", "qa_pub_text_tt", "qa_pub_shield_tt", "qa_pub_icon_tt"] {
        assert!(text.contains(key), "{key}");
    }
}

#[test]
fn script_scopes_and_shield_initialization() {
    let s = read("common/custom_gui/qa_publication_custom_gui.txt");
    for (kind, name) in [
        ("window", "gate_window"),
        ("button", "action"),
        ("button", "empty_tt"),
        ("button", "direct_prov"),
        ("shield", "shield"),
        ("icon", "icon"),
        ("text_box", "text"),
    ] {
        assert_eq!(s.matches(&format!("custom_{kind} = {{\n\tname = qa_pub_{name}\n")).count(), 1);
    }
    assert!(s.contains("potential = { NOT = { has_global_flag = qa_pub_gate_closed } }"));
    assert!(s.contains("potential = { has_global_flag = qa_pub_shield_ready }\n\tglobal_event_target = qa_pub_shield_target"));
    assert_eq!(s.matches("frame = { number = 2").count(), 2);
    assert_eq!(s.matches("frame = { number = 1").count(), 2);
    assert!(s.contains("save_event_target_as = qa_pub_temp_target"));
    assert!(s.contains("trigger_switch = {"));
    let empty = s.split_once("name = qa_pub_empty_tt").unwrap().1.split_once("\n}").unwrap().0;
    assert!(!empty.contains("tooltip") && empty.contains("hidden_effect") && empty.contains("FROM"));
    let event = read("events/qa_custom_gui_events.txt");
    assert!(event.contains("save_global_event_target_as = qa_pub_shield_target\n\t\tset_global_flag = qa_pub_shield_ready"));
    assert!(event.contains("enable_branching_mission_review_without_ai = { key = FRA_HRE }"));
}

// Stop at the closing brace of this definition, even when the next
// window in the same file carries another copy of the same controls.
fn body<'a>(s: &'a str, name: &str) -> &'a str {
    let tail = s.split_once(&format!("name = \"{name}\"")).unwrap().1;
    let mut depth = 1;
    for (i, ch) in tail.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &tail[..i];
        }
    }
    panic!("unclosed window {name}")
}

fn interface(file: &str) -> String {
    read(&format!("interface/{file}.gui")).lines().map(|s| s.split('#').next().unwrap()).collect::<Vec<_>>().join("\n")
}

// Only properties at this depth belong to the named definition.
fn scripted(definition: &str) -> bool {
    let mut depth = 0;
    for line in definition.lines() {
        if depth == 0 && line.trim() == "scripted = yes" {
            return true;
        }
        depth += line.matches('{').count();
        depth -= line.matches('}').count();
    }
    false
}

#[test]
fn every_added_definition_is_scripted_independently() {
    assert!(!scripted("guiButtonType = {\n scripted = yes\n}"));
    for (file, expected) in [("topbar", 5), ("countryeconomyview", 5), ("countrymissionsview", 6), ("provinceview", 12)] {
        let gui = interface(file);
        let mut count = 0;
        for (start, _) in gui.match_indices("name = \"qa_pub_") {
            // Start here to check both province hosts even when names repeat.
            let tail = &gui[start..];
            let name = tail.split('"').nth(1).unwrap();
            assert!(scripted(body(tail, name)), "{file}: {name} at {start}");
            count += 1;
        }
        assert_eq!(count, expected, "{file}");
    }
}

#[test]
fn all_hosts_mount_the_shared_gate_and_correct_shortcuts() {
    for (host, x, y) in
        [("topbar", 1120, 13), ("countryeconomyview", 552, 80), ("countrymissionsview", 600, 80), ("province_window", 900, 120), ("state_window", 900, 64)]
    {
        let file = if x == 900 { "provinceview" } else { host };
        let gui = interface(file);
        let parent = body(&gui, host);
        let gate = body(parent, "qa_pub_gate_window");
        let position = |x, y| format!("position = {{ x = {x} y = {y} }}");
        assert!(gate.contains(&position(x, y)), "{host}");
        assert!(gate.contains("moveable = 0") && gate.contains("Orientation = \"UPPER_LEFT\""));
        for (name, left, top) in [("action", 0, 0), ("shield", 36, 0), ("icon", 72, 0), ("text", 106, 4)] {
            assert!(body(gate, &format!("qa_pub_{name}")).contains(&position(left, top)));
        }
        assert!(body(gate, "qa_pub_action").contains("shortcut = \"ALT+Q\""));
        if x == 600 {
            assert!(gate.contains("size = { x = 180 y = 80 }"));
            let shortcut = body(gate, "qa_pub_empty_tt");
            assert!(shortcut.contains(&position(0, 40)) && shortcut.contains("shortcut = \"SHIFT+K\""));
        } else {
            assert!(gate.contains("size = { x = 180 y = 40 }"))
        }
        if x == 900 {
            let direct = body(parent, "qa_pub_direct_prov");
            assert!(!gate.contains("qa_pub_direct_prov"));
            let (top, key) = if y == 120 { (72, "ALT+D") } else { (24, "ALT+S") };
            assert!(direct.contains(&position(900, top)) && direct.contains(key));
        }
    }
    let province_gui = interface("provinceview");
    assert!(body(body(&province_gui, "state_province_entry"), "name_overlay").contains("shortcut = \"ALT+N\""));
}
