use super::data_representation::{
    AllowedCalldataArgument, CalldataEnum, CalldataStruct, CalldataStructField, CalldataTuple,
};
use super::parsing::parse_argument_list;
use super::{SupportedCalldataKind, build_representation};
use crate::shared;
use crate::shared::formatting::{ArgumentListKind, format_abi_members, format_passed_vs_expected};
use crate::shared::parsing::parse_expression;
use crate::shared::path::SplitResult;
use anyhow::{Context, Result, anyhow, bail, ensure};
use cairo_lang_parser::utils::SimpleParserDatabase;
use cairo_lang_syntax::node::ast::{
    Expr, ExprFunctionCall, ExprListParenthesized, ExprPath, ExprStructCtorCall,
    OptionStructArgExpr, StructArg,
};
use cairo_lang_syntax::node::{Terminal, TypedSyntaxNode};
use itertools::{Itertools, chain};
use starknet_rust::core::types::contract::{AbiEntry, AbiEnum, AbiNamedMember, AbiStruct};
use std::collections::HashSet;

pub trait EnumOrStruct {
    const VARIANT: &'static str;
    const VARIANT_CAPITALIZED: &'static str;
    fn name(&self) -> String;
}

/// A resolved enum variant with its serialization position and optional inner type.
struct ResolvedEnumVariant<'a> {
    /// 0-based position used for serialization
    position: usize,
    /// Inner type, or `None` for unit variants
    inner_type: Option<&'a str>,
}

impl EnumOrStruct for AbiStruct {
    const VARIANT: &'static str = "struct";
    const VARIANT_CAPITALIZED: &'static str = "Struct";

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl EnumOrStruct for AbiEnum {
    const VARIANT: &'static str = "enum";
    const VARIANT_CAPITALIZED: &'static str = "Enum";

    fn name(&self) -> String {
        self.name.clone()
    }
}

const UNIT_TYPE: &str = "()";
const OPTION_TYPE: &str = "core::option::Option";
const RESULT_TYPE: &str = "core::result::Result";

fn strip_generic_suffix(type_str: &str) -> &str {
    if let Some(idx) = type_str.find("::<") {
        &type_str[..idx]
    } else {
        type_str
    }
}

/// Returns just the last path segment of a type, ignoring generic arguments.
/// E.g. `"core::option::Option::<u32>"` → `"Option"`.
fn base_type_name(type_str: &str) -> &str {
    strip_generic_suffix(type_str)
        .split("::")
        .last()
        .unwrap_or(type_str)
}

fn validate_path_argument(param_type: &str, path_argument_joined: &str) -> Result<()> {
    let canonical = strip_generic_suffix(param_type);

    // Validate that the argument matches the expected type, allowing partially-qualified
    // paths (e.g. `option::Option` for `core::option::Option`). The `::` prefix ensures
    // the match starts at a real segment boundary, rejecting mid-segment substrings
    // (e.g. `ion::Option` would falsely match `core::option::Option` without it).
    if canonical != path_argument_joined
        && !canonical.ends_with(&format!("::{path_argument_joined}"))
    {
        bail!(r#"Invalid argument type, expected "{param_type}", got "{path_argument_joined}""#)
    }
    Ok(())
}

/// Extracts the generic argument string from `type_str` if it starts with `type_prefix`.
/// e.g. `"core::option::Option::<u32>"` with prefix `"core::option::Option"` → `"u32"`.
fn extract_generic_args<'a>(type_str: &'a str, type_prefix: &str) -> Option<&'a str> {
    type_str
        .strip_prefix(type_prefix)
        .and_then(|s| s.strip_prefix("::<"))
        .and_then(|s| s.strip_suffix('>'))
}

/// Resolves a variant for the built-in `Option` and `Result` types, which are not
/// listed in the ABI and must be handled specially. Returns `None` if `expected_type`
/// is neither, signalling the caller to fall through to a regular ABI lookup.
fn resolve_corelib_enum_variant<'a>(
    expected_type: &'a str,
    variant_name: &str,
) -> Result<Option<ResolvedEnumVariant<'a>>> {
    let invalid_variant =
        || anyhow!(r#"Invalid variant "{variant_name}" for type "{expected_type}""#);

    if let Some(inner) = extract_generic_args(expected_type, OPTION_TYPE) {
        let (position, inner_type) = match variant_name {
            "Some" => (0, Some(inner)),
            "None" => (1, None),
            _ => return Err(invalid_variant()),
        };

        return Ok(Some(ResolvedEnumVariant {
            position,
            inner_type,
        }));
    }

    if let Some(inner) = extract_generic_args(expected_type, RESULT_TYPE) {
        let Some(split_pos) = top_level_comma_pos(inner) else {
            bail!(
                r#"Malformed ABI type "{expected_type}": missing comma between Ok and Err types"#
            );
        };

        let (position, inner_type) = match variant_name {
            "Ok" => (0, Some(inner[..split_pos].trim())),
            "Err" => (1, Some(inner[split_pos + 1..].trim())),
            _ => return Err(invalid_variant()),
        };

        return Ok(Some(ResolvedEnumVariant {
            position,
            inner_type,
        }));
    }

    Ok(None)
}

