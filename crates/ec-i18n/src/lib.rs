//! Localization of user-facing text with Fluent.
//!
//! Every crate with UI text ships its own `.ftl` files per locale and passes
//! them as [`Resource`]s. `en-US` is the reference and fallback locale; adding
//! a language means adding `.ftl` files for it, without changing other code.
#![forbid(unsafe_code)]

use std::borrow::Cow;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

use ec_core::{Arg, Localizable, Message};

pub const DEFAULT_LOCALE: &str = "en-US";

/// One Fluent source file for one locale.
#[derive(Clone, Copy, Debug)]
pub struct Resource {
    pub locale: &'static str,
    pub source: &'static str,
}

/// Messages of the shared core crates: object kinds, errors, check results.
pub const CORE_RESOURCES: &[Resource] = &[Resource {
    locale: "en-US",
    source: include_str!("../locales/en-US/core.ftl"),
}];

pub struct Localizer {
    locale: &'static str,
    /// The negotiated locale first, then the fallback locale.
    bundles: Vec<FluentBundle<FluentResource>>,
}

fn bundle(locale: &str, resources: &[Resource]) -> Option<FluentBundle<FluentResource>> {
    let langid: LanguageIdentifier = locale.parse().ok()?;
    let mut bundle = FluentBundle::new(vec![langid]);
    bundle.set_use_isolating(false);
    bundle
        .add_builtins()
        .expect("Fluent built-in functions register once");
    let mut found = false;
    for r in resources.iter().filter(|r| r.locale == locale) {
        let resource = FluentResource::try_new(r.source.to_owned())
            .unwrap_or_else(|(_, errors)| panic!("invalid FTL for {locale}: {errors:?}"));
        bundle
            .add_resource(resource)
            .unwrap_or_else(|errors| panic!("duplicate FTL messages for {locale}: {errors:?}"));
        found = true;
    }
    found.then_some(bundle)
}

/// Picks the best available locale: exact match, then same language, then the default.
///
/// Accepts forms such as `zh-CN`, `zh_CN` and `zh_CN.UTF-8`.
pub fn negotiate(requested: &str, resources: &[Resource]) -> &'static str {
    let wanted = requested
        .split('.')
        .next()
        .unwrap_or_default()
        .replace('_', "-");
    let language = wanted.split('-').next().unwrap_or_default();
    let available = || resources.iter().map(|r| r.locale);
    available()
        .find(|l| l.eq_ignore_ascii_case(&wanted))
        .or_else(|| {
            available().find(|l| {
                l.split('-')
                    .next()
                    .is_some_and(|lang| lang.eq_ignore_ascii_case(language))
            })
        })
        .unwrap_or(DEFAULT_LOCALE)
}

/// A message to format: an ID plus named arguments.
pub struct MessageRef<'a> {
    pub id: &'a str,
    pub args: &'a [(&'static str, Arg)],
}

impl<'a> From<&'a Message> for MessageRef<'a> {
    fn from(m: &'a Message) -> Self {
        Self {
            id: m.id,
            args: &m.args,
        }
    }
}

impl Localizer {
    /// Creates a localizer for `requested` from the core resources plus `extra`.
    pub fn new(requested: &str, extra: &[Resource]) -> Self {
        let resources: Vec<Resource> = CORE_RESOURCES.iter().chain(extra).copied().collect();
        let locale = negotiate(requested, &resources);
        let mut bundles = Vec::new();
        bundles.extend(bundle(locale, &resources));
        if locale != DEFAULT_LOCALE {
            bundles.extend(bundle(DEFAULT_LOCALE, &resources));
        }
        Self { locale, bundles }
    }

