//! What the AI reports about each document. It never contains a final deadline.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactsFile {
    pub documents: Vec<Document>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Document {
    /// Path relative to the folder that holds facts.json.
    pub file: String,
    pub kind: Kind,
    pub title: String,
    #[serde(default)]
    pub other_party: Option<String>,
    /// Two-letter code, such as "en".
    pub language: String,
    /// The `file` of the document this one changes, if any.
    #[serde(default)]
    pub amends: Option<String>,
    #[serde(default)]
    pub facts: Vec<Fact>,
    #[serde(default)]
    pub unclear: Vec<Unclear>,
}

/// The id of the question about a document that `scan` couldn't read.
pub const NOT_READ: &str = "not-read";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Contract,
    Warranty,
    Insurance,
    Id,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    /// Groups the facts behind one deadline, such as "gym-membership".
    pub obligation_id: String,
    #[serde(rename = "type")]
    pub fact_type: FactType,
    /// Dates as YYYY-MM-DD, periods as a whole number, auto_renews as "true" or
    /// "false", notice_anchor as end_of_term, end_of_month, end_of_quarter,
    /// end_of_year or any_time.
    pub value: String,
    /// Periods only: days, business_days, weeks, months or years.
    #[serde(default)]
    pub unit: Option<crate::dates::Unit>,
    /// Exact words from the document.
    pub quote: String,
    /// PDFs only.
    #[serde(default)]
    pub page: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FactType {
    StartDate,
    EndDate,
    ExpiryDate,
    PurchaseDate,
    Duration,
    NoticePeriod,
    NoticeAnchor,
    AutoRenews,
    RenewalLength,
    TrialEnd,
    NoticeMethod,
    ReceivedByRule,
}

impl FactType {
    pub fn label(self) -> &'static str {
        match self {
            Self::StartDate => "start date",
            Self::EndDate => "end date",
            Self::ExpiryDate => "expiry date",
            Self::PurchaseDate => "purchase date",
            Self::Duration => "length",
            Self::NoticePeriod => "notice period",
            Self::NoticeAnchor => "what the notice counts back to",
            Self::AutoRenews => "automatic renewal",
            Self::RenewalLength => "renewal length",
            Self::TrialEnd => "trial end",
            Self::NoticeMethod => "how to give notice",
            Self::ReceivedByRule => "when notice must arrive",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Unclear {
    pub obligation_id: String,
    pub question: String,
    #[serde(default)]
    pub quote: String,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub options: Vec<String>,
}

/// The JSON schema an AI reader must follow.
pub fn schema() -> serde_json::Value {
    schemars::schema_for!(FactsFile).to_value()
}
