// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use serde::Deserializer;
use serde::de::{SeqAccess, Visitor};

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
}
