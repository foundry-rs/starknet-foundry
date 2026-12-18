use starknet::ContractAddress;

#[starknet::interface]
pub trait IValue<TContractState> {
    fn get_value(self: @TContractState) -> felt252;
}

#[starknet::interface]
pub trait IProxy<TContractState> {
    fn get_value_from(self: @TContractState, address: ContractAddress) -> felt252;
}

#[starknet::contract]
pub mod ValueContract {
    #[storage]
    struct Storage {}

    #[abi(embed_v0)]
    impl ValueImpl of super::IValue<ContractState> {
        fn get_value(self: @ContractState) -> felt252 {
            1
        }
    }
}

#[starknet::contract]
pub mod ProxyContract {
    use starknet::ContractAddress;
    use super::{IValueDispatcher, IValueDispatcherTrait};

    #[storage]
    struct Storage {}

    #[abi(embed_v0)]
    impl ProxyImpl of super::IProxy<ContractState> {
        fn get_value_from(self: @ContractState, address: ContractAddress) -> felt252 {
            IValueDispatcher { contract_address: address }.get_value()
        }
    }
}
