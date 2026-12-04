use std::{borrow::Cow, collections::HashMap, sync::LazyLock};

use itertools::Itertools;
use regex::Regex;
use starknet_rust::core::types::contract::{AbiEntry, AbiEvent, TypedAbiEvent};

pub(super) const INDENT_SIZE: usize = 4;

macro_rules! indented {
    (writedoc, $writer:expr, $indent:expr, $($args:tt)+) => {{
        let indent = $indent;
        let document = indoc::formatdoc!($($args)+);
        let writer = &mut *($writer);
        document
            .split_inclusive('\n')
            .try_for_each(|line| indented!(write, writer, indent, "{line}"))
    }};
    ($write:ident, $writer:expr, $indent:expr $(,)?) => {
        $write!($writer, "{:width$}", "", width = $indent)
    };
    ($write:ident, $writer:expr, $indent:expr, $($args:tt)+) => {
        $write!(
            $writer,
            "{:width$}{}",
            "",
            format_args!($($args)+),
            width = $indent
        )
    };
}
pub(super) use indented;

pub(super) fn get_project_name(abi: &[AbiEntry]) -> Option<&str> {
    let event_name = abi.iter().rev().find_map(|entry| match entry {
        AbiEntry::Event(AbiEvent::Typed(TypedAbiEvent::Enum(event)))
            if event.name.ends_with("::Event") =>
        {
            Some(event.name.as_str())
        }
        _ => None,
    })?;

    let (name, _) = event_name.split_once("::")?;
    (!name.is_empty()).then_some(&event_name[..name.len() + 2])
}

static GENERIC_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.+?)::<(.*)>$").expect("regex should compile"));

pub(super) fn generic_definition<'a>(
    name: &'a str,
    project_name: &str,
) -> (Cow<'a, str>, Option<HashMap<&'a str, String>>) {
    let Some(captures) = GENERIC_REGEX.captures(name) else {
        return (strip_identifier(name, project_name), None);
    };

    let (_, [name, arguments]) = captures.extract();
    let mut parameters = HashMap::new();

    let parameter_names = comma_separated(arguments)
        .enumerate()
        .map(|(index, argument)| {
            let parameter = ('T'..='Z')
                .nth(index)
                .map_or_else(|| format!("T{index}"), |letter| letter.to_string());
            // The ABI only records concrete types. Use the first parameter when arguments coincide.
            parameters
                .entry(argument.trim())
                .or_insert_with(|| parameter.clone());
            parameter
        })
        .join(", ");

    let name = strip_identifier(name, project_name);

    (
        Cow::Owned(format!("{name}<{parameter_names}>")),
        Some(parameters),
    )
}

fn comma_separated(identifier: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0usize;

    identifier.split(move |character| {
        match character {
            '(' | '<' => depth += 1,
            ')' | '>' => depth = depth.saturating_sub(1),
            ',' => return depth == 0,
            _ => {}
        }

        false
    })
}

fn resolve_prelude(identifier: &str) -> Option<&str> {
    let identifier = match identifier.rsplit_once("::")? {
        // Types in the Cairo 2024_07 prelude.
        ("core", name @ ("bool" | "felt252" | "usize"))
        | ("core::array", name @ ("Array" | "Span"))
        | ("core::box", name @ "Box")
        | ("core::byte_array", name @ "ByteArray")
        | ("core::bytes_31", name @ "bytes31")
        | (
            "core::integer",
            name @ ("i8" | "i16" | "i32" | "i64" | "i128" | "u8" | "u16" | "u32" | "u64" | "u128"
            | "u256"),
        )
        | ("core::nullable", name @ "Nullable")
        | ("core::option", name @ "Option")
        | ("core::panics", name @ ("Panic" | "PanicResult"))
        | ("core::result", name @ "Result")
        | ("core::starknet", name @ "System")
        | ("core::zeroable", name @ "NonZero") => name,
        // Public re-exports from the Starknet module.
        ("core::starknet::contract_address", "ContractAddress") => "starknet::ContractAddress",
        ("core::starknet::class_hash", "ClassHash") => "starknet::ClassHash",
        ("core::starknet::eth_address", "EthAddress") => "starknet::EthAddress",
        ("core::starknet::storage_access", "StorageAddress") => "starknet::StorageAddress",
        ("core::starknet::info", "BlockInfo") => "starknet::BlockInfo",
        ("core::starknet::info::v3", "ExecutionInfo") => "starknet::ExecutionInfo",
        ("core::starknet::info::v3", "TxInfo") => "starknet::TxInfo",
        ("core::starknet::info::v2", "ResourceBounds") => "starknet::ResourcesBounds",
        _ => return None,
    };

    Some(identifier)
}

pub(super) fn strip_identifier<'a>(identifier: &'a str, project_name: &str) -> Cow<'a, str> {
    render_type(identifier, project_name, None)
}

pub(super) fn render_type<'a>(
    identifier: &'a str,
    project_name: &str,
    parameters: Option<&'a HashMap<&str, String>>,
) -> Cow<'a, str> {
    if let Some(parameter) = parameters.and_then(|parameters| parameters.get(identifier)) {
        return Cow::Borrowed(parameter);
    }

    // Tuples
    if let Some(tuple) = identifier.strip_circumfix('(', ')') {
        let elements = comma_separated(tuple)
            .map(|e| render_type(e.trim(), project_name, parameters))
            .join(", ");

        return Cow::Owned(format!("({elements})"));
    }

    // Generics
    if let Some(captures) = GENERIC_REGEX.captures(identifier) {
        let wrapper = strip_identifier(&captures[1], project_name);
        let generic = comma_separated(&captures[2])
            .map(|g| render_type(g.trim(), project_name, parameters))
            .join(", ");

        return Cow::Owned(format!("{wrapper}<{generic}>"));
    }

    // User defined types
    if let Some(identifier) = identifier.strip_prefix(project_name) {
        return Cow::Borrowed(identifier);
    }

    Cow::Borrowed(resolve_prelude(identifier).unwrap_or(identifier))
}

#[cfg(test)]
mod tests {
    use super::strip_identifier;
    use test_case::test_case;

    #[test_case("foo::Bar", "Bar")]
    #[test_case("core::array::Array::<foo::Bar>", "Array<Bar>")]
    #[test_case("core::option::Option::<foo::Bar>", "Option<Bar>")]
    #[test_case(
        "core::array::Array::<core::option::Option::<foo::Bar>>",
        "Array<Option<Bar>>"
    )]
    #[test_case(
        "core::array::Array::<core::starknet::eth_address::EthAddress>",
        "Array<starknet::EthAddress>"
    )]
    #[test_case("core::starknet::System", "System")]
    #[test_case(
        "core::dict::Felt252Dict::<core::felt252>",
        "core::dict::Felt252Dict<felt252>"
    )]
    #[test_case(
        "core::result::Result::<foo::Bar, core::felt252>",
        "Result<Bar, felt252>"
    )]
    #[test_case(
        "core::result::Result::<core::result::Result::<foo::Bar, core::felt252>, core::felt252>",
        "Result<Result<Bar, felt252>, felt252>"
    )]
    #[test_case("(foo::Bar, core::felt252)", "(Bar, felt252)")]
    #[test_case("(foo::Bar, (foo::Baz, core::felt252))", "(Bar, (Baz, felt252))")]
    fn strip_identifier_test(identifier: &str, expected: &str) {
        assert_eq!(strip_identifier(identifier, "foo::"), expected);
    }
}
