use std::io::Write;

use anyhow::{Context, Result};
use starknet_rust::core::types::contract::{
    AbiEntry, AbiEnum, AbiInterface, AbiStruct, StateMutability,
};

use super::{
    helpers::{INDENT_SIZE, generic_definition, indented, render_type, strip_identifier},
    module::Module,
};

#[derive(Debug)]
pub(super) enum Declaration<'a> {
    Struct(&'a AbiStruct),
    Enum(&'a AbiEnum),
    Interface(&'a AbiInterface),
    Module(Module<'a>),
}

impl<'a> Declaration<'a> {
    pub(super) fn from_abi_entry(abi_entry: &'a AbiEntry) -> Option<Self> {
        match abi_entry {
            AbiEntry::Struct(abi_struct) => Some(Self::Struct(abi_struct)),
            AbiEntry::Enum(abi_enum) => Some(Self::Enum(abi_enum)),
            AbiEntry::Interface(abi_interface) => Some(Self::Interface(abi_interface)),
            _ => None,
        }
    }

    pub(super) fn name(&self) -> &'a str {
        match self {
            Declaration::Struct(abi_struct) => &abi_struct.name,
            Declaration::Enum(abi_enum) => &abi_enum.name,
            Declaration::Interface(abi_interface) => &abi_interface.name,
            Declaration::Module(module) => module.package_name,
        }
    }

    pub(super) fn render(
        &self,
        writer: &mut impl Write,
        project_name: &str,
        indent: usize,
    ) -> Result<()> {
        match self {
            Self::Struct(abi_struct) => render_struct(writer, abi_struct, project_name, indent),
            Self::Enum(abi_enum) => render_enum(writer, abi_enum, project_name, indent),
            Self::Interface(abi_interface) => {
                render_abi_interface(writer, abi_interface, project_name, indent)
            }
            Self::Module(module) => module.render(writer, indent),
        }
    }
}

fn render_struct(
    writer: &mut impl Write,
    abi_struct: &AbiStruct,
    project_name: &str,
    indent: usize,
) -> Result<()> {
    let (name, parameters) = generic_definition(&abi_struct.name, project_name);
    indented!(
        writedoc,
        writer,
        indent,
        "
            #[derive(Drop, Serde)]
            pub struct {name} {{
        "
    )
    .context("failed to write struct header")?;

    for member in &abi_struct.members {
        indented!(
            writeln,
            writer,
            indent + INDENT_SIZE,
            "pub {}: {},",
            member.name,
            render_type(&member.r#type, project_name, parameters.as_ref())
        )
        .with_context(|| format!("failed to write struct member {}", member.name))?;
    }

    indented!(writeln, writer, indent, "}}").context("failed to write struct footer")
}

fn render_enum(
    writer: &mut impl Write,
    abi_enum: &AbiEnum,
    project_name: &str,
    indent: usize,
) -> Result<()> {
    let (name, parameters) = generic_definition(&abi_enum.name, project_name);
    indented!(
        writedoc,
        writer,
        indent,
        "
            #[derive(Drop, Serde)]
            pub enum {name} {{
        "
    )
    .context("failed to write enum header")?;

    for variant in &abi_enum.variants {
        let variant_type = render_type(&variant.r#type, project_name, parameters.as_ref());
        let result = match variant_type.as_ref() {
            "()" => indented!(writeln, writer, indent + INDENT_SIZE, "{},", variant.name),
            variant_type => indented!(
                writeln,
                writer,
                indent + INDENT_SIZE,
                "{}: {variant_type},",
                variant.name
            ),
        };

        result.with_context(|| format!("failed to write enum variant {}", variant.name))?;
    }

    indented!(writeln, writer, indent, "}}").context("failed to enum struct footer")
}

fn render_abi_interface(
    writer: &mut impl Write,
    abi_interface: &AbiInterface,
    project_name: &str,
    indent: usize,
) -> Result<()> {
    indented!(
        writedoc,
        writer,
        indent,
        "
            #[starknet::interface]
            pub trait {}<T> {{
        ",
        strip_identifier(&abi_interface.name, project_name)
    )
    .context("failed to write interface header")?;

    let methods = abi_interface.items.iter().filter_map(|entry| match entry {
        AbiEntry::Function(abi_function) => Some(abi_function),
        _ => None,
    });

    for method in methods {
        indented!(write, writer, indent + INDENT_SIZE, "fn {}(", method.name).with_context(
            || {
                format!(
                    "failed to write interface method {} declaration",
                    method.name
                )
            },
        )?;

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

    indented!(writeln, writer, indent, "}}").context("failed to write interface footer")
}
