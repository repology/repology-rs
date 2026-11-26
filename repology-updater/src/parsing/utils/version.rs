// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

const MAX_STRIPS: usize = 10;

#[derive(Clone, Copy)]
enum Strip {
    Left(&'static str),
    LeftGreedy(&'static str),
    Right(&'static str),
    RightGreedy(&'static str),
}

impl Strip {
    fn apply(self, version: &str) -> &str {
        match self {
            Self::Left(separator) => version
                .split_once(separator)
                .map_or(version, |(_, right)| right),
            Self::LeftGreedy(separator) => version
                .rsplit_once(separator)
                .map_or(version, |(_, right)| right),
            Self::Right(separator) => version
                .rsplit_once(separator)
                .map_or(version, |(left, _)| left),
            Self::RightGreedy(separator) => version
                .split_once(separator)
                .map_or(version, |(left, _)| left),
        }
    }
}

#[must_use]
pub struct VersionStripper {
    // can't just use Vec here since we want constness
    strips: [Option<Strip>; MAX_STRIPS],
    len: usize,
}

const impl Default for VersionStripper {
    fn default() -> Self {
        Self {
            strips: [None; MAX_STRIPS],
            len: 0,
        }
    }
}

#[allow(unused, reason = "may be used in future parsers")]
impl VersionStripper {
    const fn push(mut self, strip: Strip) -> Self {
        assert!(self.len < MAX_STRIPS, "too many version strips");
        self.strips[self.len] = Some(strip);
        self.len += 1;
        self
    }

    pub const fn strip_left(self, separator: &'static str) -> Self {
        self.push(Strip::Left(separator))
    }

    pub const fn strip_left_greedy(self, separator: &'static str) -> Self {
        self.push(Strip::LeftGreedy(separator))
    }

    pub const fn strip_right(self, separator: &'static str) -> Self {
        self.push(Strip::Right(separator))
    }

    pub const fn strip_right_greedy(self, separator: &'static str) -> Self {
        self.push(Strip::RightGreedy(separator))
    }

    #[must_use]
    pub fn apply<'a>(&self, version: &'a str) -> &'a str {
        let mut version = version;
        for strip in self.strips[..self.len].iter().flatten() {
            version = strip.apply(version);
        }
        version
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use super::*;

    #[test]
    fn test_version_stripper_basic() {
        let stripper = VersionStripper::default().strip_left(",");
        assert_eq!(stripper.apply("123"), "123");
        assert_eq!(stripper.apply("1,2"), "2");
        assert_eq!(stripper.apply("1,2,3"), "2,3");

        let stripper = VersionStripper::default().strip_left_greedy(",");
        assert_eq!(stripper.apply("123"), "123");
        assert_eq!(stripper.apply("1,2"), "2");
        assert_eq!(stripper.apply("1,2,3"), "3");

        let stripper = VersionStripper::default().strip_right(",");
        assert_eq!(stripper.apply("123"), "123");
        assert_eq!(stripper.apply("1,2"), "1");
        assert_eq!(stripper.apply("1,2,3"), "1,2");

        let stripper = VersionStripper::default().strip_right_greedy(",");
        assert_eq!(stripper.apply("123"), "123");
        assert_eq!(stripper.apply("1,2"), "1");
        assert_eq!(stripper.apply("1,2,3"), "1");
    }

    #[test]
    fn test_version_stripper_order() {
        let stripper = VersionStripper::default().strip_left(",").strip_left(".");
        assert_eq!(stripper.apply("1,2.3,4.5"), "3,4.5");

        let stripper = VersionStripper::default().strip_left(".").strip_left(",");
        assert_eq!(stripper.apply("1,2.3,4.5"), "4.5");
    }

    #[test]
    fn test_version_stripper_const() {
        const STRIPPER: VersionStripper =
            VersionStripper::default().strip_left(",").strip_right(":");
        assert_eq!(STRIPPER.apply("1,2:3"), "2");
    }
}
