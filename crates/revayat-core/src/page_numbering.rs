use serde::{Deserialize, Serialize};

/// The supported Word section-level page-number formats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PageNumberFormat {
    #[default]
    Decimal,
    LowerRoman,
    UpperRoman,
}

/// An explicit format or restart. Absence means decimal numbering without a
/// restart, just as for books extracted by earlier versions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PageNumbering {
    pub format: PageNumberFormat,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<u32>,
}

impl PageNumbering {
    pub fn is_default(&self) -> bool {
        self.format == PageNumberFormat::Decimal && self.start.is_none()
    }

    /// Word accepts a nonnegative start; the OOXML SDK represents it as an
    /// Int32. Keep the interoperable range rather than overflow an editor.
    pub fn valid_start(&self) -> bool {
        self.start.is_none_or(|start| start <= i32::MAX as u32)
    }
}
