//! Thin core-side re-export shim over [`eu4_harmony_core_text`], keeping
//! `crate::text::*` paths unchanged across the core while `core/text`
//! compiles as an independent workspace crate.

#[cfg(test)]
use eu4_harmony_core_text::wording;
pub(crate) use eu4_harmony_core_text::{points, unicode};

#[cfg(test)]
mod tests {
    use super::wording::TEMPLATES;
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
