// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use serde::{Deserializer, Serialize, Serializer};

use serde_saphyr::FlowSeq;
use serde_with::{
    DeserializeAs, OneOrMany, SerializeAs,
    formats::{PreferMany, PreferOne},
    ser::SerializeAsWrap,
};

pub struct FlowSeqOneOrMany<T, F = PreferMany>(std::marker::PhantomData<(T, F)>);

impl<'de, T, U, F> DeserializeAs<'de, FlowSeq<Vec<T>>> for FlowSeqOneOrMany<U, F>
where
    U: DeserializeAs<'de, T>,
{
    fn deserialize_as<D>(deserializer: D) -> Result<FlowSeq<Vec<T>>, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(FlowSeq(OneOrMany::<U>::deserialize_as(deserializer)?))
    }
}

impl<T, U> SerializeAs<FlowSeq<Vec<T>>> for FlowSeqOneOrMany<U, PreferMany>
where
    U: SerializeAs<T>,
{
    fn serialize_as<S>(source: &FlowSeq<Vec<T>>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        FlowSeq(SerializeAsWrap::<Vec<T>, Vec<U>>::new(&source.0)).serialize(serializer)
    }
}

impl<T, U> SerializeAs<FlowSeq<Vec<T>>> for FlowSeqOneOrMany<U, PreferOne>
where
    U: SerializeAs<T>,
{
    fn serialize_as<S>(source: &FlowSeq<Vec<T>>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        if source.0.len() == 1 {
            U::serialize_as(&source.0[0], serializer)
        } else {
            FlowSeq(SerializeAsWrap::<Vec<T>, Vec<U>>::new(&source.0)).serialize(serializer)
        }
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use indoc::indoc;
    use serde::Deserialize;
    use serde_with::serde_as;

    use super::*;

    #[test]
    fn test_deserialize_one_or_many() {
        #[serde_as]
        #[derive(Deserialize, PartialEq, Eq, Debug)]
        struct Test {
            #[serde_as(as = "FlowSeqOneOrMany<_>")]
            one: FlowSeq<Vec<String>>,
            #[serde_as(as = "FlowSeqOneOrMany<_>")]
            many: FlowSeq<Vec<String>>,
        }
        assert_eq!(
            serde_json::from_str::<Test>(indoc! {r#"
                {
                    "one": "foo",
                    "many": ["foo", "bar"]
                }
            "#})
            .unwrap(),
            Test {
                one: FlowSeq(vec!["foo".to_string()]),
                many: FlowSeq(vec!["foo".to_string(), "bar".to_string()]),
            }
        );
    }
}
