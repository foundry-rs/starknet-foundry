//! Support for `#[fork(..., block_numbers: [N1, N2, ...])]`.
//!
//! The attribute only sets a fork config that lists all blocks. `snforge` turns every test with
//! such config into one test case per block. The cases keep the name of the test and are told
//! apart by the block number shown in the output. Doing it at runtime keeps it independent of
//! the order in which attributes are expanded.

use super::{BLOCK_NUMBERS_ARG, ForkCollector};
use crate::{
    args::Arguments,
    attributes::ErrorExt,
    cairo_expression::CairoExpression,
    create_single_token,
    types::{Number, ParseFromExpr},
};
use cairo_lang_macro::{Diagnostic, TokenStream, quote};
use cairo_lang_parser::utils::SimpleParserDatabase;
use cairo_lang_syntax::node::ast::{Expr, OptionFixedSizeArraySize};
use std::collections::HashSet;
use url::Url;

pub fn for_each_block_args(
    db: &SimpleParserDatabase,
    args: &Arguments,
) -> Result<TokenStream, Diagnostic> {
    if args.has_unnamed() {
        args.assert_no_shorthand::<ForkCollector>()?;
        let &[(_, name)] = args.unnamed().of_length::<1, ForkCollector>()?;
        let named_args = args.named();
        named_args.allow_only::<ForkCollector>(&[BLOCK_NUMBERS_ARG])?;

        let name = String::parse_from_expr::<ForkCollector>(db, name, "name")?;
        let block_numbers = parse_block_numbers(db, named_args.as_once(BLOCK_NUMBERS_ARG)?)?;

        let name = name.as_cairo_expression();

        Ok(quote!(
            snforge_std::_internals::config_types::ForkConfig::OverriddenForEachBlock(
                snforge_std::_internals::config_types::OverriddenForEachBlockForkConfig {
                    name: #name,
                    block_numbers: #block_numbers
                }
            )
        ))
    } else {
        let named_args = args.named_only::<ForkCollector>(db, &["url", BLOCK_NUMBERS_ARG])?;

        let url = Url::parse_from_expr::<ForkCollector>(db, named_args.as_once("url")?, "url")?;
        let block_numbers = parse_block_numbers(db, named_args.as_once(BLOCK_NUMBERS_ARG)?)?;

        let url = url.as_cairo_expression();

        Ok(quote!(
            snforge_std::_internals::config_types::ForkConfig::InlineForEachBlock(
                snforge_std::_internals::config_types::InlineForEachBlockForkConfig {
                    url: #url,
                    block_numbers: #block_numbers
                }
            )
        ))
    }
}

/// Parses `[N1, N2, ...]` and returns it as a Cairo `array![...]` expression.
fn parse_block_numbers(db: &SimpleParserDatabase, expr: &Expr) -> Result<TokenStream, Diagnostic> {
    let not_a_list = || {
        ForkCollector::error(format!(
            "<{BLOCK_NUMBERS_ARG}> should be a list of number literals, e.g. [123, 456]"
        ))
    };

    let Expr::FixedSizeArray(array) = expr else {
        return Err(not_a_list());
    };

    if matches!(
        array.size(db),
        OptionFixedSizeArraySize::FixedSizeArraySize(_)
    ) {
        return Err(not_a_list());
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

        block_numbers.push(format!("0x{block_number:x}"));
    }

    Ok(TokenStream::new(vec![create_single_token(format!(
        "array![{}]",
        block_numbers.join(", ")
    ))]))
}