/// Finds the position of the first comma that is not nested inside `<>` or `()`.
/// Used to split the two generic arguments of `Result::<OkType, ErrType>` without
/// being confused by commas inside nested generic types.
fn top_level_comma_pos(s: &str) -> Option<usize> {
    let mut angle_depth = 0;
    let mut paren_depth = 0;
    s.char_indices().find_map(|(i, c)| {
        match c {
            '<' => angle_depth += 1,
            '>' => angle_depth -= 1,
            '(' => paren_depth += 1,
            ')' => paren_depth -= 1,
            ',' if angle_depth == 0 && paren_depth == 0 => return Some(i),
            _ => {}
        }
        None
    })
}

fn split_variant_from_path(path: &[String]) -> Result<(&str, &[String])> {
    let (variant, rest) = path
        .split_last()
        .ok_or_else(|| anyhow!("Expected an enum variant path, got an empty path"))?;
    Ok((variant, rest))
}

fn split(path: &ExprPath, db: &SimpleParserDatabase) -> Result<Vec<String>> {
    match shared::path::split(path, db)? {
        SplitResult::Simple { splits } => Ok(splits),
        SplitResult::WithGenericArgs { .. } => {
            bail!("Cannot use generic args when specifying struct/enum path")
        }
    }
}

fn find_all_structs(abi: &[AbiEntry]) -> Vec<&AbiStruct> {
    abi.iter()
        .filter_map(|entry| match entry {
            AbiEntry::Struct(r#struct) => Some(r#struct),
            _ => None,
        })
        .collect()
}

/// Looks up `variant` in the ABI enum identified by `path` and returns its
/// index in the enum definition together with the full `AbiNamedMember`.
fn find_enum_variant_position<'a>(
    variant: &str,
    path: &[String],
    abi: &'a [AbiEntry],
) -> Result<(usize, &'a AbiNamedMember)> {
    let enums_from_abi = abi
        .iter()
        .filter_map(|abi_entry| {
            if let AbiEntry::Enum(abi_enum) = abi_entry {
                Some(abi_enum)
            } else {
                None
            }
        })
        .collect::<Vec<&AbiEnum>>();

    let enum_abi_definition = find_item_with_path(enums_from_abi, path)?;

    let position_and_enum_variant = enum_abi_definition
        .variants
        .iter()
        .find_position(|item| item.name == *variant)
        .with_context(|| {
            format!(
                r#"Couldn't find variant "{}" in enum "{}""#,
                variant,
                path.join("::")
            )
        })?;

    Ok(position_and_enum_variant)
}

/// Structs and enums in ABI can be searched in the same way. 'item' here refers either to an enum or a struct
fn find_item_with_path<'item, T: EnumOrStruct>(
    items_from_abi: Vec<&'item T>,
    path: &[String],
) -> Result<&'item T> {
    // Argument is a module path to an item (module_name::StructName {})
    if path.len() > 1 {
        let path_joined = path.join("::");
        let full_path_item = items_from_abi.into_iter().find(|x| {
            let name = x.name();
            // Also match monomorphized generics, e.g. ABI name `foo::Bar::<u32>` against path `foo::Bar`
            name == path_joined || strip_generic_suffix(&name) == path_joined
        });

        return full_path_item.ok_or_else(|| {
            anyhow!(
                r#"{} "{}" not found in ABI"#,
                T::VARIANT_CAPITALIZED,
                path.join("::")
            )
        });
    }

    // Argument is just the name of the item (Struct {})
    let mut matching_items_from_abi: Vec<&T> = items_from_abi
        .into_iter()
        .filter(|x| base_type_name(&x.name()) == path.last().map_or("", String::as_str))
        .collect();

    ensure!(
        !matching_items_from_abi.is_empty(),
        r#"{} "{}" not found in ABI"#,
        T::VARIANT_CAPITALIZED,
        path.join("::")
    );

    ensure!(
        matching_items_from_abi.len() == 1,
        r#"Found more than one {} "{}" in ABI, please specify a full path to the item"#,
        T::VARIANT,
        path.join("::")
    );

    Ok(matching_items_from_abi.pop().unwrap())
}

