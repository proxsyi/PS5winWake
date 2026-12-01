//! Pure parsing/serialization for the one-time-learned PS5 wake target.
//! File I/O and the default on-disk path live in `windows_wake_config`
//! (Windows-only); this module has no I/O so its format is testable on
//! any host.

use crate::{BdAddr, ParseBdAddrError};

/// The addresses learned once (via controller USB read or manual entry)
/// and reused for every subsequent wake attempt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SavedTarget {
    /// The PS5's Bluetooth address (the page/connect target).
    pub ps5_address: BdAddr,
    /// The paired controller's own Bluetooth address (the spoof target).
    pub controller_address: BdAddr,
}

/// A malformed saved-target file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SavedTargetParseError {
    MissingField(&'static str),
    InvalidAddress {
        field: &'static str,
        source: ParseBdAddrError,
    },
}

impl std::fmt::Display for SavedTargetParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingField(name) => write!(f, "missing field: {name}"),
            Self::InvalidAddress { field, source } => {
                write!(f, "invalid address in field {field}: {source}")
            }
        }
    }
}

impl std::error::Error for SavedTargetParseError {}

const PS5_ADDRESS_KEY: &str = "ps5_bd_addr";
const CONTROLLER_ADDRESS_KEY: &str = "controller_bd_addr";

/// Serializes to a simple, human-editable `key=value` text format.
pub fn serialize_saved_target(target: &SavedTarget) -> String {
    format!(
        "# PS5Wake saved target. Edit addresses by hand if needed; both\n\
         # must be in standard MSB-first notation (e.g. AA:BB:CC:DD:EE:FF).\n\
         {PS5_ADDRESS_KEY}={}\n\
         {CONTROLLER_ADDRESS_KEY}={}\n",
        target.ps5_address.to_human_string(),
        target.controller_address.to_human_string(),
    )
}

/// Parses the `key=value` text format produced by [`serialize_saved_target`].
pub fn parse_saved_target(text: &str) -> Result<SavedTarget, SavedTargetParseError> {
    let mut ps5_address: Option<BdAddr> = None;
    let mut controller_address: Option<BdAddr> = None;

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key == PS5_ADDRESS_KEY {
            ps5_address = Some(BdAddr::parse_human_notation(value).map_err(|source| {
                SavedTargetParseError::InvalidAddress {
                    field: PS5_ADDRESS_KEY,
                    source,
                }
            })?);
        } else if key == CONTROLLER_ADDRESS_KEY {
            controller_address = Some(BdAddr::parse_human_notation(value).map_err(|source| {
                SavedTargetParseError::InvalidAddress {
                    field: CONTROLLER_ADDRESS_KEY,
                    source,
                }
            })?);
        }
    }

    Ok(SavedTarget {
        ps5_address: ps5_address.ok_or(SavedTargetParseError::MissingField(PS5_ADDRESS_KEY))?,
        controller_address: controller_address
            .ok_or(SavedTargetParseError::MissingField(CONTROLLER_ADDRESS_KEY))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_serialize_and_parse() {
        let target = SavedTarget {
            ps5_address: BdAddr::parse_human_notation("AA:BB:CC:DD:EE:FF").unwrap(),
            controller_address: BdAddr::parse_human_notation("11:22:33:44:55:66").unwrap(),
        };
        let text = serialize_saved_target(&target);
        let parsed = parse_saved_target(&text).unwrap();
        assert_eq!(parsed, target);
    }

    #[test]
    fn rejects_missing_fields() {
        let err = parse_saved_target("ps5_bd_addr=AA:BB:CC:DD:EE:FF\n").unwrap_err();
        assert_eq!(
            err,
            SavedTargetParseError::MissingField(CONTROLLER_ADDRESS_KEY)
        );
    }

    #[test]
    fn rejects_invalid_address_syntax() {
        let err = parse_saved_target(
            "ps5_bd_addr=not-an-address\ncontroller_bd_addr=11:22:33:44:55:66\n",
        )
        .unwrap_err();
        assert!(matches!(
            err,
            SavedTargetParseError::InvalidAddress {
                field: PS5_ADDRESS_KEY,
                ..
            }
        ));
    }

    #[test]
    fn ignores_comments_and_blank_lines() {
        let text = "\n# a comment\nps5_bd_addr=AA:BB:CC:DD:EE:FF\n\ncontroller_bd_addr=11:22:33:44:55:66\n# trailing\n";
        let parsed = parse_saved_target(text).unwrap();
        assert_eq!(
            parsed.ps5_address,
            BdAddr::parse_human_notation("AA:BB:CC:DD:EE:FF").unwrap()
        );
    }
}
