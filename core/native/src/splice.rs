//! Turns the discovered mods' UI declarations into per-file splice text and
//! the list of elements the UI layer binds at runtime.
use eu4_harmony_core_base::{mods::DiscoveredMod, pdx, Result};
pub use eu4_harmony_manifest::ui::{prefix, ButtonSlotSource, ElementKind};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

/// A spliced element as the runtime knows it.
#[derive(Clone, Debug)]
pub struct Element {
    /// Index of the owning mod in discovery order.
    pub owner: usize,
    /// The vanilla `windowType` it was spliced into.
    pub window: String,
    /// What binds it there.
    pub host: eu4_harmony_core_base::hosts::Host,
    pub name: String,
    pub prefixed: String,
    pub kind: ElementKind,
    /// Whether it is in its window's button area.
    pub in_area: bool,
}

/// Dynamic file-aware edit callback receiving `(normalized_path, file_text)`.
pub type DynamicEditFn = Arc<dyn Fn(&str, &str) -> Result<String> + Send + Sync>;

/// A change to one game file.
#[derive(Clone)]
pub enum Addition {
    /// Text inserted before the closing brace of the named `windowType`.
    Window { window: String, text: String },
    /// Text appended to the end of the file.
    Append(String),
    /// What `edit` makes of the file; `what` names it when it fails.
    Edit { what: &'static str, edit: fn(&str) -> Result<String> },
    /// File-aware dynamic edit that inspects the loaded file path and text
    /// (for example to adapt spliced positions to a UI overhaul mod).
    DynamicEdit { what: &'static str, edit: DynamicEditFn },
}

impl fmt::Debug for Addition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Window { window, text } => f.debug_struct("Window").field("window", window).field("text", text).finish(),
            Self::Append(text) => f.debug_tuple("Append").field(text).finish(),
            Self::Edit { what, .. } => f.debug_struct("Edit").field("what", what).finish_non_exhaustive(),
            Self::DynamicEdit { what, .. } => f.debug_struct("DynamicEdit").field("what", what).finish_non_exhaustive(),
        }
    }
}

#[derive(Default)]
pub struct Plan {
    /// normalized file path -> additions, applied in order
    by_file: HashMap<String, Vec<Addition>>,
    /// Additions to every file whose normalized path starts and ends so and
    /// whose bytes it is for, applied after those to the file itself.
    everywhere: Vec<Everywhere>,
    pub elements: Vec<Element>,
    pub slots: usize,
}

/// An addition to every file of some paths that it is for.
struct Everywhere {
    start: &'static str,
    end: &'static str,
    /// Whether the file's bytes are for it.
    wants: fn(&[u8]) -> bool,
    addition: Addition,
}

impl Everywhere {
    fn has_path(&self, normalized: &str) -> bool {
        normalized.starts_with(self.start) && normalized.ends_with(self.end)
    }
}

impl Plan {
    /// Whether the file may have additions, which its bytes then decide
    /// ([`Plan::for_file`]).
    pub fn may_add_to(&self, normalized: &str) -> bool {
        self.by_file.contains_key(normalized) || self.everywhere.iter().any(|e| e.has_path(normalized))
    }

    /// The additions to the file whose bytes are `data`, in order.
    pub fn for_file(&self, normalized: &str, data: &[u8]) -> Vec<Addition> {
        let mut additions = self.by_file.get(normalized).cloned().unwrap_or_default();
        additions.extend(self.everywhere.iter().filter(|e| e.has_path(normalized) && (e.wants)(data)).map(|e| e.addition.clone()));
        additions
    }

    /// Adds `addition` to every file whose normalized path starts with
    /// `start` and ends with `end` and whose bytes `wants`; a file it does
    /// not want is never decoded for it.
    pub fn add_to_every(&mut self, start: &'static str, end: &'static str, wants: fn(&[u8]) -> bool, addition: Addition) {
        self.everywhere.push(Everywhere { start, end, wants, addition });
    }

    pub fn add(&mut self, normalized: &str, addition: Addition) {
        self.by_file.entry(normalized.to_string()).or_default().push(addition);
    }

    /// Adds `addition` before every other addition to the file.
    pub fn add_first(&mut self, normalized: &str, addition: Addition) {
        self.by_file.entry(normalized.to_string()).or_default().insert(0, addition);
    }
}

/// Applies `additions` to the text of a game file, failing on the first error.
#[cfg(any(test, feature = "testing"))]
pub fn apply(text: &str, additions: &[Addition]) -> Result<String> {
    apply_for_path("", text, additions)
}

/// Like [`apply`], supplying the normalized file path to dynamic edits.
#[cfg(any(test, feature = "testing"))]
pub fn apply_for_path(path: &str, text: &str, additions: &[Addition]) -> Result<String> {
    let mut text = text.to_string();
    for addition in additions {
        match addition {
            Addition::Window { window, text: added } => text = pdx::splice_window(&text, window, added)?,
            Addition::Append(added) => {
                text.push('\n');
                text.push_str(added);
            }
            Addition::Edit { what, edit } => text = edit(&text).map_err(|e| format!("{what}: {e}"))?,
            Addition::DynamicEdit { what, edit } => text = edit(path, &text).map_err(|e| format!("{what}: {e}"))?,
        }
    }
    Ok(text)
}

