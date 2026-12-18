use crate::utils::{assert_diagnostics, empty_function, format_output};
use cairo_lang_macro::{Diagnostic, quote};
use indoc::formatdoc;
use snforge_scarb_plugin::attributes::fork::fork;

#[test]
fn fails_without_block() {
    let args = quote!((url: "invalid url"));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[
           Diagnostic::error(formatdoc!(
                "
                    All options failed
                    - variant: exactly one of <block_hash> | <block_number> | <block_tag> should be specified, got 0
                    - variant: #[fork] expected arguments: 1, got: 0
                    - variant: #[fork] can be used with unnamed arguments only
                    Resolve at least one of them
                "
            ))
        ],
    );
}

#[test]
fn fails_without_url() {
    let args = quote!((block_number: 23));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error(formatdoc!(
            "
                All options failed
                - variant: <url> argument is missing
                - variant: #[fork] expected arguments: 1, got: 0
                - variant: #[fork] can be used with unnamed arguments only
                Resolve at least one of them
            "
        ))],
    );
}

#[test]
fn fails_without_args() {
    let args = quote!(());

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::warn("#[fork] used with empty argument list. Either remove () or specify some arguments"),
            Diagnostic::error(formatdoc!(
            "
                All options failed
                - variant: exactly one of <block_hash> | <block_number> | <block_tag> should be specified, got 0
                - variant: #[fork] expected arguments: 1, got: 0
                - variant: #[fork] expected arguments: 1, got: 0
                Resolve at least one of them
            "
        ))],
    );
}

#[test]
fn fails_with_invalid_url() {
    let args = quote!((url: "invalid url", block_number: 23));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error(formatdoc!(
            "
                All options failed
                - variant: #[fork] <url> is not a valid url
                - variant: #[fork] expected arguments: 1, got: 0
                - variant: #[fork] can be used with unnamed arguments only
                Resolve at least one of them
            "
        ))],
    );
}

#[test]
fn accepts_string() {
    let args = quote!(("test"));

    let result = fork(args, empty_function());

    assert_diagnostics(&result, &[]);

    insta::assert_snapshot!(format_output(&result));
}

#[test]
fn fails_with_unexpected_args() {
    let args = quote!((url: "http://example.com", block_number: 23, tomato: 123, hello: "world"));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error(formatdoc!(
            "
                All options failed
                - variant: #[fork] unexpected argument(s): <hello>, <tomato>
                - variant: #[fork] expected arguments: 1, got: 0
                - variant: #[fork] can be used with unnamed arguments only
                Resolve at least one of them
            "
        ))],
    );
}

#[test]
fn accepts_inline_config() {
    let args = quote!((url: "http://example.com", block_number: 23));

    let result = fork(args, empty_function());

    assert_diagnostics(&result, &[]);

    insta::assert_snapshot!(format_output(&result));
}

#[test]
fn overriding_config_name_first() {
    let args = quote!(("MAINNET", block_number: 23));

    let result = fork(args, empty_function());

    assert_diagnostics(&result, &[]);

    insta::assert_snapshot!(format_output(&result));
}

#[test]
fn overriding_config_name_second() {
    let args = quote!((block_number: 23, "MAINNET"));

    let result = fork(args, empty_function());

    assert_diagnostics(&result, &[]);

    insta::assert_snapshot!(format_output(&result));
}

#[test]
fn is_used_once() {
    let item = quote!(
        #[fork]
        fn empty_fn() {}
    );
    let args = quote!(("name"));

    let result = fork(args, item);

    assert_diagnostics(
        &result,
        &[Diagnostic::error("#[fork] can only be used once per item")],
    );
}

#[test]
fn accepts_block_numbers_with_config_name() {
    let args = quote!(("test", block_numbers: [123, 0x1c8]));

    let result = fork(args, empty_function());

    assert_diagnostics(&result, &[]);

    insta::assert_snapshot!(format_output(&result));
}

#[test]
fn accepts_block_numbers_with_inline_config() {
    let item = quote!(
        #[should_panic]
        fn empty_fn() {
            let x = 1;
        }
    );
    let args = quote!((url: "http://example.com", block_numbers: [1, 2, 3]));

    let result = fork(args, item);

    assert_diagnostics(&result, &[]);

    insta::assert_snapshot!(format_output(&result));
}

#[test]
fn block_numbers_with_single_block_id() {
    let args = quote!(("test", block_numbers: [1, 2], block_number: 3));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error(
            "#[fork] unexpected argument(s): <block_number>",
        )],
    );
}

#[test]
fn block_numbers_without_url() {
    let args = quote!((block_numbers: [1, 2]));

    let result = fork(args, empty_function());

    assert_diagnostics(&result, &[Diagnostic::error("<url> argument is missing")]);
}

#[test]
fn block_numbers_with_invalid_url() {
    let args = quote!((url: "invalid url", block_numbers: [1, 2]));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error("#[fork] <url> is not a valid url")],
    );
}

#[test]
fn block_numbers_not_a_list() {
    let args = quote!(("test", block_numbers: 1));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error(
            "#[fork] <block_numbers> should be a list of number literals, e.g. [123, 456]",
        )],
    );
}

#[test]
fn block_numbers_empty() {
    let args = quote!(("test", block_numbers: []));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error(
            "#[fork] <block_numbers> must contain at least one block number",
        )],
    );
}

#[test]
fn block_numbers_not_numbers() {
    let args = quote!(("test", block_numbers: [1, latest]));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error(
            "#[fork] <block_numbers> should be number literal",
        )],
    );
}

#[test]
fn block_numbers_duplicated() {
    let args = quote!(("test", block_numbers: [16, 0x10]));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error(
            "#[fork] <block_numbers> contains duplicated block number: 16",
        )],
    );
}

#[test]
fn block_numbers_too_large() {
    let args = quote!(("test", block_numbers: [0x10000000000000000]));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error(
            "#[fork] <block_numbers> contains invalid block number: 18446744073709551616, expected a value between 0 and 18446744073709551615",
        )],
    );
}

#[test]
fn block_numbers_is_used_once() {
    let item = quote!(
        #[fork("other")]
        fn empty_fn() {}
    );
    let args = quote!(("name", block_numbers: [1, 2]));

    let result = fork(args, item);

    assert_diagnostics(
        &result,
        &[Diagnostic::error("#[fork] can only be used once per item")],
    );
}

#[test]
fn block_numbers_with_shorthand_arg() {
    let args = quote!(("MAINNET", :block_number, block_numbers: [42, 43]));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error(
            "#[fork] shorthand arguments are not supported, found: <block_number>",
        )],
    );
}

#[test]
fn overridden_with_shorthand_arg() {
    let args = quote!(("MAINNET", :block_hash, block_number: 42));

    let result = fork(args, empty_function());

    assert_diagnostics(
        &result,
        &[Diagnostic::error(formatdoc!(
            r#"
                All options failed
                - variant: #[fork] can be used with named arguments only [possible values: url, block_hash, block_number, block_tag]. invalid arguments found: "MAINNET", block_hash
                - variant: #[fork] shorthand arguments are not supported, found: <block_hash>
                - variant: #[fork] can be used with unnamed arguments only
                Resolve at least one of them
            "#
        ))],
    );
}
