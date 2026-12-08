//! Support for `#[fork(..., block_numbers: [N1, N2, ...])]`.
//!
//! The function is copied once per listed block. Every copy is named `<name>_block_<N>` and gets
//! a regular single-block `#[fork(..., block_number: N)]`, which is then expanded as usual.
//!
//! Attributes that generate test executables (`#[test]`, `#[test_case]` and `#[fuzzer]`) defer
//! their expansion until this one has run (see [`crate::common::defer_after_fork_with_block_numbers`]),
//! so each copy becomes a separate test.

use super::{BLOCK_NUMBERS_ARG, BlockIdVariants, ForkCollector};
use crate::{
    args::Arguments,
    asserts::assert_is_used_once,
    attributes::{AttributeInfo, ErrorExt},
    create_single_token, format_ident,
    types::{Number, ParseFromExpr},
};
use cairo_lang_macro::{Diagnostic, Diagnostics, TokenStream, quote};
use cairo_lang_parser::utils::SimpleParserDatabase;
use cairo_lang_syntax::node::{
    Terminal, TypedSyntaxNode,
    ast::{Expr, FunctionWithBody, OptionFixedSizeArraySize},
    with_db::SyntaxNodeWithDb,
};
use std::collections::HashSet;
use url::Url;

pub fn fork_for_each_block(
    db: &SimpleParserDatabase,
    func: &FunctionWithBody,
    args_db: &SimpleParserDatabase,
    args: &Arguments,
) -> Result<TokenStream, Diagnostics> {
    assert_is_used_once::<ForkCollector>(db, func)?;

    let (fork_target, block_numbers) = parse_fork_target(args_db, args)?;
    let block_numbers = parse_block_numbers(args_db, &block_numbers)?;

    let declaration = func.declaration(db);
    let name = declaration.name(db).text(db).to_string();

    let attrs = func.attributes(db).as_syntax_node();
    let attrs = SyntaxNodeWithDb::new(&attrs, db);
    let vis = func.visibility(db).as_syntax_node();
    let vis = SyntaxNodeWithDb::new(&vis, db);
    let optional_const = declaration.optional_const(db).as_syntax_node();
    let optional_const = SyntaxNodeWithDb::new(&optional_const, db);
    let generic_params = declaration.generic_params(db).as_syntax_node();
    let generic_params = SyntaxNodeWithDb::new(&generic_params, db);
    let signature = declaration.signature(db).as_syntax_node();
    let signature = SyntaxNodeWithDb::new(&signature, db);
    let body = func.body(db).as_syntax_node();
    let body = SyntaxNodeWithDb::new(&body, db);

    let fork_attr = create_single_token(ForkCollector::ATTR_NAME);

    let mut result = TokenStream::empty();

    for block_number in block_numbers {
        let fork_args = create_single_token(format!(
            "({fork_target}, {}: {block_number})",
            BlockIdVariants::Number.as_ref()
        ));
        let fn_name = TokenStream::new(vec![format_ident!("{name}_block_{block_number}")]);

        result.extend(quote!(
            #[#fork_attr #fork_args]
            #attrs
            #vis #optional_const fn #fn_name #generic_params #signature
            #body
        ));
    }

    Ok(result)
}

/// Returns the part of the arguments that selects the fork (either `"<name>"` or `url: "<url>"`)
/// and the `block_numbers` expression.
fn parse_fork_target(
    db: &SimpleParserDatabase,
    args: &Arguments,
) -> Result<(String, Expr), Diagnostic> {
    if args.has_unnamed() {
        let &[(_, name)] = args.unnamed().of_length::<1, ForkCollector>()?;
        let named_args = args.named();
        named_args.allow_only::<ForkCollector>(&[BLOCK_NUMBERS_ARG])?;

        String::parse_from_expr::<ForkCollector>(db, name, "name")?;
        let block_numbers = named_args.as_once(BLOCK_NUMBERS_ARG)?.clone();

        Ok((expr_text(db, name), block_numbers))
    } else {
        let named_args = args.named_only::<ForkCollector>(db, &["url", BLOCK_NUMBERS_ARG])?;
        let url = named_args.as_once("url")?;

        Url::parse_from_expr::<ForkCollector>(db, url, "url")?;
        let block_numbers = named_args.as_once(BLOCK_NUMBERS_ARG)?.clone();

        Ok((format!("url: {}", expr_text(db, url)), block_numbers))
    }
}

fn parse_block_numbers(db: &SimpleParserDatabase, expr: &Expr) -> Result<Vec<u64>, Diagnostic> {
    let Expr::FixedSizeArray(array) = expr else {
        return Err(ForkCollector::error(format!(
            "<{BLOCK_NUMBERS_ARG}> should be a list of number literals, e.g. [123, 456]"
        )));
    };

    if matches!(
        array.size(db),
        OptionFixedSizeArraySize::FixedSizeArraySize(_)
    ) {
        return Err(ForkCollector::error(format!(
            "<{BLOCK_NUMBERS_ARG}> should be a list of number literals, e.g. [123, 456]"
        )));
    }

    let exprs = array.exprs(db).elements_vec(db);

    if exprs.is_empty() {
        return Err(ForkCollector::error(format!(
            "<{BLOCK_NUMBERS_ARG}> must contain at least one block number"
        )));
    }

    let mut seen = HashSet::new();
    let mut block_numbers = Vec::with_capacity(exprs.len());

    for expr in &exprs {
        let Number(number) = Number::parse_from_expr::<ForkCollector>(db, expr, BLOCK_NUMBERS_ARG)?;

        let block_number = u64::try_from(&number).map_err(|_| {
            ForkCollector::error(format!(
                "<{BLOCK_NUMBERS_ARG}> contains invalid block number: {number}, expected a value between 0 and {}",
                u64::MAX
            ))
        })?;

        if !seen.insert(block_number) {
            return Err(ForkCollector::error(format!(
                "<{BLOCK_NUMBERS_ARG}> contains duplicated block number: {block_number}"
            )));
        }

        block_numbers.push(block_number);
    }

    Ok(block_numbers)
}

fn expr_text(db: &SimpleParserDatabase, expr: &Expr) -> String {
    expr.as_syntax_node().get_text_without_trivia(db)
}
