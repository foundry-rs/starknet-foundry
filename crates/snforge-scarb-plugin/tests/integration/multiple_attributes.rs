use crate::utils::{assert_diagnostics, empty_function, format_output, get_function};
use cairo_lang_macro::{Diagnostic, TextSpan, Token, TokenStream, TokenTree, quote};
use snforge_scarb_plugin::attributes::fuzzer::wrapper::fuzzer_wrapper;
use snforge_scarb_plugin::attributes::fuzzer::{fuzzer, fuzzer_config};
use snforge_scarb_plugin::attributes::{available_gas::available_gas, fork::fork, test::test};
use snforge_scarb_plugin::create_single_token;

#[test]
fn works_with_few_attributes() {
    let args = TokenStream::empty();

    let result = test(args, empty_function());

    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_test" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    let item = get_function(&result.token_stream, "empty_fn", false);
    let args = quote!((l1_gas: 1, l1_data_gas: 2, l2_gas: 3));

    let result = available_gas(args, item);

    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_available_gas" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    let item = result.token_stream;
    let args = quote!(("test"));

    let result = fork(args, item);

    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_fork" }, {
        insta::assert_snapshot!(format_output(&result));
    });
}

#[test]
fn works_with_fuzzer() {
    let args = TokenStream::empty();
    let item = quote!(
        #[fuzzer]
        fn empty_fn(f: felt252) {}
    );

    let result = test(args, item);

    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_test" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    // The compiler strips the `#[fuzzer]` attribute before expanding it, so remove it here too
    let item = get_function(&result.token_stream, "empty_fn", false).to_string();
    let item = TokenStream::new(vec![TokenTree::Ident(Token::new(
        item.replacen("#[fuzzer]", "", 1),
        TextSpan::call_site(),
    ))]);
    let args = quote!((runs: 123, seed: 321));

    let result = fuzzer(args, item);

    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_fuzzer" }, {
        insta::assert_snapshot!(format_output(&result));
    });
}

#[test]
fn fuzzer_without_params_after_test() {
    let args = TokenStream::empty();
    let item = quote!(
        #[fuzzer]
        fn empty_fn() {}
    );

    let result = test(args, item);

    assert_diagnostics(&result, &[]);
    assert!(
        result
            .token_stream
            .to_string()
            .contains("empty_fn__snforge_internal_fuzzer_generated();")
    );

    // The compiler strips the `#[fuzzer]` attribute before expanding it, so remove it here too
    let item = get_function(&result.token_stream, "empty_fn", false).to_string();
    let item = TokenStream::new(vec![TokenTree::Ident(Token::new(
        item.replacen("#[fuzzer]", "", 1),
        TextSpan::call_site(),
    ))]);

    let result = fuzzer(TokenStream::empty(), item);

    assert_diagnostics(
        &result,
        &[Diagnostic::error(
            "#[fuzzer] function requires at least one parameter",
        )],
    );

    // Despite the error, `#[fuzzer]` still expands the function, so the function called by
    // `#[test]` is generated and no additional "Function not found" error is emitted
    assert!(
        result
            .token_stream
            .to_string()
            .contains("#[__fuzzer_wrapper]")
    );

    let item = get_function(&result.token_stream, "empty_fn", true);
    let result = fuzzer_wrapper(TokenStream::empty(), item);

    assert_diagnostics(&result, &[]);
    assert!(
        result
            .token_stream
            .to_string()
            .contains("fn empty_fn__snforge_internal_fuzzer_generated()")
    );
}

#[test]
fn works_with_fuzzer_before_test() {
    let item = quote!(
        fn empty_fn(f: felt252) {}
    );
    let fuzzer_args = quote!((runs: 123, seed: 321));
    let fuzzer_res = fuzzer(fuzzer_args, item);
    assert_diagnostics(&fuzzer_res, &[]);

    insta::with_settings!({ snapshot_suffix => "after_fuzzer" }, {
        insta::assert_snapshot!(format_output(&fuzzer_res));
    });

    let test_args = TokenStream::empty();
    let item = get_function(&fuzzer_res.token_stream, "empty_fn", false);
    let result = test(test_args, item);

    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_test" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    // We need to remove `#[__fuzzer_wrapper]` to be able to call `fuzzer_wrapper()` again
    let item = get_function(&result.token_stream, "empty_fn", true);
    let item = quote!(
        #[implicit_precedence(core::pedersen::Pedersen, core::RangeCheck, core::integer::Bitwise, core::ec::EcOp, core::poseidon::Poseidon, core::SegmentArena, core::circuit::RangeCheck96, core::circuit::AddMod, core::circuit::MulMod, core::gas::GasBuiltin, System)]
        #[snforge_internal_test_executable]
        #item

        #[__fuzzer_config(runs: 123, seed: 321)]
        #[__snforge_extract_config]
        fn empty_fn() {}
    );
    let result = fuzzer_wrapper(TokenStream::empty(), item);

    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_fuzzer_wrapper" }, {
        insta::assert_snapshot!(format_output(&result));
    });
}

#[test]
fn works_with_fuzzer_config_wrapper() {
    let item = quote!(
        fn empty_fn(f: felt252) {}
    );
    let args = quote!((l2_gas: 999));

    let result = available_gas(args, item);

    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_available_gas" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    // Append `#[fuzzer]` so we can use `test()`
    let mut item = TokenStream::new(vec![create_single_token("#[fuzzer]")]);
    item.extend(result.token_stream);

    let result = test(TokenStream::empty(), item);
    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_test" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    // Skip all the lines including `#[fuzzer]` that was appended previously
    let item = get_function(&result.token_stream, "empty_fn", true);
    let extract_config_marker =
        TokenStream::new(vec![create_single_token("__snforge_extract_config")]);
    let item = quote! {
        #[#extract_config_marker]
        #item
    };
    let args = quote!((runs: 123, seed: 321));

    let result = fuzzer_config(args, item);
    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_fuzzer_config" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    let item = get_function(&result.token_stream, "empty_fn", false);
    let args = TokenStream::empty();

    let result = fuzzer_wrapper(args, item);

    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_fuzzer_wrapper" }, {
        insta::assert_snapshot!(format_output(&result));
    });
}

