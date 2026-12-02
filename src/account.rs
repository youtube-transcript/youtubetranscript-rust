use reqwest::Method;

use crate::client::{Client, Req};
use crate::error::Result;
use crate::types::Usage;

/// Account endpoints. Get it with [`Client::account`].
pub struct Account<'a> {
    pub(crate) client: &'a Client,
}

impl Account<'_> {
    /// `GET /v1/usage`: credits, free quota and limits.
    pub fn usage(&self) -> Result<Usage> {
        let raw = self
            .client
            .send(&Req::new(Method::GET, "/v1/usage".into()))?;
        Usage::from_value(raw.json()?)
    }
}
