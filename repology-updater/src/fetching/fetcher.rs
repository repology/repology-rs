// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};

use crate::fetching::http::Http;

pub struct FetchStatus {
    #[cfg_attr(
        not(test),
        expect(
            unused,
            reason = "will be used in update process which is not there yet"
        )
    )]
    pub was_modified: bool,
    pub state_path: PathBuf,
    #[allow(
        clippy::type_complexity,
        reason = "because Box<dyn AsyncFnOnce() -> anyhow::Result<()>> doesn't work yet"
    )]
    pub(super) acceptor: Box<
        dyn FnOnce() -> std::pin::Pin<
                Box<dyn std::future::Future<Output = anyhow::Result<()>> + Send + Sync>,
            > + Send
            + Sync,
    >,
}

impl FetchStatus {
    pub async fn accept(self) -> anyhow::Result<()> {
        (self.acceptor)().await
    }
}

#[async_trait::async_trait]
pub trait Fetcher: Send + Sync {
    async fn fetch(&self, path: &Path, http: &Http) -> anyhow::Result<FetchStatus>;
    async fn current_state(&self, path: &Path) -> anyhow::Result<Option<FetchStatus>>;
}
