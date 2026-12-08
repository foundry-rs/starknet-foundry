use super::{
    AttributeInfo, ErrorExt,
    extract_config::{ExtractConfigCollector, config_fn_ident, fuzzer_config_fn_ident},
};
use crate::asserts::assert_is_used_once;
use crate::common::{
    defer_after_fork_with_block_numbers, has_fuzzer_attribute, has_test_case_attribute,
};
use crate::external_inputs::ExternalInput;
use crate::utils::create_single_token;
use crate::{
    args::Arguments,
    common::{into_proc_macro_result, with_parsed_values},
    format_ident,
};
use cairo_lang_macro::{Diagnostic, Diagnostics, ProcMacroResult, TokenStream, quote};
use cairo_lang_parser::utils::SimpleParserDatabase;
use cairo_lang_syntax::node::with_db::SyntaxNodeWithDb;
use cairo_lang_syntax::node::{Terminal, TypedSyntaxNode, ast::FunctionWithBody};

pub struct TestCollector;

impl AttributeInfo for TestCollector {
    const ATTR_NAME: &'static str = "test";
}

#[must_use]
pub fn test(args: TokenStream, item: TokenStream) -> ProcMacroResult {
    if let Some(deferred) = defer_after_fork_with_block_numbers::<TestCollector>(&args, &item) {
        return deferred;
    }

    into_proc_macro_result(args, item, |args, item, warns| {
        with_parsed_values::<TestCollector>(args, item, warns, test_internal)
    })
}

#[expect(clippy::needless_pass_by_value)]
fn test_internal(
    db: &SimpleParserDatabase,
    func: &FunctionWithBody,
    _args_db: &SimpleParserDatabase,
    args: Arguments,
    _warns: &mut Vec<Diagnostic>,
) -> Result<TokenStream, Diagnostics> {
    assert_is_used_once::<TestCollector>(db, func)?;
    args.assert_is_empty::<TestCollector>()?;
    ensure_parameters_only_with_fuzzer_or_test_case_attribute(db, func)?;

    let has_test_case = has_test_case_attribute(db, func);
    let has_fuzzer = has_fuzzer_attribute(db, func);

    // If the function has `#[test_case]` attribute and does not have `#[fuzzer]`, we can
    // safely skip code generation from `#[test]`. It will be handled later by `#[test_case]`.
    if has_test_case && !has_fuzzer {
        let func_item = func.as_syntax_node();
        let func_item = SyntaxNodeWithDb::new(&func_item, db);

        return Ok(quote!(
            #func_item
        ));
    }

    let extract_config_marker = create_single_token(ExtractConfigCollector::ATTR_NAME);

    let name = func.declaration(db).name(db).text(db).to_string();

    let test_filter = ExternalInput::get().forge_test_filter;

    let should_run_test = match test_filter {
        Some(ref filter) => name.contains(filter),
        None => true,
    };

    let has_fuzzer = has_fuzzer_attribute(db, func);

    // If there is `#[fuzzer]` attribute, called function is suffixed with `__snforge_internal_fuzzer_generated`
    // `#[__fuzzer_wrapper]` is responsible for adding this suffix.
    let called_func_ident = if has_fuzzer {
        format_ident!("{name}__snforge_internal_fuzzer_generated")
    } else {
        format_ident!("{name}")
    };
    let called_func = TokenStream::new(vec![called_func_ident]);

    let signature = func.declaration(db).signature(db).as_syntax_node();
    let signature = SyntaxNodeWithDb::new(&signature, db);
    let signature = quote! { #signature };

    let attributes = func.attributes(db).as_syntax_node();
    let attributes = SyntaxNodeWithDb::new(&attributes, db);

    let test_func = TokenStream::new(vec![format_ident!(
        "{}__snforge_internal_test_generated",
        name
    )]);
    let func_name_node = func.declaration(db).name(db).as_syntax_node();
    let func_name_ident = SyntaxNodeWithDb::new(&func_name_node, db);

    let body = func.body(db).as_syntax_node();
    let body = SyntaxNodeWithDb::new(&body, db);
    let vis = func.visibility(db).as_syntax_node();
    let vis = SyntaxNodeWithDb::new(&vis, db);

    let test_fn = quote!(
        #attributes
        #[#extract_config_marker]
        #vis fn #func_name_ident #signature
        #body
    );

    if should_run_test {
        let call_args = TokenStream::empty();
        // The fuzzed test also needs the fuzzer config, which is kept out of the shared config.
        let config_fn = if has_fuzzer {
            fuzzer_config_fn_ident(&name)
        } else {
            config_fn_ident(&name)
        };

        let test_func_with_attrs =
            test_func_with_attrs(&test_func, &called_func, &call_args, &config_fn);

        Ok(quote!(
            #test_func_with_attrs

            #test_fn
        ))
    } else {
        Ok(test_fn)
    }
}

fn ensure_parameters_only_with_fuzzer_or_test_case_attribute(
    db: &SimpleParserDatabase,
    func: &FunctionWithBody,
) -> Result<(), Diagnostic> {
    if has_parameters(db, func)
        && !has_fuzzer_attribute(db, func)
        && !has_test_case_attribute(db, func)
    {
        Err(TestCollector::error(
            "function with parameters must have #[fuzzer] or #[test_case] attribute",
        ))?;
    }

    Ok(())
}

fn has_parameters(db: &SimpleParserDatabase, func: &FunctionWithBody) -> bool {
    func.declaration(db)
        .signature(db)
        .parameters(db)
        .elements(db)
        .len()
        != 0
}

#[must_use]
pub fn test_func_with_attrs(
    test_fn_name: &TokenStream,
    fn_name: &TokenStream,
    call_args: &TokenStream,
    config_fn: &TokenStream,
) -> TokenStream {
    let test_fn_name = test_fn_name.clone();
    let fn_name = fn_name.clone();
    let call_args = call_args.clone();
    let config_fn = config_fn.clone();
    let out_of_gas = create_single_token("'Out of gas'");
    quote!(
        #[implicit_precedence(core::pedersen::Pedersen, core::RangeCheck, core::integer::Bitwise, core::ec::EcOp, core::poseidon::Poseidon, core::SegmentArena, core::circuit::RangeCheck96, core::circuit::AddMod, core::circuit::MulMod, core::gas::GasBuiltin, System)]
        #[snforge_internal_test_executable]
        fn #test_fn_name(mut _data: Span<felt252>) -> Span::<felt252> {
            core::internal::require_implicit::<System>();
            core::internal::revoke_ap_tracking();
            core::option::OptionTraitImpl::expect(core::gas::withdraw_gas(), #out_of_gas);

            core::option::OptionTraitImpl::expect(
                core::gas::withdraw_gas_all(core::gas::get_builtin_costs()), #out_of_gas
            );
            if snforge_std::_internals::is_config_run() {
                #config_fn ();

                let mut arr = ArrayTrait::new();
                return core::array::ArrayTrait::span(@arr);
            }

            let _ = #fn_name (#call_args);

            let mut arr = ArrayTrait::new();
            core::array::ArrayTrait::span(@arr)
        }
    )
}
