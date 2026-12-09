use mock_call::{IProxyDispatcher, IProxyDispatcherTrait, IValueDispatcher, IValueDispatcherTrait};
use snforge_std::{ContractClassTrait, DeclareResultTrait, declare, start_mock_call};
use starknet::{ContractAddress, SyscallResultTrait};

fn deploy(name: ByteArray) -> ContractAddress {
    let (contract_address, _) = declare(name)
        .unwrap()
        .contract_class()
        .deploy(@array![])
        .unwrap_syscall();
    contract_address
}

#[test]
fn test_mock_call_direct_and_nested() {
    let value_address = deploy("ValueContract");
    let proxy_address = deploy("ProxyContract");

    start_mock_call(value_address, selector!("get_value"), 42);

    // Mocked call made directly from the test.
    let value = IValueDispatcher { contract_address: value_address }.get_value();
    assert(value == 42, 'wrong value');

    // Mocked call made from inside another contract.
    let value = IProxyDispatcher { contract_address: proxy_address }.get_value_from(value_address);
    assert(value == 42, 'wrong value');
}
