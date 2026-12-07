use crate::Context;
use crate::trace::collect::Collector;
use crate::trace::components::{
    CallResultContainer, CallTypeContainer, CalldataContainer, CallerAddressContainer,
    ContractAddressContainer, ContractNameContainer, EntryPointTypeContainer, EventsContainer,
    GasContainer,
};
use crate::tree::TreeSerialize;
use cheatnet::trace_data::CallTrace;
use serde::Serialize;
use starknet_api::core::ContractAddress as ApiContractAddress;
use starknet_api::execution_resources::GasAmount as ApiGasAmount;
use starknet_types_core::felt::Felt;
use std::fmt;
use std::fmt::Display;

#[derive(Debug, Clone, Serialize)]
pub struct Trace {
    pub test_name: TestName,
    pub nested_calls: Vec<ContractTrace>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContractTrace {
    pub selector: Selector,
    pub trace_info: TraceInfo,
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceInfo {
    pub nested_calls: Vec<ContractTrace>,
    #[serde(skip_serializing_if = "ContractNameContainer::is_none")]
    pub contract_name: ContractNameContainer,
    #[serde(skip_serializing_if = "EntryPointTypeContainer::is_none")]
    pub entry_point_type: EntryPointTypeContainer,
    #[serde(skip_serializing_if = "CalldataContainer::is_none")]
    pub calldata: CalldataContainer,
    #[serde(skip_serializing_if = "ContractAddressContainer::is_none")]
    pub contract_address: ContractAddressContainer,
    #[serde(skip_serializing_if = "CallerAddressContainer::is_none")]
    pub caller_address: CallerAddressContainer,
    #[serde(skip_serializing_if = "CallTypeContainer::is_none")]
    pub call_type: CallTypeContainer,
    #[serde(skip_serializing_if = "CallResultContainer::is_none")]
    pub call_result: CallResultContainer,
    #[serde(skip_serializing_if = "EventsContainer::is_none")]
    pub events: EventsContainer,
    #[serde(skip_serializing_if = "GasContainer::is_none")]
    pub gas: GasContainer,
}

#[derive(Debug, Clone, Serialize)]
pub struct TransformedCallResult(pub String);

#[derive(Debug, Clone, Serialize)]
pub struct TransformedCalldata(pub String);

#[derive(Debug, Clone, Serialize)]
pub struct Selector(pub String);

#[derive(Debug, Clone, Serialize)]
pub struct TestName(pub String);

#[derive(Debug, Clone, Serialize)]
pub struct ContractName(pub String);

#[derive(Debug, Clone, Serialize)]
pub struct ContractAddress(pub ApiContractAddress);

#[derive(Debug, Clone, Serialize)]
pub struct CallerAddress(pub ApiContractAddress);

#[derive(Debug, Clone, Serialize)]
pub struct Gas(pub ApiGasAmount);

#[derive(Debug, Clone, Serialize)]
pub struct Events(pub Vec<Event>);

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Event {
    /// A successfully reverse-transformed event, pretty-formatted as a human-readable struct.
    Decoded(String),
    /// A fallback for legacy Cairo1 events, events without matching ABI entries, or non-standard raw events.
    Raw { keys: Vec<Felt>, data: Vec<Felt> },
}

impl Trace {
    /// Creates a new [`Trace`] from a given [`Context`] and a test name.
    #[must_use]
    pub fn new(call_trace: &CallTrace, context: &Context, test_name: String) -> Self {
        Collector::new(call_trace, context).collect_trace(test_name)
    }
}

impl Display for Trace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.tree_serialize())
    }
}
