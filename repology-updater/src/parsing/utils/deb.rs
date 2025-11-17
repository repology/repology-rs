// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

#![allow(dead_code)]

use std::borrow::Cow;
use std::cmp::Ordering;
use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

use libversion::version_compare2;

use repology_common::PackageFlags;

const DEFAULT_GARBAGE_WORDS: &[&str] = &[
    "debian", "dfsg", "ds", "mx", "nmu", "pristine", "repack", "stable", "ubuntu",
];

static SPLIT_REGEX: LazyLock<Regex> = LazyLock::new(|| Regex::new("[+~-]+").unwrap());
static GOOD_PRERELEASE_LONG_PART_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new("^[+~-]+(?:alpha|beta|rc|dev|pre[a-z]*)[.0-9]*$")
        .case_insensitive(true)
        .build()
        .unwrap()
});
static GOOD_PRERELEASE_SHORT_PART_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new("^~[ab][0-9]{0,2}$")
        .case_insensitive(true)
        .build()
        .unwrap()
});
static GOOD_POSTRELEASE_PART_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new("^[+-]+(post[a-z]*)[.0-9]*$")
        .case_insensitive(true)
        .build()
        .unwrap()
});
static ALPHABETIC_REGEX: LazyLock<Regex> = LazyLock::new(|| Regex::new("[a-zA-Z]").unwrap());
static POST_ALPHABETIC_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("[+][a-zA-Z]").unwrap());

fn split_by_prefix<'h>(regex: &Regex, haystack: &'h str) -> Vec<&'h str> {
    // TODO: convert this into Iterator implementation
    let mut res = vec![];

    let mut prev: usize = 0;
    for mat in regex.find_iter(haystack) {
        if mat.start() > prev {
            res.push(&haystack[prev..mat.start()]);
            prev = mat.start();
        }
    }

    if prev < haystack.len() {
        res.push(&haystack[prev..]);
    }

    res
}

pub struct DebianVersionNormalizer {
    garbage_part_regex: Regex,
    embedded_garbage_regex: Regex,
}

impl Default for DebianVersionNormalizer {
    fn default() -> Self {
        DebianVersionNormalizer::new(&[] as &[&str])
            .expect("default regular expressions should be valid")
    }
}

impl DebianVersionNormalizer {
    pub fn new(extra_garbage_words: &[impl AsRef<str>]) -> anyhow::Result<Self> {
        let mut garbage_words = Vec::from(DEFAULT_GARBAGE_WORDS);
        //garbage_words.extend(extra_garbage_words);
        extra_garbage_words
            .iter()
            .map(AsRef::<str>::as_ref)
            .collect_into(&mut garbage_words);
        let mut embedded_garbage_words = garbage_words.clone();
        embedded_garbage_words.extend(["is", "real", "revert"]);

        Ok(Self {
            garbage_part_regex: RegexBuilder::new(&format!(
                "^[+~-]+(?:{})[.0-9]*$",
                garbage_words
                    .into_iter()
                    .intersperse("|")
                    .collect::<String>()
            ))
            .case_insensitive(true)
            .build()?,
            embedded_garbage_regex: Regex::new(&format!(
                "(?:{})",
                embedded_garbage_words
                    .into_iter()
                    .intersperse("|")
                    .collect::<String>()
            ))?,
        })
    }