    pub fn locale(&self) -> &'static str {
        self.locale
    }

    pub fn has(&self, id: &str) -> bool {
        self.bundles.iter().any(|b| b.has_message(id))
    }

    /// Text of a message without arguments.
    pub fn text(&self, id: &str) -> String {
        self.format(&MessageRef { id, args: &[] })
    }

    /// Formats `id` with arguments.
    pub fn tr(&self, id: &str, args: &[(&'static str, Arg)]) -> String {
        self.format(&MessageRef { id, args })
    }

    pub fn message(&self, message: &Message) -> String {
        self.format(&message.into())
    }

    pub fn localize(&self, value: &dyn Localizable) -> String {
        self.message(&value.message())
    }

    /// Formats a message; unknown IDs are returned verbatim so they stay visible.
    pub fn format(&self, message: &MessageRef<'_>) -> String {
        let mut args = FluentArgs::new();
        for (name, arg) in message.args {
            let value = match arg {
                Arg::Text(t) => FluentValue::String(Cow::Owned(t.clone())),
                Arg::Number(n) => FluentValue::from(*n),
                Arg::Term(id) => FluentValue::String(Cow::Owned(self.text(id))),
            };
            args.set(*name, value);
        }
        for bundle in &self.bundles {
            if let Some(pattern) = bundle.get_message(message.id).and_then(|m| m.value()) {
                let mut errors = Vec::new();
                return bundle
                    .format_pattern(pattern, Some(&args), &mut errors)
                    .into_owned();
            }
        }
        message.id.to_owned()
    }
}

/// IDs of all messages (not terms or comments) in a Fluent source.
pub fn message_ids(source: &str) -> Vec<&str> {
    source
        .lines()
        .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic()))
        .filter_map(|line| line.split_once('=').map(|(id, _)| id.trim_end()))
        .collect()
}

/// Message IDs defined for the reference locale but missing for `locale`.
pub fn missing_messages(resources: &[Resource], locale: &str) -> Vec<String> {
    let ids = |loc: &str| -> Vec<&str> {
        resources
            .iter()
            .filter(|r| r.locale == loc)
            .flat_map(|r| message_ids(r.source))
            .collect()
    };
    let present = ids(locale);
    ids(DEFAULT_LOCALE)
        .into_iter()
        .filter(|id| !present.contains(id))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ec_core::Error;

    const TEST_RESOURCES: &[Resource] = &[
        Resource {
            locale: "en-US",
            source: "greeting = Hello, { $name }!\nonly-english = Fallback\n\
                     length = { NUMBER($mm, minimumFractionDigits: 1) } mm\n",
        },
        Resource {
            locale: "zh-CN",
            source: "greeting = 你好，{ $name }！\n",
        },
    ];

    #[test]
    fn negotiates_locales() {
        assert_eq!(negotiate("zh-CN", TEST_RESOURCES), "zh-CN");
        assert_eq!(negotiate("zh_CN.UTF-8", TEST_RESOURCES), "zh-CN");
        assert_eq!(negotiate("zh", TEST_RESOURCES), "zh-CN");
        assert_eq!(negotiate("de-DE", TEST_RESOURCES), "en-US");
    }

    #[test]
    fn translates_and_falls_back_to_english() {
        let zh = Localizer::new("zh-CN", TEST_RESOURCES);
        assert_eq!(zh.tr("greeting", &[("name", "X1".into())]), "你好，X1！");
        assert_eq!(zh.text("only-english"), "Fallback");
        assert_eq!(zh.text("no-such-message"), "no-such-message");
        assert_eq!(missing_messages(TEST_RESOURCES, "zh-CN").len(), 2);
    }

    #[test]
    fn number_function_pads_one_decimal() {
        let en = Localizer::new("en-US", TEST_RESOURCES);
        assert_eq!(en.tr("length", &[("mm", 490.0.into())]), "490.0 mm");
        assert_eq!(en.tr("length", &[("mm", 489.7.into())]), "489.7 mm");
    }

    #[test]
    fn core_errors_are_localized_with_translated_terms() {
        let en = Localizer::new("en-US", &[]);
        let error = Error::NotFound {
            kind: "device",
            id: "-K1".into(),
        };
        assert_eq!(en.localize(&error), "Cannot find device \"-K1\".");
    }

    #[test]
    fn every_core_error_has_an_english_message() {
        let en = Localizer::new("en-US", &[]);
        let errors = [
            Error::NotFound {
                kind: "device",
                id: String::new(),
            },
            Error::Duplicate {
                kind: "designation",
                value: String::new(),
            },
            Error::InvalidValue {
                field: "tag",
                value: String::new(),
            },
            Error::InUse {
                kind: "node",
                id: String::new(),
            },
            Error::TypeMismatch {
                key: String::new(),
                expected: "real",
            },
            Error::NothingToUndo,
            Error::NothingToRedo,
        ];
        for error in errors {
            let message = error.message();
            assert!(en.has(message.id), "missing message {}", message.id);
            for (_, arg) in &message.args {
                if let Arg::Term(id) = arg {
                    assert!(en.has(id), "missing term message {id}");
                }
            }
        }
    }
}
