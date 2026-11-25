// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};

use crate::repositories_config::{Repository, Source};

pub fn normalize_path_component(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub struct Storage {
    root_path: PathBuf,
}

impl Storage {
    pub fn new(root_path: &Path) -> Self {
        Self {
            root_path: root_path.to_path_buf(),
        }
    }

    pub fn fetched_path(&self, repository: &Repository, source: &Source) -> PathBuf {
        self.root_path
            .join(&normalize_path_component(&repository.name))
            .join("fetched")
            .join(&normalize_path_component(&source.name))
            .join("state")
    }

    pub fn parsed_path(&self, repository: &Repository) -> PathBuf {
        self.root_path
            .join(&normalize_path_component(&repository.name))
            .join("parsed")
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_path_component() {
        assert_eq!(normalize_path_component("foo/bar"), "foo_bar");
    }
}
