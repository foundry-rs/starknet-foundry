use primitive_types::U256;
use serde::{Serialize, Serializer};
use serde_json::Number;

pub(crate) fn serialize_u256<S: Serializer>(
    amount: &U256,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let number = amount
        .to_string()
        .parse::<Number>()
        .map_err(serde::ser::Error::custom)?;
    number.serialize(serializer)
}
