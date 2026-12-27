use anyhow::{Context, Result, bail};
use num_bigint::BigUint;
use starknet_types_core::felt::Felt;
use std::str::FromStr;

pub fn felt_from_string(data: &str) -> Result<Felt> {
    // `Felt::from_str` reduces such values modulo the field prime instead of failing
    if is_out_of_range(data) {
        // A single message, as config and argument parsing only show the outermost error
        bail!("Failed to parse `{data}` to felt: value is out of range for felt252");
    }

    Felt::from_str(data).with_context(|| format!("Failed to parse `{data}` to felt"))
}

/// Whether the absolute value of a hex or decimal number is at least the field prime.
/// Strings that are not numbers are left for `Felt::from_str` to report.
fn is_out_of_range(data: &str) -> bool {
    let magnitude = match data.strip_prefix("0x") {
        Some(hex) => BigUint::parse_bytes(hex.as_bytes(), 16),
        None => BigUint::from_str(data.strip_prefix('-').unwrap_or(data)).ok(),
    };

    magnitude.is_some_and(|magnitude| magnitude > Felt::MAX.to_biguint())
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    const PRIME: &str =
        "3618502788666131213697322783095070105623107215331596699973092056135872020481";
    const HEX_PRIME: &str = "0x800000000000011000000000000000000000000000000000000000000000001";
    const TWO_POW_256: &str =
        "115792089237316195423570985008687907853269984665640564039457584007913129639936";

    #[test_case(PRIME ; "prime")]
    #[test_case(HEX_PRIME ; "hex prime")]
    #[test_case(TWO_POW_256 ; "two pow 256")]
    #[test_case("-3618502788666131213697322783095070105623107215331596699973092056135872020481" ; "negative prime")]
    #[test_case("0xffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff" ; "max u256")]
    fn out_of_range_is_rejected(value: &str) {
        let error = felt_from_string(value).unwrap_err().to_string();
        assert_eq!(
            error,
            format!("Failed to parse `{value}` to felt: value is out of range for felt252")
        );
    }

    #[test]
    fn in_range_is_accepted() {
        let max = Felt::MAX.to_string();
        let hex_max = Felt::MAX.to_hex_string();
        let cases = [
            ("0", Felt::ZERO),
            ("-1", Felt::MAX),
            ("0x1", Felt::ONE),
            (max.as_str(), Felt::MAX),
            (hex_max.as_str(), Felt::MAX),
        ];

        for (value, expected) in cases {
            assert_eq!(felt_from_string(value).unwrap(), expected, "{value}");
        }
    }
}
