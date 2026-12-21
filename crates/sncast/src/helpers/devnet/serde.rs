use primitive_types::U256;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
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

pub(crate) fn deserialize_decimal_u256<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<U256, D::Error> {
    let amount = String::deserialize(deserializer)?;
    U256::from_dec_str(&amount).map_err(serde::de::Error::custom)
}