use snforge_scarb_plugin::attributes::test_case::test_case;

#[test]
fn works_with_test_fuzzer_and_test_case() {
    // Ad 1. We must add `#[test_case]` first so `#[test]` will not throw
    // diagnostic error "function with parameters must have #[fuzzer] or #[test_case] attribute".
    // It will be later removed (Ad 2.).
    let item = quote!(
        #[test_case(name: "one_and_two", 1, 2, 3)]
        fn test_add(x: i128, y: i128, expected: i128) {}
    );

    let result = test(TokenStream::empty(), item.clone());
    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_test" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    let item = get_function(&result.token_stream, "test_add", false);
    let result = fuzzer(TokenStream::empty(), item);
    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_fuzzer" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    // Ad 2. Now, we need to remove `#[test_case]` before calling `test_case()`.
    let item = get_function(&result.token_stream, "test_add", true);
    let item = quote! {
        #[__fuzzer_config]
        #[__fuzzer_wrapper]
        #item
    };

    let args = quote!((name: "one_and_two", 1, 2, 3));
    let result = test_case(args, item);
    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_test_case" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    let item = get_function(&result.token_stream, "test_add", true);
    let item = quote!(
        #[implicit_precedence(core::pedersen::Pedersen, core::RangeCheck, core::integer::Bitwise, core::ec::EcOp, core::poseidon::Poseidon, core::SegmentArena, core::circuit::RangeCheck96, core::circuit::AddMod, core::circuit::MulMod, core::gas::GasBuiltin, System)]
        #[snforge_internal_test_executable]
        fn test_add_one_and_two(mut _data: Span<felt252>) -> Span::<felt252> {
            core::internal::require_implicit::<System>();
            core::internal::revoke_ap_tracking();
            core::option::OptionTraitImpl::expect(core::gas::withdraw_gas(), "Out of gas");
            core::option::OptionTraitImpl::expect(
                core::gas::withdraw_gas_all(core::gas::get_builtin_costs()), "Out of gas",
            );
            test_add(1, 2, 3);
            let mut arr = ArrayTrait::new();
            core::array::ArrayTrait::span(@arr)
        }

        #[__fuzzer_wrapper]
        #item
    );
    let result = fuzzer_config(TokenStream::empty(), item);

    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_fuzzer_config" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    let item = get_function(&result.token_stream, "test_add_one_and_two", false);
    let result = fuzzer_wrapper(TokenStream::empty(), item);

    assert_diagnostics(&result, &[]);

    insta::with_settings!({ snapshot_suffix => "after_fuzzer_wrapper" }, {
        insta::assert_snapshot!(format_output(&result));
    });
}

#[test]
fn test_and_fuzzer_wait_for_fork_with_block_numbers() {
    let item = quote!(
        #[test]
        #[fuzzer(runs: 10)]
        #[fork("test", block_numbers: [1, 2])]
        #[available_gas(l2_gas: 999)]
        fn empty_fn(x: felt252) {}
    );

    // `#[test]` is moved after `#[fork]`.
    let result = test(TokenStream::empty(), without_first_attribute(&item));
    assert_diagnostics(&result, &[]);
    insta::with_settings!({ snapshot_suffix => "after_test" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    // `#[fuzzer]` is moved after `#[fork]` and the deferred `#[test]`, keeping their order.
    let result = fuzzer(
        quote!((runs: 10)),
        without_first_attribute(&result.token_stream),
    );
    assert_diagnostics(&result, &[]);
    insta::with_settings!({ snapshot_suffix => "after_fuzzer" }, {
        insta::assert_snapshot!(format_output(&result));
    });

    // `#[fork]` creates a copy of the test for each block.
    let result = fork(
        quote!(("test", block_numbers: [1, 2])),
        without_first_attribute(&result.token_stream),
    );
    assert_diagnostics(&result, &[]);
    insta::with_settings!({ snapshot_suffix => "after_fork" }, {
        insta::assert_snapshot!(format_output(&result));
    });
}

/// Simulates the compiler: removes the attribute that is expanded next from the item.
fn without_first_attribute(item: &TokenStream) -> TokenStream {
    let code = item.to_string();
    let code = code
        .trim_start()
        .strip_prefix('#')
        .expect("item should start with an attribute");
    let mut depth = 0;
    let end = code
        .char_indices()
        .find(|&(_, c)| {
            match c {
                '[' => depth += 1,
                ']' => depth -= 1,
                _ => {}
            }
            depth == 0
        })
        .unwrap()
        .0;
    TokenStream::new(vec![create_single_token(&code[end + 1..])])
}

#[test]
fn test_case_waits_for_fork_with_block_numbers() {
    let item = quote!(
        #[fork("test", block_numbers: [1, 2])]
        fn test_add(x: felt252) {}
    );

    let result = test_case(quote!((1)), item);
    assert_diagnostics(&result, &[]);
    insta::assert_snapshot!(format_output(&result));
}

#[test]
fn test_does_not_wait_for_fork_with_single_block() {
    let item = quote!(
        #[fork("test", block_number: 1)]
        fn empty_fn() {}
    );

    let result = test(TokenStream::empty(), item);
    assert_diagnostics(&result, &[]);

    assert!(
        result
            .token_stream
            .to_string()
            .contains("empty_fn__snforge_internal_test_generated")
    );
}
