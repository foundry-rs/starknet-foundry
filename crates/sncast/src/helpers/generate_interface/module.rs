use std::{collections::HashSet, io::Write};

use anyhow::{Context, Result};
use starknet_rust::core::types::contract::AbiEntry;

use super::{
    declaration::Declaration,
    helpers::{INDENT_SIZE, generic_definition, indented},
};

#[derive(Debug)]
pub(super) struct Module<'a> {
    pub(super) package_name: &'a str,
    children: Vec<Declaration<'a>>,
}

impl<'a> Module<'a> {
    pub(super) fn new(abi: &'a [AbiEntry], package_name: &'a str) -> Self {
        let mut children = Vec::new();
        let mut submodule_paths = Vec::new();

        let mut seen_declarations = HashSet::new();

        let declarations = abi
            .iter()
            .filter_map(Declaration::from_abi_entry)
            .filter(|decl| {
                seen_declarations.insert(generic_definition(decl.name(), package_name).0)
            });

        for child in declarations {
            let name = child.name();
            let Some(rest) = name.strip_prefix(package_name) else {
                continue;
            };

            if let Some((module_name, suffix)) = rest.split_once("::")
                && !suffix.starts_with('<')
            {
                let prefix_len = package_name.len() + module_name.len() + "::".len();
                submodule_paths.push(&name[..prefix_len]);
            } else {
                children.push(child);
            }
        }

        let mut seen_submodules = HashSet::new();

        children.extend(
            submodule_paths
                .into_iter()
                .filter(|&p| seen_submodules.insert(p))
                .map(|path| Declaration::Module(Self::new(abi, path))),
        );

        Self {
            package_name,
            children,
        }
    }

    pub(super) fn render(&self, writer: &mut impl Write, indent: usize) -> Result<()> {
        let module_name = self
            .package_name
            .strip_suffix("::")
            .and_then(|path| path.rsplit_once("::"))
            .map(|(_, name)| name);

        let child_indent = if module_name.is_some() {
            indent + INDENT_SIZE
        } else {
            0
        };

        if let Some(name) = module_name {
            indented!(writeln, writer, indent, "pub mod {name} {{")
                .context("failed to write module header")?;
        }

        for (index, child) in self.children.iter().enumerate() {
            if index > 0 {
                writeln!(writer).context("failed to write blank line between declarations")?;
            }
            child.render(writer, self.package_name, child_indent)?;
        }

        if module_name.is_some() {
            indented!(writeln, writer, indent, "}}").context("failed to write module footer")?;
        }

        Ok(())
    }
}
