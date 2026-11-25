// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::num::ParseIntError;
use std::time::Duration;

use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub fn deserialize_one_or_many_strings<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    struct MyVisitor;

    impl<'de> Visitor<'de> for MyVisitor {
        type Value = Vec<String>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("one or more items")
        }

        fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(vec![value.to_owned()])
        }

        fn visit_string<E>(self, value: String) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(vec![value])
        }

        fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
        where
            A: SeqAccess<'de>,
        {
            let mut vec = Vec::new();
            while let Some(value) = seq.next_element::<String>()? {
                vec.push(value);
            }
            Ok(vec)
        }
    }

    deserializer.deserialize_any(MyVisitor)
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct BrandColor(String);

impl<'de> Deserialize<'de> for BrandColor {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct BrandColorVisitor;

        impl<'de> Visitor<'de> for BrandColorVisitor {
            type Value = BrandColor;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("color value in RRGGBB form")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                if value.len() == 6 && value.chars().all(|c| c.is_ascii_hexdigit()) {
                    Ok(BrandColor(value.to_string()))
                } else {
                    Err(E::custom("invalid color value"))
                }
            }

            fn visit_string<E>(self, value: String) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                if value.len() == 6 && value.chars().all(|c| c.is_ascii_hexdigit()) {
                    Ok(BrandColor(value))
                } else {
                    Err(E::custom("invalid color value"))
                }
            }
        }

        deserializer.deserialize_any(BrandColorVisitor)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct HumanReadableDuration(Duration);

impl<'de> Deserialize<'de> for HumanReadableDuration {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct DurationVisitor;

        impl<'de> Visitor<'de> for DurationVisitor {
            type Value = HumanReadableDuration;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str(
                    "duration value in seconds or hours/days/weeks with corresponding h/d/w suffix",
                )
            }

            fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
                Ok(HumanReadableDuration(Duration::from_secs(value)))
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                fn inner(value: &str) -> Result<Duration, ParseIntError> {
                    Ok(Duration::from_secs(
                        match value.split_at(value.floor_char_boundary(value.len() - 1)) {
                            (value, "h") => value.parse::<u64>()? * 60 * 60,
                            (value, "d") => value.parse::<u64>()? * 60 * 60 * 24,
                            (value, "w") => value.parse::<u64>()? * 60 * 60 * 24 * 7,
                            _ => value.parse()?,
                        },
                    ))
                }

                Ok(HumanReadableDuration(
                    inner(value).map_err(|_| E::custom("invalid duration"))?,
                ))
            }
        }

        deserializer.deserialize_any(DurationVisitor)
    }
}

impl Serialize for HumanReadableDuration {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_u64(self.0.as_secs())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[test]
    fn test_deseriazlie_one_or_many_strings() {
        #[derive(Deserialize, PartialEq, Eq, Debug)]
        struct Test {
            #[serde(deserialize_with = "deserialize_one_or_many_strings", default)]
            none: Vec<String>,
            #[serde(deserialize_with = "deserialize_one_or_many_strings")]
            empty: Vec<String>,
            #[serde(deserialize_with = "deserialize_one_or_many_strings")]
            one: Vec<String>,
            #[serde(deserialize_with = "deserialize_one_or_many_strings")]
            many: Vec<String>,
        }
        assert_eq!(
            serde_json::from_str::<Test>(r#"{"empty":[], "one": "foo", "many": ["foo", "bar"]}"#)
                .unwrap(),
            Test {
                none: vec![],
                empty: vec![],
                one: vec!["foo".to_string()],
                many: vec!["foo".to_string(), "bar".to_string()],
            }
        );
    }

    #[test]
    fn test_brand_color() {
        let parse = serde_saphyr::from_str::<BrandColor>;
        assert_eq!(parse("FF00FF").unwrap().0, "FF00FF".to_string());
        assert!(parse("\"#FF00FF\"").is_err());
        assert!(parse("FF00F").is_err());
        assert!(parse("FOOBAR").is_err());
        assert!(parse("000000").is_err());
    }

    #[test]
    fn test_human_readable_duration() {
        let parse = serde_saphyr::from_str::<HumanReadableDuration>;
        assert_eq!(parse("123").unwrap().0, Duration::from_secs(123));
        assert_eq!(parse("1h").unwrap().0, Duration::from_secs(60 * 60));
        assert_eq!(parse("1d").unwrap().0, Duration::from_secs(60 * 60 * 24));
        assert_eq!(
            parse("1w").unwrap().0,
            Duration::from_secs(60 * 60 * 24 * 7)
        );
        assert!(parse("1g").is_err());
        assert!(parse("1hd").is_err());
        assert!(parse("h").is_err());
        assert!(parse("").is_err());
        assert!(parse("foo").is_err());
    }
}