fn get_struct_arguments_with_values<'a>(
    arguments: &'a [StructArg<'a>],
    db: &'a SimpleParserDatabase,
) -> Result<Vec<(String, Expr<'a>)>> {
    arguments
        .iter()
        .map(|elem| {
            match elem {
                // Holds info about parameter and argument in struct creation, e.g.:
                // in case of "Struct { a: 1, b: 2 }", two separate StructArgSingle hold info
                // about "a: 1" and "b: 2" respectively.
                StructArg::StructArgSingle(whole_arg) => {
                    match whole_arg.arg_expr(db) {
                        // It's probably a case of constructor invocation `Struct {a, b}` catching variables `a` and `b` from context
                        OptionStructArgExpr::Empty(_) => {
                            bail!(
                                "Shorthand arguments are not allowed - used \"{ident}\", expected \"{ident}: value\"",
                                ident = whole_arg.identifier(db).text(db).to_string(db)
                            )
                        }
                        // Holds info about the argument, e.g.: in case of "a: 1" holds info
                        // about ": 1"
                        OptionStructArgExpr::StructArgExpr(arg_value_with_colon) => Ok((
                            whole_arg.identifier(db).text(db).to_string(db),
                            arg_value_with_colon.expr(db),
                        )),
                    }
                }
                StructArg::StructArgTail(_) => {
                    bail!("Struct initialization with \"..\" operator is not allowed")
                }
            }
        })
        .collect()
}

fn format_invalid_struct_args_error(
    expected_type: &str,
    expected_members: &[AbiNamedMember],
    passed_names: &[&str],
    diagnostics: &[String],
) -> String {
    let headline = format!(
        "Invalid arguments for struct `{expected_type}` constructor: passed {}, expected {}",
        passed_names.len(),
        expected_members.len()
    );
    let passed = passed_names
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    let expected = format_abi_members(expected_members);

    format_passed_vs_expected(
        &headline,
        diagnostics,
        &passed,
        &expected,
        ArgumentListKind::Named,
    )
}

fn format_struct_field_diagnostics(
    expected_members: &[AbiNamedMember],
    passed_names: &[&str],
) -> Vec<String> {
    let passed_set: HashSet<&str> = passed_names.iter().copied().collect();
    let expected_set: HashSet<&str> = expected_members
        .iter()
        .map(|member| member.name.as_str())
        .collect();

    let missing = expected_members
        .iter()
        .map(|member| member.name.as_str())
        .filter(|name| !passed_set.contains(name))
        .collect::<Vec<_>>();
    let unexpected = passed_names
        .iter()
        .copied()
        .filter(|name| !expected_set.contains(name))
        .unique()
        .collect::<Vec<_>>();

    chain!(
        format_field_diagnostic("missing", &missing).into_iter(),
        format_field_diagnostic("unexpected", &unexpected).into_iter(),
    )
    .collect()
}

fn format_field_diagnostic(kind: &str, fields: &[&str]) -> Option<String> {
    match fields {
        [] => None,
        [field] => Some(format!("{kind} field: `{field}`")),
        fields => Some(format!(
            "{kind} fields: {}",
            fields
                .iter()
                .format_with(", ", |field, f| f(&format_args!("`{field}`")))
        )),
    }
}

// Structs
impl SupportedCalldataKind for ExprStructCtorCall<'_> {
    fn transform(
        &self,
        expected_type: &str,
        abi: &[AbiEntry],
        db: &SimpleParserDatabase,
    ) -> Result<AllowedCalldataArgument> {
        let struct_path: Vec<String> = split(&self.path(db), db)?;
        let struct_path_joined = struct_path.clone().join("::");

        validate_path_argument(expected_type, &struct_path_joined)?;

        let structs_from_abi = find_all_structs(abi);
        let struct_abi_definition = find_item_with_path(structs_from_abi, &struct_path)?;

        let struct_args = self
            .arguments(db)
            .arguments(db)
            .elements(db)
            .collect::<Vec<_>>();

        let struct_args_with_values = get_struct_arguments_with_values(&struct_args, db)
            .context("Found invalid expression in struct argument")?;

        let passed_names = struct_args_with_values
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>();
        let diagnostics =
            format_struct_field_diagnostics(&struct_abi_definition.members, &passed_names);

        if !diagnostics.is_empty() {
            bail!(format_invalid_struct_args_error(
                expected_type,
                &struct_abi_definition.members,
                &passed_names,
                &diagnostics,
            ));
        }

        if struct_args_with_values.len() != struct_abi_definition.members.len() {
            bail!(
                r#"Invalid number of struct arguments in struct "{}", expected {} arguments, found {}"#,
                struct_path_joined,
                struct_abi_definition.members.len(),
                struct_args.len()
            )
        }

        // Cairo serializes struct members in the order of their definition, not of the expression
        let fields = struct_abi_definition
            .members
            .iter()
            .map(|abi_member| {
                let (_, expr) = struct_args_with_values
                    .iter()
                    .find(|(arg_name, _)| *arg_name == abi_member.name)
                    .expect("ABI member should be in args - it is checked before with HashSets");
                Ok(CalldataStructField::new(build_representation(
                    expr.clone(),
                    &abi_member.r#type,
                    abi,
                    db,
                )?))
            })
            .collect::<Result<Vec<CalldataStructField>>>()?;

        Ok(AllowedCalldataArgument::Struct(CalldataStruct::new(fields)))
    }
}

