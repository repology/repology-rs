// SPDX-FileCopyrightText: Copyright 2024 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::fmt;

use bitflags::bitflags;
use serde::{Deserialize, Serialize};

bitflags! {
    #[derive(Default, PartialEq, Clone, Copy, Eq)]
    pub struct PackageFlags: u64 {
        const Remove     = 1 << 0;
        const Devel      = 1 << 1;
        const Ignore     = 1 << 2;
        const Incorrect  = 1 << 3;
        const Untrusted  = 1 << 4;
        const NoScheme   = 1 << 5;
        const Rolling    = 1 << 7;
        const Sink       = 1 << 8;
        const Legacy     = 1 << 9;
        const PIsPatch   = 1 << 10;
        const AnyIsPatch = 1 << 11;
        const Trace      = 1 << 12;
        const WeakDevel  = 1 << 13;
        const Stable     = 1 << 14;
        const AltVer     = 1 << 15;
        const Vulnerable = 1 << 16;
        const AltScheme  = 1 << 17;
        const NoLegacy   = 1 << 18;
        const Outdated   = 1 << 19;
        const Recalled   = 1 << 20;
    }
}

impl fmt::Debug for PackageFlags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> Result<(), fmt::Error> {
        if self.is_empty() {
            write!(f, "0x0")
        } else {
            self.iter_names()
                .map(|(name, _)| name)
                .intersperse(" | ")
                .try_for_each(|s| write!(f, "{}", s))
        }
    }
}

impl Serialize for PackageFlags {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_u64(self.bits())
    }
}

impl<'de> Deserialize<'de> for PackageFlags {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct Visitor;

        impl serde::de::Visitor<'_> for Visitor {
            type Value = u64;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("unsigned integer")
            }

            fn visit_u8<E>(self, value: u8) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(value.into())
            }

            fn visit_u16<E>(self, value: u16) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(value.into())
            }

            fn visit_u32<E>(self, value: u32) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(value.into())
            }

            fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(value)
            }
        }

        let bits = deserializer.deserialize_u64(Visitor)?;
        Self::from_bits(bits).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "invalid PackageFlags bits {:b} in {:b}",
                bits & !Self::all().bits(),
                bits
            ))
        })
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use super::*;

    #[test]
    fn test_debug_none() {
        assert_eq!(format!("{:?}", PackageFlags::empty()), "0x0".to_string());
    }

    #[test]
    fn test_debug_one() {
        assert_eq!(format!("{:?}", PackageFlags::Remove), "Remove".to_string());
    }

    #[test]
    fn test_debug_many() {
        assert_eq!(
            format!("{:?}", PackageFlags::Remove | PackageFlags::Devel),
            "Remove | Devel".to_string()
        );
    }

    #[test]
    fn test_serde() {
        for sample in [
            PackageFlags::empty(),
            PackageFlags::Remove | PackageFlags::Devel,
            PackageFlags::all(),
        ] {
            let json = serde_json::to_string(&sample).unwrap();
            let parsed: PackageFlags = serde_json::from_str(&json).unwrap();
            assert_eq!(sample, parsed);
        }
    }

    #[test]
    fn test_serde_error() {
        assert_eq!(
            serde_json::from_str::<PackageFlags>("2147483648")
                .unwrap_err()
                .to_string(),
            "invalid PackageFlags bits 10000000000000000000000000000000 in 10000000000000000000000000000000"
        );
        assert!(
            serde_json::from_str::<PackageFlags>("-1")
                .unwrap_err()
                .to_string()
                .contains("invalid type")
        );
        assert!(
            serde_json::from_str::<PackageFlags>("\"foo\"")
                .unwrap_err()
                .to_string()
                .contains("invalid type")
        );
    }
}
