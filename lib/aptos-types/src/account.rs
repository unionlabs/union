//! Yoinked from <https://github.com/aptos-labs/aptos-core/blob/3b433805f5bd89d5c5b9942158efac1cc0077bf5/third_party/move/move-core/types/src/account_address.rs>
///
/// We only use the strict parsing and display functionality, and wrap our `H256` type instead of `[u8; 32]`.
use core::{fmt, str::FromStr};

use unionlabs_primitives::{FixedBytes, FixedBytesError, H256, encoding::HexUnprefixed};

#[derive(Copy, Clone, Hash, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "bincode", derive(bincode::Encode, bincode::Decode))]
pub struct AccountAddress(pub H256<HexUnprefixed>);

impl fmt::Debug for AccountAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("AccountAddress({})", self.0))
    }
}

impl AccountAddress {
    /// Returns whether the address is a "special" address. Addresses are considered
    /// special if the first 63 characters of the hex string are zero. In other words,
    /// an address is special if the first 31 bytes are zero and the last byte is
    /// smaller than `0b10000` (16). In other words, special is defined as an address
    /// that matches the following regex: `^0x0{63}[0-9a-f]$`. In short form this means
    /// the addresses in the range from `0x0` to `0xf` (inclusive) are special.
    ///
    /// For more details see the v1 address standard defined as part of AIP-40:
    /// <https://github.com/aptos-foundation/AIPs/blob/main/aips/aip-40.md>
    #[must_use]
    pub fn is_special(&self) -> bool {
        (self.0).get()[..<H256>::BYTES_LEN - 1]
            .iter()
            .all(|x| *x == 0)
            && is_special_byte((self.0).get()[<H256>::BYTES_LEN - 1])
    }
}

const fn is_special_byte(b: u8) -> bool {
    b < 0b10000
}

impl AsRef<[u8]> for AccountAddress {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref()
    }
}

impl TryFrom<Vec<u8>> for AccountAddress {
    type Error = FixedBytesError;

    fn try_from(value: Vec<u8>) -> Result<Self, Self::Error> {
        value.try_into().map(Self)
    }
}

#[derive(thiserror::Error, Debug)]
pub enum AccountAddressParseError {
    #[error("hex string must start with a leading 0x")]
    Leading0XRequired,

    #[error(transparent)]
    HexDecode(#[from] hex::FromHexError),

    #[error(
        "the given hex string is not a special address, it must be represented as 0x + 64 chars"
    )]
    LongFormRequiredUnlessSpecial,

    #[error(
        "the given hex string is a special address not in long form, it must be 0x0 to 0xf without padding zeroes"
    )]
    InvalidPaddingZeroes,

    #[error("invalid address length: {0}")]
    InvalidLength(usize),
}

impl FromStr for AccountAddress {
    type Err = AccountAddressParseError;

    /// NOTE: This function has strict parsing behavior. For relaxed behavior, please use
    /// the `from_str` function. Where possible, prefer to use `from_str_strict`.
    ///
    /// Create an instance of [`AccountAddress`] by parsing a hex string representation.
    ///
    /// This function allows only the strictest formats defined by AIP-40. In short this
    /// means only the following formats are accepted:
    ///
    /// - LONG
    /// - SHORT for special addresses
    ///
    /// Where:
    ///
    /// - LONG is defined as 0x + 64 hex characters.
    /// - SHORT for special addresses is 0x0 to 0xf inclusive.
    ///
    /// This means the following are not accepted:
    ///
    /// - SHORT for non-special addresses.
    /// - Any address without a leading 0x.
    ///
    /// Learn more about the different address formats by reading AIP-40:
    /// <https://github.com/aptos-foundation/AIPs/blob/main/aips/aip-40.md>.
    fn from_str(s: &str) -> Result<Self, AccountAddressParseError> {
        // Assert the string starts with 0x.
        let Some(hex_str) = s.strip_prefix("0x") else {
            return Err(AccountAddressParseError::Leading0XRequired);
        };

        // SHORT form can have an odd number of hex chars (e.g. 0x1), so pad it to whole bytes.
        let bytes = if hex_str.len() % 2 == 1 {
            hex::decode(format!("0{hex_str}"))?
        } else {
            hex::decode(hex_str)?
        };

        if bytes.is_empty() || bytes.len() > <H256>::BYTES_LEN {
            return Err(AccountAddressParseError::InvalidLength(bytes.len()));
        }

        let mut address = [0; 32];
        address[<H256>::BYTES_LEN - bytes.len()..].copy_from_slice(&bytes);
        let address = Self(FixedBytes::new(address));

        // Check if the address is in LONG form. If it is not, this is only allowed for
        // special addresses, in which case we check it is in proper SHORT form.
        if hex_str.len() != <H256>::BYTES_LEN * 2 {
            if !address.is_special() {
                return Err(AccountAddressParseError::LongFormRequiredUnlessSpecial);
            }

            // 0x + one hex char is the only valid SHORT form for special addresses.
            if hex_str.len() != 1 {
                return Err(AccountAddressParseError::InvalidPaddingZeroes);
            }
        }

        Ok(address)
    }
}

