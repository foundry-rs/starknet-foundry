use std::{borrow::Cow, io::Write, sync::LazyLock};

use anyhow::{Context, Result};
use indoc::writedoc;
use itertools::Itertools;
use regex::Regex;
use starknet_rust::core::types::contract::{
    AbiEntry, AbiEnum, AbiEvent, AbiInterface, AbiStruct, StateMutability, TypedAbiEvent,
};

trait Declaration {
    fn render(&self, writer: &mut impl Write, project_name: &str) -> Result<()>;
}

impl Declaration for AbiStruct {
    fn render(&self, writer: &mut impl Write, project_name: &str) -> Result<()> {
        writedoc!(
            writer,
            "
        #[derive(Drop, Serde)]
        pub struct {} {{
    ",
            strip_identifier(&self.name, project_name)
        )
        .context("failed to write struct header")?;

        for member in &self.members {
            writeln!(
                writer,
                "    pub {}: {},",
                member.name,
                strip_identifier(&member.r#type, project_name)
            )
            .with_context(|| format!("failed to write struct member {}", member.name))?;
        }

        writeln!(writer, "}}\n").context("failed to write struct footer")
    }
}

impl Declaration for AbiEnum {
    fn render(&self, writer: &mut impl Write, project_name: &str) -> Result<()> {
        writedoc!(
            writer,
            "
        #[derive(Drop, Serde)]
        pub enum {} {{
    ",
            strip_identifier(&self.name, project_name)
        )
        .context("failed to write enum header")?;

        for variant in &self.variants {
            let result = match variant.r#type.as_str() {
                "()" => writeln!(writer, "    {},", variant.name),
                variant_type => writeln!(
                    writer,
                    "    {}: {},",
                    variant.name,
                    strip_identifier(variant_type, project_name)
                ),
            };

            result.with_context(|| format!("failed to write enum variant {}", variant.name))?;
        }

        writeln!(writer, "}}\n").context("failed to enum struct footer")
    }
}

impl Declaration for AbiInterface {
    fn render(&self, writer: &mut impl Write, project_name: &str) -> Result<()> {
        writedoc!(
            writer,
            "
            #[starknet::interface]
            pub trait {}<T> {{
        ",
            strip_identifier(&self.name, project_name)
        )
        .context("failed to write interface header")?;

        let methods = self.items.iter().filter_map(|entry| match entry {
            AbiEntry::Function(abi_function) => Some(abi_function),
            _ => None,
        });

        for method in methods {
            write!(writer, "    fn {}(", method.name).with_context(|| {
                format!(
                    "failed to write interface method {} declaration",
                    method.name
                )
            })?;

            match method.state_mutability {
                StateMutability::External => write!(writer, "ref self: T"),
                StateMutability::View => write!(writer, "self: @T"),
            }
            .with_context(|| format!("failed to write interface method {} state", method.name))?;

            for arg in &method.inputs {
                write!(
                    writer,
                    ", {}: {}",
                    arg.name,
                    strip_identifier(&arg.r#type, project_name)
                )
                .with_context(|| {
                    format!(
                        "failed to write interface method {} arg {}",
                        method.name, arg.name
                    )
                })?;
            }

            if let Some(output) = method.outputs.first() {
                writeln!(
                    writer,
                    ") -> {};",
                    strip_identifier(&output.r#type, project_name)
                )
            } else {
                writeln!(writer, ");")
            }
            .with_context(|| format!("failed to write interface method {} output", method.name))?;
        }

        writeln!(writer, "}}\n").context("failed to write interface footer")
    }
}

pub fn render_interface(writer: &mut impl Write, abi: &[AbiEntry]) -> Result<()> {
    let project_name = get_project_name(abi).context("cannot infer project name")?;

    for decl in get_declarations(abi, project_name) {
        match decl {
            AbiEntry::Struct(abi_struct) => abi_struct.render(writer, project_name)?,
            AbiEntry::Enum(abi_enum) => abi_enum.render(writer, project_name)?,
            AbiEntry::Interface(abi_interface) => abi_interface.render(writer, project_name)?,
            _ => unreachable!("should be filtered by get_types"),
        }
    }
    Ok(())
}

fn get_project_name(abi: &[AbiEntry]) -> Option<&str> {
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

fn get_declarations<'a>(
    abi: &'a [AbiEntry],
    project_name: &'a str,
) -> impl Iterator<Item = &'a AbiEntry> {
    abi.iter().filter(move |entry| match entry {
        AbiEntry::Struct(abi_struct) => abi_struct.name.starts_with(project_name),
        AbiEntry::Enum(abi_enum) => abi_enum.name.starts_with(project_name),
        AbiEntry::Interface(abi_interface) => abi_interface.name.starts_with(project_name),
        _ => false,
    })
}

static GENERIC_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.+?)::<(.*)>$").expect("regex should compile"));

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

fn strip_identifier<'a>(identifier: &'a str, project_name: &str) -> Cow<'a, str> {
    // User defined types
    if let Some(identifier) = identifier.strip_prefix(project_name) {
        return Cow::Borrowed(identifier);
    }

    // Tuples
    if let Some(tuple) = identifier.strip_circumfix('(', ')') {
        let elements = comma_separated(tuple)
            .map(|e| strip_identifier(e.trim(), project_name))
            .join(", ");

        return Cow::Owned(format!("({elements})"));
    }

    // Generics
    if let Some(captures) = GENERIC_REGEX.captures(identifier) {
        let wrapper = strip_identifier(&captures[1], project_name);
        let generic = comma_separated(&captures[2])
            .map(|g| strip_identifier(g.trim(), project_name))
            .join(", ");

        return Cow::Owned(format!("{wrapper}<{generic}>"));
    }

    // Core types
    let Some(identifier_parts) = identifier.rsplit_once("::") else {
        return Cow::Borrowed(identifier);
    };

    let identifier = match identifier_parts {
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
        _ => identifier,
    };

    Cow::Borrowed(identifier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use indoc::indoc;
    use test_case::test_case;

    #[test]
    fn generates_interface() {
        let abi_src = r#"[{"type":"impl","name":"FooBarImpl","interface_name":"generate_interface::IFooBar"},{"type":"struct","name":"core::byte_array::ByteArray","members":[{"name":"data","type":"core::array::Array::<core::bytes_31::bytes31>"},{"name":"pending_word","type":"core::felt252"},{"name":"pending_word_len","type":"core::internal::bounded_int::BoundedInt::<0, 30>"}]},{"type":"enum","name":"generate_interface::Element","variants":[{"name":"Fire","type":"()"},{"name":"Water","type":"()"},{"name":"Grass","type":"()"}]},{"type":"struct","name":"generate_interface::Pokemon","members":[{"name":"name","type":"core::byte_array::ByteArray"},{"name":"element","type":"generate_interface::Element"},{"name":"likes","type":"core::felt252"}]},{"type":"enum","name":"core::option::Option::<generate_interface::Pokemon>","variants":[{"name":"Some","type":"generate_interface::Pokemon"},{"name":"None","type":"()"}]},{"type":"struct","name":"core::integer::u256","members":[{"name":"low","type":"core::integer::u128"},{"name":"high","type":"core::integer::u128"}]},{"type":"interface","name":"generate_interface::IFooBar","items":[{"type":"function","name":"like","inputs":[{"name":"name","type":"core::byte_array::ByteArray"}],"outputs":[],"state_mutability":"external"},{"type":"function","name":"create_pokemon","inputs":[{"name":"name","type":"core::byte_array::ByteArray"},{"name":"element","type":"generate_interface::Element"}],"outputs":[],"state_mutability":"external"},{"type":"function","name":"all","inputs":[],"outputs":[{"type":"core::array::Array::<generate_interface::Pokemon>"}],"state_mutability":"view"},{"type":"function","name":"pokemon","inputs":[{"name":"name","type":"core::byte_array::ByteArray"}],"outputs":[{"type":"core::option::Option::<generate_interface::Pokemon>"}],"state_mutability":"view"},{"type":"function","name":"liked","inputs":[{"name":"who","type":"core::starknet::contract_address::ContractAddress"}],"outputs":[{"type":"core::array::Array::<generate_interface::Pokemon>"}],"state_mutability":"view"},{"type":"function","name":"balance","inputs":[{"name":"who","type":"core::starknet::contract_address::ContractAddress"}],"outputs":[{"type":"core::integer::u256"}],"state_mutability":"view"},{"type":"function","name":"upgrade","inputs":[{"name":"impl_hash","type":"core::starknet::class_hash::ClassHash"}],"outputs":[],"state_mutability":"external"},{"type":"function","name":"version","inputs":[],"outputs":[{"type":"core::integer::u8"}],"state_mutability":"view"}]},{"type":"event","name":"generate_interface::FooBar::Event","kind":"enum","variants":[]}]"#;
        let abi: Vec<AbiEntry> = serde_json::from_str(abi_src).unwrap();

        let mut result = Vec::new();

        render_interface(&mut result, &abi).unwrap();

        assert_eq!(
            String::from_utf8(result).unwrap(),
            indoc! {"
            #[derive(Drop, Serde)]
            pub enum Element {
                Fire,
                Water,
                Grass,
            }

            #[derive(Drop, Serde)]
            pub struct Pokemon {
                pub name: ByteArray,
                pub element: Element,
                pub likes: felt252,
            }

            #[starknet::interface]
            pub trait IFooBar<T> {
                fn like(ref self: T, name: ByteArray);
                fn create_pokemon(ref self: T, name: ByteArray, element: Element);
                fn all(self: @T) -> Array<Pokemon>;
                fn pokemon(self: @T, name: ByteArray) -> Option<Pokemon>;
                fn liked(self: @T, who: starknet::ContractAddress) -> Array<Pokemon>;
                fn balance(self: @T, who: starknet::ContractAddress) -> u256;
                fn upgrade(ref self: T, impl_hash: starknet::ClassHash);
                fn version(self: @T) -> u8;
            }

            "}
        );
    }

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
