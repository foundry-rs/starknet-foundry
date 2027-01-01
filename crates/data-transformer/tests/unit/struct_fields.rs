#[cfg(test)]
mod tests_struct_fields {
    use data_transformer::transform;
    use starknet_rust::core::types::contract::AbiEntry;
    use starknet_rust::core::utils::get_selector_from_name;
    use starknet_types_core::felt::Felt;

    use test_case::test_case;

    const ABI: &str = r#"[
        {
            "type": "struct",
            "name": "core::integer::u256",
            "members": [
                {"name": "low", "type": "core::integer::u128"},
                {"name": "high", "type": "core::integer::u128"}
            ]
        },
        {
            "type": "struct",
            "name": "contract::Fee",
            "members": [
                {"name": "token", "type": "core::felt252"},
                {"name": "amount", "type": "core::integer::u256"}
            ]
        },
        {
            "type": "struct",
            "name": "contract::Transfer",
            "members": [
                {"name": "from", "type": "core::felt252"},
                {"name": "to", "type": "core::felt252"},
                {"name": "amount", "type": "core::integer::u256"},
                {"name": "fee", "type": "contract::Fee"}
            ]
        },
        {
            "type": "enum",
            "name": "contract::Action",
            "variants": [
                {"name": "Skip", "type": "()"},
                {"name": "Send", "type": "contract::Transfer"}
            ]
        },
        {
            "type": "function",
            "name": "transfer_fn",
            "inputs": [{"name": "a", "type": "contract::Transfer"}],
            "outputs": [],
            "state_mutability": "view"
        },
        {
            "type": "function",
            "name": "array_fn",
            "inputs": [{"name": "a", "type": "core::array::Array::<contract::Transfer>"}],
            "outputs": [],
            "state_mutability": "view"
        },
        {
            "type": "function",
            "name": "enum_fn",
            "inputs": [{"name": "a", "type": "contract::Action"}],
            "outputs": [],
            "state_mutability": "view"
        }
    ]"#;

    #[test_case(
        "Transfer { from: 1, to: 2, amount: u256 { low: 3, high: 4 }, fee: Fee { token: 5, amount: 6 } }",
        "transfer_fn", &[1, 2, 3, 4, 5, 6, 0]; "definition order"
    )]
    #[test_case(
        "Transfer { fee: Fee { token: 5, amount: 6 }, amount: u256 { low: 3, high: 4 }, to: 2, from: 1 }",
        "transfer_fn", &[1, 2, 3, 4, 5, 6, 0]; "different order"
    )]
    #[test_case(
        "Transfer { from: 1, to: 2, amount: u256 { low: 3, high: 4 }, fee: Fee { amount: 6, token: 5 } }",
        "transfer_fn", &[1, 2, 3, 4, 5, 6, 0]; "different order in nested struct"
    )]
    #[test_case(
        "Transfer { from: 1, to: 2, amount: u256 { high: 4, low: 3 }, fee: Fee { token: 5, amount: 6 } }",
        "transfer_fn", &[1, 2, 3, 4, 5, 6, 0]; "different order in u256"
    )]
    #[test_case(
        "array![Transfer { to: 2, from: 1, fee: Fee { amount: 6, token: 5 }, amount: 3 }]",
        "array_fn", &[1, 1, 2, 3, 0, 5, 6, 0]; "different order inside array"
    )]
    #[test_case(
        "Action::Send(Transfer { to: 2, from: 1, fee: Fee { amount: 6, token: 5 }, amount: 3 })",
        "enum_fn", &[1, 1, 2, 3, 0, 5, 6, 0]; "different order inside enum variant"
    )]
    fn test_serialized_in_definition_order(input: &str, function: &str, expected: &[u8]) {
        let abi: Vec<AbiEntry> = serde_json::from_str(ABI).unwrap();
        let selector = get_selector_from_name(function).unwrap();

        let result = transform(input, &abi, &selector).unwrap();

        let expected: Vec<Felt> = expected.iter().copied().map(Felt::from).collect();
        assert_eq!(result, expected);
    }
}