fn resolve_enum_variant<'a>(
    variant_name: &str,
    enum_path: &[String],
    expected_type: &'a str,
    abi: &'a [AbiEntry],
) -> Result<ResolvedEnumVariant<'a>> {
    let enum_path_joined = enum_path.join("::");
    validate_path_argument(expected_type, &enum_path_joined)?;

    // First, check if the variant belongs to a corelib type (Option or Result) that is not listed in the contract's ABI.
    if let Some(resolved) = resolve_corelib_enum_variant(expected_type, variant_name)? {
        Ok(resolved)
    } else {
        let (position, variant) = find_enum_variant_position(variant_name, enum_path, abi)?;
        Ok(ResolvedEnumVariant {
            position,
            inner_type: Some(variant.r#type.as_str()).filter(|t| *t != UNIT_TYPE),
        })
    }
}

// Unit enum variants
impl SupportedCalldataKind for ExprPath<'_> {
    fn transform(
        &self,
        expected_type: &str,
        abi: &[AbiEntry],
        db: &SimpleParserDatabase,
    ) -> Result<AllowedCalldataArgument> {
        let path = split(self, db)?;
        let (enum_variant_name, enum_path) = split_variant_from_path(&path)?;

        let resolved = resolve_enum_variant(enum_variant_name, enum_path, expected_type, abi)?;

        ensure!(
            resolved.inner_type.is_none(),
            r#"Variant "{enum_variant_name}" of "{expected_type}" requires a value, use "{enum_variant_name}(<value>)""#
        );

        Ok(AllowedCalldataArgument::Enum(CalldataEnum::new(
            resolved.position,
            None,
        )))
    }
}

// Tuple-like enum variants
impl SupportedCalldataKind for ExprFunctionCall<'_> {
    fn transform(
        &self,
        expected_type: &str,
        abi: &[AbiEntry],
        db: &SimpleParserDatabase,
    ) -> Result<AllowedCalldataArgument> {
        let path = split(&self.path(db), db)?;
        let (enum_variant_name, enum_path) = split_variant_from_path(&path)?;

        let resolved = resolve_enum_variant(enum_variant_name, enum_path, expected_type, abi)?;

        let inner_type = resolved.inner_type.with_context(|| {
            format!(r#"Variant "{enum_variant_name}" of "{expected_type}" takes no value"#)
        })?;

        let arguments = self.arguments(db).arguments(db);

        let mut args_list = parse_argument_list(&arguments, db)?;
        ensure!(
            args_list.len() == 1,
            r#"Variant "{enum_variant_name}" of "{expected_type}" expects exactly 1 argument, got {}"#,
            args_list.len()
        );
        let expr = args_list.pop().unwrap();

        let parsed_expr = build_representation(expr, inner_type, abi, db)?;

        Ok(AllowedCalldataArgument::Enum(CalldataEnum::new(
            resolved.position,
            Some(Box::new(parsed_expr)),
        )))
    }
}

// Tuples
impl SupportedCalldataKind for ExprListParenthesized<'_> {
    fn transform(
        &self,
        expected_type: &str,
        abi: &[AbiEntry],
        db: &SimpleParserDatabase,
    ) -> Result<AllowedCalldataArgument> {
        let Expr::Tuple(tuple) = parse_expression(expected_type, db)? else {
            bail!(r#"Invalid argument type, expected "{expected_type}", got tuple"#);
        };

        let tuple_types = tuple
            .expressions(db)
            .elements(db)
            .map(|element| match element {
                Expr::Path(path) => Ok(path.as_syntax_node().get_text(db)),
                other => bail!(
                    "Unexpected expression found in ABI: {}. Contract ABI may be invalid",
                    other.as_syntax_node().get_text(db)
                ),
            })
            .collect::<Result<Vec<_>>>()?;

        let tuple_expressions = self.expressions(db).elements(db);

        ensure!(
            tuple_expressions.len() == tuple_types.len(),
            r#"Invalid tuple length for type "{expected_type}": expected {} elements, got {}"#,
            tuple_types.len(),
            tuple_expressions.len()
        );

        let parsed_exprs = tuple_expressions
            .zip(tuple_types)
            .map(|(expr, single_param)| build_representation(expr, single_param, abi, db))
            .collect::<Result<Vec<_>>>()?;

        Ok(AllowedCalldataArgument::Tuple(CalldataTuple::new(
            parsed_exprs,
        )))
    }
}