impl fmt::Display for AccountAddress {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.is_special() {
            f.write_fmt(format_args!("0x{:x}", self.0.as_ref()[32 - 1]))
        } else {
            f.write_fmt(format_args!("0x{}", self.0))
        }
    }
}

#[cfg(test)]
mod tests {
    use hex_literal::hex;

    use super::*;

    fn special(b: u8) -> AccountAddress {
        let mut address = [0; 32];
        address[31] = b;
        AccountAddress(FixedBytes::new(address))
    }

    #[test]
    fn special_short_form_parses() {
        for b in 0..0x10 {
            assert_eq!(
                format!("0x{b:x}").parse::<AccountAddress>().unwrap(),
                special(b)
            );
        }
    }

    #[test]
    fn long_form_parses() {
        let address = AccountAddress(FixedBytes::new(hex!(
            "dc08d8da6e3de03f62fdab618dc36f2e4e9cd70b03722c1d46df767370602771"
        )));

        assert_eq!(
            "0xdc08d8da6e3de03f62fdab618dc36f2e4e9cd70b03722c1d46df767370602771"
                .parse::<AccountAddress>()
                .unwrap(),
            address
        );

        // LONG form is accepted for special addresses too
        assert_eq!(
            "0x0000000000000000000000000000000000000000000000000000000000000001"
                .parse::<AccountAddress>()
                .unwrap(),
            special(1)
        );
    }

    #[test]
    fn display() {
        assert_eq!(special(0x1).to_string(), "0x1");
        assert_eq!(special(0xf).to_string(), "0xf");
        assert_eq!(
            special(0x10).to_string(),
            "0x0000000000000000000000000000000000000000000000000000000000000010"
        );
    }

    #[test]
    fn display_round_trips() {
        let addresses = (0..=0xff)
            .map(special)
            .chain([AccountAddress(FixedBytes::new(hex!(
                "dc08d8da6e3de03f62fdab618dc36f2e4e9cd70b03722c1d46df767370602771"
            )))]);

        for address in addresses {
            assert_eq!(
                address.to_string().parse::<AccountAddress>().unwrap(),
                address
            );
        }
    }

    #[test]
    fn rejects_non_strict_forms() {
        assert!(matches!(
            "1".parse::<AccountAddress>(),
            Err(AccountAddressParseError::Leading0XRequired)
        ));
        assert!(matches!(
            "0000000000000000000000000000000000000000000000000000000000000001"
                .parse::<AccountAddress>(),
            Err(AccountAddressParseError::Leading0XRequired)
        ));
        assert!(matches!(
            "0x01".parse::<AccountAddress>(),
            Err(AccountAddressParseError::InvalidPaddingZeroes)
        ));
        assert!(matches!(
            "0x001".parse::<AccountAddress>(),
            Err(AccountAddressParseError::InvalidPaddingZeroes)
        ));
        assert!(matches!(
            "0x10".parse::<AccountAddress>(),
            Err(AccountAddressParseError::LongFormRequiredUnlessSpecial)
        ));
        assert!(matches!(
            "0xdc08d8da6e3de03f62fdab618dc36f2e4e9cd70b03722c1d46df76737060277"
                .parse::<AccountAddress>(),
            Err(AccountAddressParseError::LongFormRequiredUnlessSpecial)
        ));
        assert!(matches!(
            "0x".parse::<AccountAddress>(),
            Err(AccountAddressParseError::InvalidLength(0))
        ));
        assert!(matches!(
            "0xg".parse::<AccountAddress>(),
            Err(AccountAddressParseError::HexDecode(_))
        ));
        assert!(matches!(
            "0x000000000000000000000000000000000000000000000000000000000000000001"
                .parse::<AccountAddress>(),
            Err(AccountAddressParseError::InvalidLength(33))
        ));
    }
}