    pub fn normalize<'a>(&self, version: &'a str) -> (Cow<'a, str>, PackageFlags) {
        // Epoch and revision
        let version = version.split_once(':').map(|lr| lr.1).unwrap_or(version);
        let version = version.rsplit_once('-').map(|lr| lr.0).unwrap_or(version); // XXX: check and return error?

        let mut flags = PackageFlags::empty();

        // Process parts
        let parts = split_by_prefix(&SPLIT_REGEX, version);
        let mut version = Cow::from(parts[0]);
        let mut alphabetic_parts_count: usize = 0;

        for part in &parts[1..] {
            if self.garbage_part_regex.is_match(part) {
                // Garbage parts which have nothing to do with upstream
                // version, such as `+dfsg1`. Drop these.
                continue;
            }

            // Count parts which contain letters
            let mut alphabetic_part_pos: Option<usize> = None;
            if ALPHABETIC_REGEX.is_match(part) {
                alphabetic_part_pos = Some(alphabetic_parts_count);
                alphabetic_parts_count += 1;
            }

            // Allowed meaningful prerelease parts, such as `~beta2`
            if GOOD_PRERELEASE_LONG_PART_REGEX.is_match(part) {
                flags |= PackageFlags::Devel;
                version.to_mut().push_str(part);
                continue;
            }

            // Allowed meaningful prerelease short parts, such as `~b2`
            if GOOD_PRERELEASE_SHORT_PART_REGEX.is_match(part) {
                flags |= PackageFlags::Devel;
                version.to_mut().push_str(part);
                continue;
            }

            // Allowed meaningful postrelease parts, such as `-patch1`
            if GOOD_POSTRELEASE_PART_REGEX.is_match(part) {
                version.to_mut().push_str(part);
                continue;
            }

            // Pre-snapshots. Marked incorrect as the "future" version they
            // are based on is made up, with the exception of when it's equal
            // to 0 which indicates that upstream has no official releases
            // XXX: may also be ~~alpha1 or ~beta1 or ~rc which should be treated
            // normally
            if part.starts_with('~') {
                if version_compare2(parts[0], "0") == Ordering::Equal {
                    flags |= PackageFlags::Ignore;
                } else {
                    flags |= PackageFlags::Incorrect;
                }
                version.to_mut().push_str(part);
                continue;
            }

            //
            // The remaining cases are (assumed) post-snapshots
            //

            // Special handling for post- suffixes which start with letter,
            // such as `1.1+git20210203`. These are marked ANY_IS_PATCH to
            // compare greater than e.g. `1.1`, respecting intended `+`
            // behavior. Unfortunately, we can only handle first such suffix
            if alphabetic_part_pos == Some(0) && POST_ALPHABETIC_REGEX.is_match(part) {
                flags |= PackageFlags::AnyIsPatch;
            }

            flags |= PackageFlags::Ignore;
            version.to_mut().push_str(part);
        }

        if self.embedded_garbage_regex.is_match(&version) {
            // Remaining garbage bits which cannot be separated from upstream
            // version. Always incorrect.
            flags |= PackageFlags::Incorrect;
        }

        (version, flags)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use repology_common::PackageFlags as Pf;

    use super::DebianVersionNormalizer as DVN;
    use super::*;

    #[test]
    fn test_split_by_prefix() {
        assert_eq!(
            split_by_prefix(&Regex::new("ba").unwrap(), "foobarbaz"),
            vec!["foo", "bar", "baz"]
        );
        assert_eq!(
            split_by_prefix(&Regex::new("ba").unwrap(), "bababa"),
            vec!["ba", "ba", "ba"]
        );
    }

    #[test]
    fn test_basic() {
        assert_eq!(
            DVN::default().normalize("1.2.3-1"),
            ("1.2.3".into(), Pf::empty())
        )
    }

    #[test]
    fn test_revision() {
        assert_eq!(
            DVN::default().normalize("1.2.3-1.2.3"),
            ("1.2.3".into(), Pf::empty())
        );
    }

    #[test]
    fn test_revision_is_not_greedy() {
        assert_eq!(DVN::default().normalize("1-2-3-4").0, "1-2-3");
    }

    #[test]
    #[ignore = "cannot tell this case from snapshots like 1-20210101"]
    fn test_minus_parts_do_not_produce_extra_flags() {
        assert_eq!(DVN::default().normalize("1-2-3-4").1, Pf::empty());
    }

    #[test]
    fn test_epoch() {
        assert_eq!(
            DVN::default().normalize("1:1.2.3-1"),
            ("1.2.3".into(), Pf::empty())
        );
    }
    #[test]
    fn test_garbage_suffixes() {
        for suffix in &["+dfsg", "+dfsg1", "+dfsg1.3", "+ds3"] {
            assert_eq!(
                DVN::default().normalize(&format!("1.1.2{suffix}-2")),
                ("1.1.2".into(), Pf::empty())
            );
        }
    }

    #[test]
    fn test_inseparable_garbage() {
        assert_eq!(
            DVN::default().normalize("1.1.2dfsg3"),
            ("1.1.2dfsg3".into(), Pf::Incorrect)
        );
    }

    #[test]
    fn test_suffixes() {
        for (version, expected_flags) in [
            // known good prerelease suffixes
            ("1.1.2~alpha1", Pf::Devel),
            ("1.1.2-alpha1", Pf::Devel),
            ("1.1.2+alpha1", Pf::Devel),
            ("1.1.2++alpha1", Pf::Devel),
            ("1.1.2~beta1", Pf::Devel),
            ("1.1.2-beta1", Pf::Devel),
            ("1.1.2+beta1", Pf::Devel),
            ("1.1.2++beta1", Pf::Devel),
            ("1.1.2~rc1", Pf::Devel),
            ("1.1.2-rc1", Pf::Devel),
            ("1.1.2+rc1", Pf::Devel),
            ("1.1.2++rc1", Pf::Devel),
            ("1.1.2~beta.1", Pf::Devel),
            ("1.1.2-beta.1", Pf::Devel),
            ("1.1.2+beta.1", Pf::Devel),
            ("1.1.2++beta.1", Pf::Devel),
            ("1.1.2~beta", Pf::Devel),
            ("1.1.2-beta", Pf::Devel),
            ("1.1.2+beta", Pf::Devel),
            ("1.1.2++beta", Pf::Devel),
            // known good postrelease suffixes
            ("1.1.2+post1", Pf::empty()),
            ("1.1.2-post1", Pf::empty()),
            // good short prerelease suffixes (we know it's prerelease by ~)
            ("1.1.2~a", Pf::Devel),
            ("1.1.2~b", Pf::Devel),
            ("1.1.2~a1", Pf::Devel),
            ("1.1.2~b1", Pf::Devel),
            // not supported, but may be depending on amount of false positives
            //("1.1.2~a.1", Pf::Devel)
            // not supported, but may be depending on amount of false positives
            //("1.1.2~b.1", Pf::Devel)

            // unknown pre suffixes
            ("1.1.2~c1", Pf::Incorrect),
            ("1.1.2~git20210101", Pf::Incorrect),
            ("1.1.2~20210101", Pf::Incorrect),
            ("1.1.2~b20212121", Pf::Incorrect),
            // unknown pre suffixes, but version is 0
            ("0~c1", Pf::Ignore),
            ("0~git20210101", Pf::Ignore),
            ("0~20210101", Pf::Ignore),
            ("0~b20212121", Pf::Ignore),
            // unknown post suffixes
            ("1.1.2+c1", Pf::Ignore | Pf::AnyIsPatch),
            ("1.1.2+git20210101", Pf::Ignore | Pf::AnyIsPatch),
            ("1.1.2+20210101+git20210101", Pf::Ignore | Pf::AnyIsPatch),
            ("1.1.2+20210101", Pf::Ignore),
            // "really" crap instead of epochs
            ("2really1", Pf::Incorrect),
            ("2is1", Pf::Incorrect),
            ("2.is.really.1", Pf::Incorrect),
        ] {
            assert_eq!(
                DVN::default().normalize(&format!("{version}-1")),
                (version.into(), expected_flags)
            );
        }
    }

    #[test]
    fn test_real_world() {
        for (version, expected_version, expected_flags) in [
            (
                "1.0.0+git20170913.6.c70cbf6-4",
                "1.0.0+git20170913.6.c70cbf6",
                Pf::Ignore | Pf::AnyIsPatch,
            ),
            // yubioath-desktop
            ("5.0.4+post1-1", "5.0.4+post1", Pf::empty()),
            // pgzero
            ("1.2.post4+dfsg-2", "1.2.post4", Pf::empty()),
            // aircrack-ng
            ("1:1.2-0~rc4-2", "1.2-0~rc4", Pf::Devel | Pf::Ignore),
            // alsamixergui
            ("0.9.0rc2-1-10", "0.9.0rc2-1", Pf::Ignore),
            // anki
            ("2.1.0+dfsg~b36-1", "2.1.0~b36", Pf::Devel),
            // apertium-id-ms
            ("0.1.1~r57551-2", "0.1.1~r57551", Pf::Incorrect),
            // apmod:auth-tkt
            ("2.3.99~b1-1", "2.3.99~b1", Pf::Devel),
            // brltty
            ("6.4~pre-1", "6.4~pre", Pf::Devel),
            // fritzing-parts
            ("0.9.6~unreleased-1", "0.9.6~unreleased", Pf::Incorrect),
            // libcdio-paranoia
            ("10.2+2.0.1-dmo1", "10.2+2.0.1", Pf::Ignore),
            // goldendict
            (
                "1.5.0~rc2+git20210630+ds-2",
                "1.5.0~rc2+git20210630",
                Pf::Devel | Pf::Ignore,
            ),
        ] {
            assert_eq!(
                DVN::default().normalize(version),
                (expected_version.into(), expected_flags)
            );
        }
    }

    // checks for existence of specified flags, ignores other flags
    #[test]
    fn test_real_world_weak() {
        for (version, expected_version, expected_flags) in [
            // cataclysm-dda
            ("0.F-2-1", "0.F-2", Pf::empty()),
            // nim
            ("1.4.6+really1.4.2-2", "1.4.6+really1.4.2", Pf::Incorrect),
            // aephea
            ("12-248-3", "12-248", Pf::empty()),
            // airstrike
            ("0.99+1.0pre6a-10", "0.99+1.0pre6a", Pf::Ignore),
            // gmap
            ("2021-08-25+ds-1", "2021-08-25", Pf::empty()),
            // kdeconnect
            (
                "21.08.1+p20.04+tstable+git20210921.0023-0",
                "21.08.1+p20.04+tstable+git20210921.0023",
                Pf::Ignore,
            ),
        ] {
            let (normalized_version, flags) = DVN::default().normalize(version);
            assert_eq!(normalized_version, expected_version);
            assert_eq!(flags & expected_flags, expected_flags);
        }
    }

    #[test]
    fn test_extra_garbage_words() {
        assert_eq!(
            DVN::default().normalize("1.1.2+foofoofoo"),
            ("1.1.2+foofoofoo".into(), Pf::Ignore | Pf::AnyIsPatch)
        );
        assert_eq!(
            DVN::default().normalize("1.1.2+foofoofoo1"),
            ("1.1.2+foofoofoo1".into(), Pf::Ignore | Pf::AnyIsPatch)
        );
        assert_eq!(
            DVN::new(&["foofoofoo"])
                .unwrap()
                .normalize("1.1.2+foofoofoo"),
            ("1.1.2".into(), Pf::empty())
        );
        assert_eq!(
            DVN::new(&["foofoofoo"])
                .unwrap()
                .normalize("1.1.2+foofoofoo1"),
            ("1.1.2".into(), Pf::empty())
        );
    }

    #[test]
    fn test_cow() {
        assert!(Cow::is_borrowed(&DVN::default().normalize("1.2.3-1").0),);
    }
}
