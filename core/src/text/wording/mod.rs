//! Words in the player language's order where the game fixes English order in
//! code: dates, people's names, battle names. Like the Unicode module it is
//! part of the framework itself, and invisible to extensions.
//!
//! A language words these in its own templates in the framework's
//! localisation, which only a language that orders them differently from the
//! game needs ([`TEMPLATES`]); for any other the game's own text stands.
use crate::native::points::Point;

pub mod battles;
pub mod dates;
pub mod names;

/// Every template key, with the `$NAME$` values it may use.
#[cfg(test)]
pub const TEMPLATES: &[(&str, &[&str])] = &[
    ("EU4HARMONY_DATE", &["YEAR", "MONTH_NUMBER", "DAY"]),
    ("EU4HARMONY_DATE_MONTH", &["YEAR", "MONTH_NUMBER"]),
    ("EU4HARMONY_DATE_YEAR", &["YEAR"]),
    ("EU4HARMONY_DATE_YEAR_BC", &["YEAR"]),
    ("EU4HARMONY_NAME_FAMILY_FIRST", &["FAMILY", "GIVEN"]),
    ("EU4HARMONY_BATTLE", &["PLACE", "KIND"]),
    ("EU4HARMONY_SIEGE", &["PLACE", "KIND"]),
    ("EU4HARMONY_OCCUPATION", &["PLACE", "KIND"]),
];

pub fn points() -> Vec<Point> {
    let mut points = dates::points();
    points.extend(names::points());
    points.extend(battles::points());
    points
}

#[cfg(test)]
mod tests {
    use super::TEMPLATES;
    use crate::base::loc;
    use eu4_harmony_loc::Language;
    use std::collections::BTreeSet;

    #[test]
    fn framework_texts_exist_in_every_language() {
        crate::base::init_dev_loc();
        // The `$NAME$` values a text fills in, and its line breaks.
        let shape = |text: &str| (text.split('$').skip(1).step_by(2).map(str::to_string).collect::<BTreeSet<_>>(), text.matches("\\n").count());
        // Wording templates: only a language that orders things its own way
        // has them, and they may use only their own values.
        let template = |key: &str| TEMPLATES.iter().find(|(k, _)| *k == key).map(|(_, names)| *names);
        let required = |language| loc::framework_keys_in(language).into_iter().filter(|k| template(k).is_none()).collect::<BTreeSet<_>>();
        // The languages the framework has texts in; the others show English's.
        for language in Language::ALL.into_iter().filter(|l| !loc::framework_keys_in(*l).is_empty()) {
            assert_eq!(required(language), required(Language::English), "{language:?}");
            for key in loc::framework_keys_in(language).into_iter().filter(|k| k.starts_with("EU4HARMONY_DATE") || template(k).is_some()) {
                let allowed = template(key).unwrap_or_else(|| panic!("{key} is not a wording template"));
                let (names, _) = shape(loc::framework_raw_in(language, key).unwrap());
                assert!(names.iter().all(|n| allowed.contains(&n.as_str())), "{language:?} {key}: {names:?}");
            }
            for key in required(language) {
                let (text, english) = (loc::framework_raw(language, key).unwrap(), loc::framework_raw(Language::English, key).unwrap());
                assert_eq!(shape(text), shape(english), "{language:?} {key}");
            }
            if matches!(language, Language::SimpChinese | Language::TradChinese) {
                for key in loc::framework_keys_in(language) {
                    let text = loc::framework_raw_in(language, key).unwrap();
                    assert!(
                        !text.chars().any(|c| matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’')),
                        "{language:?} {key} uses single/double quotes instead of corner brackets 「」/『』: {text}"
                    );
                }
            }
        }
    }
}
