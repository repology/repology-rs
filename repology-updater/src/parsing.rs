// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

#[cfg(test)]
#[macro_use]
mod testing;

mod package_maker;
mod readers;
mod utils;

pub mod error;
pub mod parser;
pub mod parsers;
