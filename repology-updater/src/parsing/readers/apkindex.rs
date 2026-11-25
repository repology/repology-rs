// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

#![allow(dead_code, reason = "will be used in parser which is not there yet")]

use std::collections::HashMap;
use std::io::{self, BufRead, Lines};
use std::iter::Enumerate;

#[derive(thiserror::Error, Debug)]
pub enum ErrorKind {
    #[error("io operation failed")]
    Io(#[from] io::Error),
    #[error("bad syntax (k:value pair expected)")]
    BadSyntax,
}

#[derive(thiserror::Error, Debug)]
#[error("{kind} at line {line}")]
pub struct Error {
    kind: ErrorKind,
    line: usize,
}

pub struct ApkIndexReader<T> {
    lines: Enumerate<Lines<T>>,
    current_data: HashMap<String, String>,
}

impl<T> ApkIndexReader<T>
where
    T: BufRead,
{
    pub fn new(reader: T) -> Self
    where
        T: BufRead,
    {
        Self {
            lines: reader.lines().enumerate(),
            current_data: HashMap::new(),
        }
    }
}

impl<T> Iterator for ApkIndexReader<T>
where
    T: BufRead,
{
    type Item = Result<HashMap<String, String>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            match self.lines.next() {
                Some((_line_number, Ok(line))) if line.is_empty() => {
                    // end of entry
                    if !self.current_data.is_empty() {
                        return Some(Ok(std::mem::take(&mut self.current_data)));
                    }
                }
                None => {
                    // end of file
                    if !self.current_data.is_empty() {
                        return Some(Ok(std::mem::take(&mut self.current_data)));
                    } else {
                        return None;
                    }
                }
                Some((line_number, Ok(line))) => {
                    // XXX: should 1-char key length requiremen be mandatory?
                    if let Some((key, value)) = line.split_once(":")
                        && key.len() == 1
                    {
                        self.current_data.insert(key.to_string(), value.to_string());
                    } else {
                        return Some(Err(Error {
                            kind: ErrorKind::BadSyntax,
                            line: line_number + 1,
                        }));
                    }
                }
                Some((line_number, Err(err))) => {
                    return Some(Err(Error {
                        kind: ErrorKind::Io(err),
                        line: line_number + 1,
                    }));
                }
            }
        }
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use std::assert_matches;
    use std::io::BufReader;

    use indoc::indoc;

    use super::*;

    macro_rules! hash_map {
        {$($k:expr => $v:expr),* $(,)?} => {
            HashMap::<String, String>::from([$((($k).into(), ($v).into()),)*])
        };
    }

    #[test]
    fn test_basic() {
        let data = indoc! {"
            A:a1
            B:b1

            A:a2
            C:c2
        "};

        assert_eq!(
            ApkIndexReader::new(BufReader::new(data.as_bytes()))
                .try_collect::<Vec<_>>()
                .unwrap(),
            vec![
                hash_map! {
                    "A" => "a1",
                    "B" => "b1",
                },
                hash_map! {
                    "A" => "a2",
                    "C" => "c2",
                }
            ]
        );
    }

    #[test]
    fn test_iterator_exhausted() {
        let mut r = ApkIndexReader::new(BufReader::new("k:v\n".as_bytes()));
        assert_matches!(r.next(), Some(Ok(..)));
        assert_matches!(r.next(), None);
        assert_matches!(r.next(), None);
    }

    #[test]
    fn test_empty_lines() {
        assert_eq!(
            ApkIndexReader::new(BufReader::new("\n\nA:a\n\n\nB:b\n\nC:c\n".as_bytes()))
                .try_collect::<Vec<_>>()
                .unwrap(),
            vec![
                hash_map! {"A" => "a"},
                hash_map! {"B" => "b"},
                hash_map! {"C" => "c"},
            ]
        );
    }

    #[test]
    fn test_newlines_at_eof() {
        for data in ["A:a", "A:a\n", "A:a\n\n"] {
            assert_eq!(
                ApkIndexReader::new(BufReader::new(data.as_bytes()))
                    .try_collect::<Vec<_>>()
                    .unwrap(),
                vec![hash_map! {"A" => "a"}]
            );
        }
    }

    #[test]
    fn test_error_bad_syntax_no_colon() {
        let res =
            ApkIndexReader::new(BufReader::new("a:a\nbb\n".as_bytes())).try_collect::<Vec<_>>();
        assert_matches!(
            res,
            Err(Error {
                kind: ErrorKind::BadSyntax,
                line: 2
            })
        );
    }

    #[test]
    fn test_error_bad_syntax_long_key() {
        let res =
            ApkIndexReader::new(BufReader::new("a:a\nbb:b\n".as_bytes())).try_collect::<Vec<_>>();
        assert_matches!(
            res,
            Err(Error {
                kind: ErrorKind::BadSyntax,
                line: 2
            })
        );
    }

    #[test]
    fn test_error_bad_unicode() {
        let res =
            ApkIndexReader::new(BufReader::new(b"a:a\nb:\xff\n" as &[u8])).try_collect::<Vec<_>>();
        assert_matches!(
            res,
            Err(Error {
                kind: ErrorKind::Io(..),
                line: 2
            })
        );
    }
}
