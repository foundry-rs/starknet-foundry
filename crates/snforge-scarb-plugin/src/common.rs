use crate::{
    args::Arguments,
    attributes::{
        AttributeInfo,
        fork::{BLOCK_NUMBERS_ARG, ForkCollector},
        fuzzer::{FuzzerCollector, FuzzerConfigCollector, wrapper::FuzzerWrapperCollector},
        test::TestCollector,
        test_case::TestCaseCollector,
    },
    parse::{parse, parse_args},
    utils::create_single_token,
};
use cairo_lang_macro::{Diagnostic, Diagnostics, ProcMacroResult, TokenStream, quote};
use cairo_lang_parser::utils::SimpleParserDatabase;
use cairo_lang_syntax::node::helpers::QueryAttrs;
use cairo_lang_syntax::node::with_db::SyntaxNodeWithDb;
use cairo_lang_syntax::node::{
    Terminal, TypedSyntaxNode,
    ast::{ArgClause, FunctionWithBody, OptionArgListParenthesized},
};
use cairo_lang_utils::Upcast;

#[expect(clippy::needless_pass_by_value)]
pub fn into_proc_macro_result(
    args: TokenStream,
    item: TokenStream,
    handler: impl Fn(
        &TokenStream,
        &TokenStream,
        &mut Vec<Diagnostic>,
    ) -> Result<TokenStream, Diagnostics>,
) -> ProcMacroResult {
    let mut warns = vec![]; // `Vec<Diagnostic>` instead of `Diagnostics` because `Diagnostics` does not allow to push ready `Diagnostic`

    match handler(&args, &item, &mut warns) {
        Ok(item) => ProcMacroResult::new(item).with_diagnostics(warns.into()),
        Err(mut diagnostics) => {
            diagnostics.extend(warns);
            ProcMacroResult::new(item).with_diagnostics(diagnostics)
        }
    }
}

pub fn with_parsed_values<Collector>(
    args: &TokenStream,
    item: &TokenStream,
    warns: &mut Vec<Diagnostic>,
    handler: impl Fn(
        //func item
        &SimpleParserDatabase,
        &FunctionWithBody,
        //args
        &SimpleParserDatabase,
        Arguments,
        //warns
        &mut Vec<Diagnostic>,
    ) -> Result<TokenStream, Diagnostics>,
) -> Result<TokenStream, Diagnostics>
where
    Collector: AttributeInfo,
{
    let (db, func) = parse::<Collector>(item)?;

    let db = db.upcast();

    let (args_db, args) = parse_args(args);
    let args_db = args_db.upcast();

    let args = Arguments::new::<Collector>(args_db, args, warns);

    handler(db, &func, args_db, args, warns)
}

fn has_any_attribute(
    db: &SimpleParserDatabase,
    func: &FunctionWithBody,
    attr_names: &[&str],
) -> bool {
    func.attributes(db).elements(db).any(|attr| {
        attr_names.contains(
            &attr
                .attr(db)
                .as_syntax_node()
                .get_text_without_trivia(db)
                .as_str(),
        )
    })
}

pub fn has_fuzzer_attribute(db: &SimpleParserDatabase, func: &FunctionWithBody) -> bool {
    const FUZZER_ATTRIBUTES: [&str; 3] = [
        FuzzerCollector::ATTR_NAME,
        FuzzerWrapperCollector::ATTR_NAME,
        FuzzerConfigCollector::ATTR_NAME,
    ];
    has_any_attribute(db, func, &FUZZER_ATTRIBUTES)
}

pub fn has_test_case_attribute(db: &SimpleParserDatabase, func: &FunctionWithBody) -> bool {
    const TEST_CASE_ATTRIBUTES: [&str; 1] = [TestCaseCollector::ATTR_NAME];
    has_any_attribute(db, func, &TEST_CASE_ATTRIBUTES)
}

pub fn has_test_attribute(db: &SimpleParserDatabase, func: &FunctionWithBody) -> bool {
    const TEST_ATTRIBUTES: [&str; 1] = [TestCollector::ATTR_NAME];
    has_any_attribute(db, func, &TEST_ATTRIBUTES)
}

/// Whether the function has `#[fork(..., block_numbers: [...])]` that was not expanded yet.
pub fn has_fork_with_block_numbers(db: &SimpleParserDatabase, func: &FunctionWithBody) -> bool {
    func.attributes(db)
        .query_attr(db, ForkCollector::ATTR_NAME)
        .any(|attr| match attr.arguments(db) {
            OptionArgListParenthesized::Empty(_) => false,
            OptionArgListParenthesized::ArgListParenthesized(args) => args
                .arguments(db)
                .elements(db)
                .any(|arg| match arg.arg_clause(db) {
                    ArgClause::Named(named) => named.name(db).text(db) == BLOCK_NUMBERS_ARG,
                    _ => false,
                }),
        })
}

/// `#[fork(..., block_numbers: [...])]` turns the function into one copy per block, so attributes
/// that generate test executables have to wait until that happens. Attributes are expanded in
/// order, so this moves the attribute being expanded to the end of the attribute list, after
/// `#[fork]`. The relative order of deferred attributes is preserved.
///
/// Returns `None` if the attribute does not need to be deferred.
pub fn defer_after_fork_with_block_numbers<Collector: AttributeInfo>(
    args: &TokenStream,
    item: &TokenStream,
) -> Option<ProcMacroResult> {
    let (db, func) = parse::<Collector>(item).ok()?;
    let db: &SimpleParserDatabase = db.upcast();

    if !has_fork_with_block_numbers(db, &func) {
        return None;
    }

    let attrs = func.attributes(db).as_syntax_node();
    let attrs = SyntaxNodeWithDb::new(&attrs, db);
    let vis = func.visibility(db).as_syntax_node();
    let vis = SyntaxNodeWithDb::new(&vis, db);
    let declaration = func.declaration(db).as_syntax_node();
    let declaration = SyntaxNodeWithDb::new(&declaration, db);
    let body = func.body(db).as_syntax_node();
    let body = SyntaxNodeWithDb::new(&body, db);

    let attr_name = create_single_token(Collector::ATTR_NAME);
    let args = args.clone();

    Some(ProcMacroResult::new(quote!(
        #attrs
        #[#attr_name #args]
        #vis #declaration
        #body
    )))
}
