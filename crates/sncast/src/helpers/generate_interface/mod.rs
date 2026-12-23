mod declaration;
mod helpers;
mod module;

use std::io::Write;

use anyhow::{Context, Result};
use starknet_rust::core::types::contract::AbiEntry;

use helpers::get_project_name;
use module::Module;

pub fn render_interface(writer: &mut impl Write, abi: &[AbiEntry]) -> Result<()> {
    let project_name = get_project_name(abi).context("cannot infer project name")?;
    Module::new(abi, project_name).render(writer, 0)
}

#[cfg(test)]
mod tests {
    use core::panic;

    use super::*;
    use indoc::{indoc, panicdoc};

    #[track_caller]
    fn assert_output(real: &str, expected: &str) {
        if real.trim() == expected.trim() {
            return;
        }

        panicdoc! {"
            Mismatched output

            Expected:
            ===
            {}
            ===

            Got:
            ===
            {}
            ===
        ", expected.trim(), real.trim()};
    }

    #[test]
    fn generates_interface() {
        let abi_src = r#"[{"type":"impl","name":"PointImpl","interface_name":"generate_interface::IPoint"},{"type":"struct","name":"generate_interface::Point","members":[{"name":"x","type":"core::integer::u32"},{"name":"y","type":"core::integer::u32"}]},{"type":"interface","name":"generate_interface::IPoint","items":[{"type":"function","name":"origin","inputs":[],"outputs":[{"type":"generate_interface::Point"}],"state_mutability":"view"}]},{"type":"event","name":"generate_interface::PointContract::Event","kind":"enum","variants":[]}]"#;
        let abi: Vec<AbiEntry> = serde_json::from_str(abi_src).unwrap();

        let mut result = Vec::new();

        render_interface(&mut result, &abi).unwrap();

        assert_output(
            &String::from_utf8(result).unwrap(),
            indoc! {"
                #[derive(Drop, Serde)]
                pub struct Point {
                    pub x: u32,
                    pub y: u32,
                }

                #[starknet::interface]
                pub trait IPoint<T> {
                    fn origin(self: @T) -> Point;
                }
            "},
        );
    }

    #[test]
    fn handles_submodules() {
        let abi_src = r#"[{"type":"impl","name":"PointImpl","interface_name":"generate_interface::IPoint"},{"type":"struct","name":"generate_interface::geometry::Point","members":[{"name":"x","type":"core::integer::u32"},{"name":"y","type":"core::integer::u32"}]},{"type":"enum","name":"generate_interface::lookup::PointLookup","variants":[{"name":"Found","type":"generate_interface::geometry::Point"},{"name":"Missing","type":"()"}]},{"type":"interface","name":"generate_interface::IPoint","items":[{"type":"function","name":"origin","inputs":[],"outputs":[{"type":"generate_interface::geometry::Point"}],"state_mutability":"view"},{"type":"function","name":"lookup","inputs":[{"name":"point","type":"generate_interface::geometry::Point"}],"outputs":[{"type":"generate_interface::lookup::PointLookup"}],"state_mutability":"view"}]},{"type":"event","name":"generate_interface::PointContract::Event","kind":"enum","variants":[]}]"#;
        let abi: Vec<AbiEntry> = serde_json::from_str(abi_src).unwrap();

        let mut result = Vec::new();

        render_interface(&mut result, &abi).unwrap();

        assert_output(
            &String::from_utf8(result).unwrap(),
            indoc! {"
            #[starknet::interface]
            pub trait IPoint<T> {
                fn origin(self: @T) -> geometry::Point;
                fn lookup(self: @T, point: geometry::Point) -> lookup::PointLookup;
            }

            pub mod geometry {
                #[derive(Drop, Serde)]
                pub struct Point {
                    pub x: u32,
                    pub y: u32,
                }
            }

            pub mod lookup {
                #[derive(Drop, Serde)]
                pub enum PointLookup {
                    Found: generate_interface::geometry::Point,
                    Missing,
                }
            }
            "},
        );
    }

    #[test]
    fn handles_external_dependencies() {
        let abi_src = r#"[{"type":"impl","name":"PointImpl","interface_name":"generate_interface::IPoint"},{"type":"struct","name":"openzeppelin_interfaces::token::erc20::IERC20Dispatcher","members":[{"name":"contract_address","type":"core::starknet::contract_address::ContractAddress"}]},{"type":"struct","name":"core::integer::u256","members":[{"name":"low","type":"core::integer::u128"},{"name":"high","type":"core::integer::u128"}]},{"type":"interface","name":"generate_interface::IPoint","items":[{"type":"function","name":"token_balance","inputs":[{"name":"token","type":"openzeppelin_interfaces::token::erc20::IERC20Dispatcher"},{"name":"account","type":"core::starknet::contract_address::ContractAddress"}],"outputs":[{"type":"core::integer::u256"}],"state_mutability":"view"}]},{"type":"event","name":"generate_interface::PointContract::Event","kind":"enum","variants":[]}]"#;
        let abi: Vec<AbiEntry> = serde_json::from_str(abi_src).unwrap();

        let mut result = Vec::new();

        render_interface(&mut result, &abi).unwrap();

        assert_output(
            &String::from_utf8(result).unwrap(),
            indoc! {"
            #[starknet::interface]
            pub trait IPoint<T> {
                fn token_balance(self: @T, token: openzeppelin_interfaces::token::erc20::IERC20Dispatcher, account: starknet::ContractAddress) -> u256;
            }
            "},
        );
    }

    #[test]
    fn handles_generics() {
        let abi_src = r#"[{"type":"impl","name":"TokenQueriesImpl","interface_name":"generate_interface::ITokenQueries"},{"type":"struct","name":"core::integer::u256","members":[{"name":"low","type":"core::integer::u128"},{"name":"high","type":"core::integer::u128"}]},{"type":"enum","name":"generate_interface::TokenQueryResult::<core::integer::u256>","variants":[{"name":"Value","type":"core::integer::u256"},{"name":"MissingToken","type":"()"}]},{"type":"struct","name":"generate_interface::TokenQueryResponse::<core::starknet::contract_address::ContractAddress, core::integer::u256>","members":[{"name":"token","type":"core::starknet::contract_address::ContractAddress"},{"name":"result","type":"generate_interface::TokenQueryResult::<core::integer::u256>"}]},{"type":"enum","name":"generate_interface::TokenQueryResult::<core::integer::u8>","variants":[{"name":"Value","type":"core::integer::u8"},{"name":"MissingToken","type":"()"}]},{"type":"struct","name":"generate_interface::TokenQueryResponse::<core::starknet::contract_address::ContractAddress, core::integer::u8>","members":[{"name":"token","type":"core::starknet::contract_address::ContractAddress"},{"name":"result","type":"generate_interface::TokenQueryResult::<core::integer::u8>"}]},{"type":"interface","name":"generate_interface::ITokenQueries","items":[{"type":"function","name":"query_balance","inputs":[],"outputs":[{"type":"generate_interface::TokenQueryResponse::<core::starknet::contract_address::ContractAddress, core::integer::u256>"}],"state_mutability":"view"},{"type":"function","name":"query_decimals","inputs":[],"outputs":[{"type":"generate_interface::TokenQueryResponse::<core::starknet::contract_address::ContractAddress, core::integer::u8>"}],"state_mutability":"view"}]},{"type":"event","name":"generate_interface::TokenQueries::Event","kind":"enum","variants":[]}]"#;
        let abi: Vec<AbiEntry> = serde_json::from_str(abi_src).unwrap();

        let mut result = Vec::new();

        render_interface(&mut result, &abi).unwrap();

        assert_output(
            &String::from_utf8(result).unwrap(),
            indoc! {"
            #[derive(Drop, Serde)]
            pub enum TokenQueryResult<T> {
                Value: T,
                MissingToken,
            }

            #[derive(Drop, Serde)]
            pub struct TokenQueryResponse<T, U> {
                pub token: T,
                pub result: TokenQueryResult<U>,
            }

            #[starknet::interface]
            pub trait ITokenQueries<T> {
                fn query_balance(self: @T) -> TokenQueryResponse<starknet::ContractAddress, u256>;
                fn query_decimals(self: @T) -> TokenQueryResponse<starknet::ContractAddress, u8>;
            }
            "},
        );
    }

    #[test]
    #[ignore = "Known issue"]
    fn generic_aliasing() {
        let abi_src = r#"[{"type":"impl","name":"TokenQueriesImpl","interface_name":"generate_interface::ITokenQueries"},{"type":"struct","name":"core::integer::u256","members":[{"name":"low","type":"core::integer::u128"},{"name":"high","type":"core::integer::u128"}]},{"type":"enum","name":"generate_interface::TokenQueryResult::<core::integer::u256>","variants":[{"name":"Value","type":"core::integer::u256"},{"name":"MissingToken","type":"()"}]},{"type":"struct","name":"generate_interface::TokenQueryResponse::<core::integer::u256, core::integer::u256>","members":[{"name":"token","type":"core::integer::u256"},{"name":"result","type":"generate_interface::TokenQueryResult::<core::integer::u256>"}]},{"type":"enum","name":"generate_interface::TokenQueryResult::<core::integer::u8>","variants":[{"name":"Value","type":"core::integer::u8"},{"name":"MissingToken","type":"()"}]},{"type":"struct","name":"generate_interface::TokenQueryResponse::<core::starknet::contract_address::ContractAddress, core::integer::u8>","members":[{"name":"token","type":"core::starknet::contract_address::ContractAddress"},{"name":"result","type":"generate_interface::TokenQueryResult::<core::integer::u8>"}]},{"type":"interface","name":"generate_interface::ITokenQueries","items":[{"type":"function","name":"query_balance","inputs":[],"outputs":[{"type":"generate_interface::TokenQueryResponse::<core::integer::u256, core::integer::u256>"}],"state_mutability":"view"},{"type":"function","name":"query_decimals","inputs":[],"outputs":[{"type":"generate_interface::TokenQueryResponse::<core::starknet::contract_address::ContractAddress, core::integer::u8>"}],"state_mutability":"view"}]},{"type":"event","name":"generate_interface::TokenQueries::Event","kind":"enum","variants":[]}]"#;
        let abi: Vec<AbiEntry> = serde_json::from_str(abi_src).unwrap();

        let mut result = Vec::new();

        render_interface(&mut result, &abi).unwrap();

        assert_output(
            &String::from_utf8(result).unwrap(),
            indoc! {"
            #[derive(Drop, Serde)]
            pub enum TokenQueryResult<T> {
                Value: T,
                MissingToken,
            }

            #[derive(Drop, Serde)]
            pub struct TokenQueryResponse<T, U> {
                pub token: T,
                pub result: TokenQueryResult<U>,
            }

            #[starknet::interface]
            pub trait ITokenQueries<T> {
                fn query_balance(self: @T) -> TokenQueryResponse<u256, u256>;
                fn query_decimals(self: @T) -> TokenQueryResponse<starknet::ContractAddress, u8>;
            }
            "},
        );
    }

    #[test]
    #[ignore = "Known issue"]
    fn const_generic() {
        let abi_src = r#"[{"type":"impl","name":"ExamplesImpl","interface_name":"generate_interface::IExamples"},{"type":"struct","name":"generate_interface::Sample::<core::integer::u8, core::integer::u8, 2>","members":[{"name":"values","type":"[core::integer::u8; 2]"},{"name":"extra","type":"core::integer::u8"}]},{"type":"enum","name":"core::bool","variants":[{"name":"False","type":"()"},{"name":"True","type":"()"}]},{"type":"struct","name":"generate_interface::Sample::<core::integer::u8, core::bool, 3>","members":[{"name":"values","type":"[core::integer::u8; 3]"},{"name":"extra","type":"core::bool"}]},{"type":"interface","name":"generate_interface::IExamples","items":[{"type":"function","name":"same_types","inputs":[],"outputs":[{"type":"generate_interface::Sample::<core::integer::u8, core::integer::u8, 2>"}],"state_mutability":"view"},{"type":"function","name":"different_types","inputs":[],"outputs":[{"type":"generate_interface::Sample::<core::integer::u8, core::bool, 3>"}],"state_mutability":"view"}]},{"type":"event","name":"generate_interface::Examples::Event","kind":"enum","variants":[]}]"#;
        let abi: Vec<AbiEntry> = serde_json::from_str(abi_src).unwrap();

        let mut result = Vec::new();

        render_interface(&mut result, &abi).unwrap();

        assert_output(
            &String::from_utf8(result).unwrap(),
            indoc! {"
            #[derive(Drop, Serde)]
            pub struct Sample<T, U, const V: usize> {
                pub values: [T; V],
                pub extra: U,
            }

            #[starknet::interface]
            pub trait IExamples<T> {
                fn same_types(self: @T) -> Sample<u8, u8, 2>;
                fn different_types(self: @T) -> Sample<u8, bool, 3>;
            }
            "},
        );
    }
}
