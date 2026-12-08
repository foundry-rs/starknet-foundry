use self::block_id::{BlockId, BlockIdVariants};
use crate::{
    args::Arguments,
    attributes::{AttributeCollector, AttributeInfo, AttributeTypeData},
    branch,
    cairo_expression::CairoExpression,
    common::{into_proc_macro_result, with_parsed_values},
    config_statement::with_config_cheatcodes,
    types::ParseFromExpr,
};
use cairo_lang_macro::{Diagnostic, Diagnostics, ProcMacroResult, Severity, TokenStream, quote};
use cairo_lang_parser::utils::SimpleParserDatabase;
use cairo_lang_syntax::node::ast::FunctionWithBody;
use url::Url;

mod block_id;
mod block_numbers;

/// Name of the `#[fork]` argument that makes the test run once per listed block.
pub const BLOCK_NUMBERS_ARG: &str = "block_numbers";

pub struct ForkCollector;

impl AttributeInfo for ForkCollector {
    const ATTR_NAME: &'static str = "fork";
}

impl AttributeTypeData for ForkCollector {
    const CHEATCODE_NAME: &'static str = "set_config_fork";
}

impl AttributeCollector for ForkCollector {
    fn args_into_config_expression(
        db: &SimpleParserDatabase,
        args: Arguments,
        _warns: &mut Vec<Diagnostic>,
    ) -> Result<TokenStream, Diagnostics> {
        let expr = branch!(
            inline_args(db, &args),
            overridden_args(db, &args),
            from_file_args(db, &args)
        )?;

        Ok(expr)
    }
}

fn inline_args(db: &SimpleParserDatabase, args: &Arguments) -> Result<TokenStream, Diagnostic> {
    let named_args =
        args.named_only::<ForkCollector>(db, &["url", "block_hash", "block_number", "block_tag"])?;

    let block_id = named_args.one_of_once(&[
        BlockIdVariants::Hash,
        BlockIdVariants::Number,
        BlockIdVariants::Tag,
    ])?;
    let url = named_args.as_once("url")?;

    let block_id = BlockId::parse_from_expr::<ForkCollector>(db, &block_id, block_id.0.as_ref())?;
    let url = Url::parse_from_expr::<ForkCollector>(db, url, "url")?;

    let block_id = block_id.as_cairo_expression();
    let url = url.as_cairo_expression();

    Ok(quote!(
        snforge_std::_internals::config_types::ForkConfig::Inline(
            snforge_std::_internals::config_types::InlineForkConfig {
                url: #url,
                block: #block_id
            }
        )
    ))
}

fn from_file_args(db: &SimpleParserDatabase, args: &Arguments) -> Result<TokenStream, Diagnostic> {
    let &[arg] = args
        .unnamed_only::<ForkCollector>()?
        .of_length::<1, ForkCollector>()?;

    let name = String::parse_from_expr::<ForkCollector>(db, arg.1, arg.0.to_string().as_str())?;

    let name = name.as_cairo_expression();

    Ok(quote!(snforge_std::_internals::config_types::ForkConfig::Named(#name)))
}

fn overridden_args(db: &SimpleParserDatabase, args: &Arguments) -> Result<TokenStream, Diagnostic> {
    let &[arg] = args.unnamed().of_length::<1, ForkCollector>()?;

    let named_args = args.named();
    named_args.allow_only::<ForkCollector>(&["block_hash", "block_number", "block_tag"])?;

    let block_id = named_args.one_of_once(&[
        BlockIdVariants::Hash,
        BlockIdVariants::Number,
        BlockIdVariants::Tag,
    ])?;

    let block_id = BlockId::parse_from_expr::<ForkCollector>(db, &block_id, block_id.0.as_ref())?;
    let name = String::parse_from_expr::<ForkCollector>(db, arg.1, arg.0.to_string().as_str())?;

    let block_id = block_id.as_cairo_expression();
    let name = name.as_cairo_expression();

    Ok(quote!(
        snforge_std::_internals::config_types::ForkConfig::Overridden(
            snforge_std::_internals::config_types::OverriddenForkConfig {
                block: #block_id,
                name: #name
            }
        )
    ))
}

#[must_use]
pub fn fork(args: TokenStream, item: TokenStream) -> ProcMacroResult {
    into_proc_macro_result(args, item, |args, item, warns| {
        with_parsed_values::<ForkCollector>(args, item, warns, fork_internal)
    })
}

fn fork_internal(
    db: &SimpleParserDatabase,
    func: &FunctionWithBody,
    args_db: &SimpleParserDatabase,
    args: Arguments,
    warns: &mut Vec<Diagnostic>,
) -> Result<TokenStream, Diagnostics> {
    if args.named().contains_key(BLOCK_NUMBERS_ARG) {
        block_numbers::fork_for_each_block(db, func, args_db, &args)
    } else {
        with_config_cheatcodes::<ForkCollector>(db, func, args_db, args, warns)
    }
}