/// Applies each addition independently so one incompatible target window (for
/// example, renamed by a UI overhaul mod) does not discard unrelated framework
/// edits or other mods' splices on the same file. Returns the resulting text
/// and any per-addition errors.
pub fn apply_best_effort(path: &str, text: &str, additions: &[Addition]) -> (String, Vec<String>) {
    let mut current = text.to_string();
    let mut errors = Vec::new();
    for addition in additions {
        let next = match addition {
            Addition::Window { window, text: added } => pdx::splice_window(&current, window, added),
            Addition::Append(added) => {
                current.push('\n');
                current.push_str(added);
                continue;
            }
            Addition::Edit { what, edit } => edit(&current).map_err(|e| format!("{what}: {e}")),
            Addition::DynamicEdit { what, edit } => edit(path, &current).map_err(|e| format!("{what}: {e}")),
        };
        match next {
            Ok(updated) => current = updated,
            Err(e) => errors.push(e),
        }
    }
    (current, errors)
}

/// Button-area fragments collected per host window during [`build`], ready for
/// `interface::ui` to splice with each active `.gui` file's adapted button area.
pub struct BuiltUi {
    pub notes: Vec<String>,
    pub slots: HashMap<&'static str, i32>,
    pub button_areas: HashMap<&'static str, Vec<ButtonSlotSource>>,
}

/// `include(i)` decides whether mod `i` takes part (its extension loaded, or it has none).
/// Returns [`BuiltUi`] so `interface` can splice button-area frames and slots
/// against each active `.gui` file's layout.
pub fn build(mods: &[DiscoveredMod], include: impl Fn(usize) -> bool, plan: &mut Plan) -> BuiltUi {
    let mut notes = Vec::new();
    // Button-area slots taken, by window.
    let mut slots: HashMap<&'static str, i32> = HashMap::new();
    let mut button_areas: HashMap<&'static str, Vec<ButtonSlotSource>> = HashMap::new();
    for (index, m) in mods.iter().enumerate() {
        if !include(index) {
            continue;
        }
        let report = eu4_harmony_manifest::ui::read_fragments(&m.dir, &m.manifest.id, &m.layout.ui, &mut slots);
        for problem in report.problems {
            let detail = problem.strip_prefix("eu4-harmony/").unwrap_or(&problem);
            notes.push(format!("{}: {detail}", m.manifest.id));
        }
        for e in report.elements {
            plan.elements.push(Element { owner: index, window: e.window, host: e.host, name: e.name, prefixed: e.prefixed, kind: e.kind, in_area: e.in_area });
        }
        for fragment in report.fragments {
            if let Some(slot_source) = fragment.button_slot {
                if let Some(window) = eu4_harmony_core_base::hosts::window(&fragment.window_name) {
                    button_areas.entry(window.name).or_default().push(slot_source);
                }
            } else {
                plan.add(fragment.window_file, Addition::Window { window: fragment.window_name, text: fragment.text });
            }
        }
    }
    plan.slots = slots.values().sum::<i32>() as usize;
    BuiltUi { notes, slots, button_areas }
}

#[cfg(test)]
mod tests {
    use super::{apply, prefix, Addition, Plan};

    #[test]
    fn additions_to_every_file_follow_the_file_s_own() {
        let mut plan = Plan::default();
        plan.add("interface/core.gui", Addition::Append("own".into()));
        plan.add_to_every("interface/", ".gui", |data| data.starts_with(b"wanted"), Addition::Append("every".into()));
        let appended = |path, data: &[u8]| {
            plan.for_file(path, data).iter().map(|a| if let Addition::Append(t) = a { t.clone() } else { String::new() }).collect::<Vec<_>>()
        };
        assert_eq!(appended("interface/core.gui", b"wanted"), ["own", "every"]);
        assert_eq!(appended("interface/core.gui", b"other"), ["own"]);
        assert_eq!(appended("interface/topbar.gui", b"wanted"), ["every"]);
        assert!(appended("interface/topbar.gui", b"\xff other").is_empty());
        assert!(plan.may_add_to("interface/topbar.gui") && plan.may_add_to("interface/core.gui"));
        assert!(!plan.may_add_to("interface/core.gfx") && !plan.may_add_to("common/x.gui"));
    }

    #[test]
    fn prefix_is_identifier_safe() {
        assert_eq!(prefix("regional-combat"), "eu4harmony_regional_combat_");
        assert_eq!(prefix("Hello.World"), "eu4harmony_hello_world_");
    }

    #[test]
    fn appends_follow_window_splices_in_order() {
        let file = "guiTypes = { windowType = { name = \"w\" } }";
        let out = apply(file, &[Addition::Append("spriteTypes = {}".into()), Addition::Window { window: "w".into(), text: " X ".into() }]).unwrap();
        assert!(out.ends_with("\nspriteTypes = {}"));
        assert!(out.contains(" X }"));
        let edited = apply(file, &[Addition::Edit { what: "upper", edit: |t| Ok(t.to_uppercase()) }]).unwrap();
        assert!(edited.starts_with("GUITYPES"));
        let failed = apply(file, &[Addition::Edit { what: "nothing", edit: |_| Err("no".into()) }]);
        assert_eq!(failed.unwrap_err(), "nothing: no");

        let (partial, errors) = super::apply_best_effort(
            "interface/test.gui",
            file,
            &[Addition::Window { window: "missing".into(), text: " M ".into() }, Addition::Window { window: "w".into(), text: " OK ".into() }],
        );
        assert_eq!(errors.len(), 1);
        assert!(partial.contains(" OK }"), "{partial}");
    }
}
