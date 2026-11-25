// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;
use std::io::{self, BufRead, Lines};
use std::iter::Enumerate;

#[derive(thiserror::Error, Debug)]
pub enum ErrorKind {
    #[error("io operation failed")]
    Io(#[from] io::Error),
    #[error("multiline value not preceeded by a key")]
    MultilineWithoutKey,
    #[error("bad syntax (key: value pair expected)")]
    BadSyntax,
}

#[derive(thiserror::Error, Debug)]
#[error("{kind} at line {line}")]
pub struct Error {
    kind: ErrorKind,
    line: usize,
}

pub struct DebianReader<T> {
    lines: Enumerate<Lines<T>>,
    current_data: HashMap<String, String>,
    current_key: Option<String>,
}

impl<T> DebianReader<T>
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
            current_key: None,
        }
    }
}

impl<T> Iterator for DebianReader<T>
where
    T: BufRead,
{
    type Item = Result<HashMap<String, String>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            match self.lines.next() {
                Some((_line_number, Ok(line))) if line.is_empty() => {
                    // end of entry
                    self.current_key.take();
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
                    // next data line
                    if let Some(line) = line.strip_prefix(' ') {
                        if let Some(key) = &self.current_key {
                            let multiline = self.current_data.get_mut(key).expect("key must exist for it is added to the map along with storing it in current_key");
                            if !multiline.is_empty() {
                                multiline.push('\n');
                            }
                            multiline.push_str(line.trim_start());
                        } else {
                            return Some(Err(Error {
                                kind: ErrorKind::MultilineWithoutKey,
                                line: line_number + 1,
                            }));
                        }
                    } else if let Some((key, value)) = line.split_once(":") {
                        let value = value.trim_start();
                        self.current_key = Some(key.to_string());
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
            A1: a1
            A2: a2
            A3:
             a31
             a32
            A4: a4

            B1: b1
            B2: b2
        "};

        assert_eq!(
            DebianReader::new(BufReader::new(data.as_bytes()))
                .try_collect::<Vec<_>>()
                .unwrap(),
            vec![
                hash_map! {
                    "A1" => "a1",
                    "A2" => "a2",
                    "A3" => "a31\na32",
                    "A4" => "a4",
                },
                hash_map! {
                    "B1" => "b1",
                    "B2" => "b2",
                }
            ]
        );
    }

    #[test]
    fn test_iterator_exhausted() {
        let mut r = DebianReader::new(BufReader::new("k: v\n".as_bytes()));
        assert_matches!(r.next(), Some(Ok(..)));
        assert_matches!(r.next(), None);
        assert_matches!(r.next(), None);
    }

    #[test]
    fn test_empty_lines() {
        assert_eq!(
            DebianReader::new(BufReader::new("\n\nA: a\n\n\nB: b\n\nC: c\n".as_bytes()))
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
        for data in ["A: a", "A: a\n", "A: a\n\n"] {
            assert_eq!(
                DebianReader::new(BufReader::new(data.as_bytes()))
                    .try_collect::<Vec<_>>()
                    .unwrap(),
                vec![hash_map! {"A" => "a"}]
            );
        }
    }

    #[test]
    fn test_empty_multiline() {
        assert_eq!(
            DebianReader::new(BufReader::new("a:\nb: c".as_bytes()))
                .try_collect::<Vec<_>>()
                .unwrap(),
            vec![hash_map! {"a" => "", "b" => "c"}]
        );
    }

    #[test]
    fn test_multiline_from_key_line() {
        assert_eq!(
            DebianReader::new(BufReader::new(
                b"Go-Import-Path: gorgonia.org/tensor,\n github.com/gorgonia/tensor,\n" as &[u8]
            ))
            .try_collect::<Vec<_>>()
            .unwrap(),
            vec![
                hash_map! {"Go-Import-Path" => "gorgonia.org/tensor,\ngithub.com/gorgonia/tensor,"}
            ]
        );
    }

    #[test]
    fn test_multiline_whitespace_normalization() {
        assert_eq!(
            DebianReader::new(BufReader::new(b"foo:  a\n \n  b" as &[u8]))
                .try_collect::<Vec<_>>()
                .unwrap(),
            vec![hash_map! {"foo" => "a\n\nb"}]
        );
    }

    #[test]
    fn test_error_multiline_without_key() {
        let res =
            DebianReader::new(BufReader::new(" foo\nk: v\n".as_bytes())).try_collect::<Vec<_>>();
        assert_matches!(
            res,
            Err(Error {
                kind: ErrorKind::MultilineWithoutKey,
                line: 1
            })
        );
    }

    #[test]
    fn test_error_multiline_after_prev_entry() {
        let res = DebianReader::new(BufReader::new("a: aa\n\n foo\nb: bb".as_bytes()))
            .try_collect::<Vec<_>>();
        assert_matches!(
            res,
            Err(Error {
                kind: ErrorKind::MultilineWithoutKey,
                line: 3
            })
        );
    }

    #[test]
    fn test_error_bad_syntax() {
        let res =
            DebianReader::new(BufReader::new("a: a\nfoobar\n".as_bytes())).try_collect::<Vec<_>>();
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
            DebianReader::new(BufReader::new(b"a: a\nb: \xff\n" as &[u8])).try_collect::<Vec<_>>();
        assert_matches!(
            res,
            Err(Error {
                kind: ErrorKind::Io(..),
                line: 2
            })
        );
    }
}
