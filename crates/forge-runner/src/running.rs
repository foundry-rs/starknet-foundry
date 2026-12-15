use crate::backtrace::{
    BacktraceSources, LazyContractBacktraceDataMapping, TestAnnotations, TestBacktraceContext,
    TestBacktraceOutcome, add_test_backtrace_footer, is_backtrace_enabled,
};
use crate::forge_config::{ForgeConfig, RuntimeConfig};
use crate::gas::calculate_used_gas;
use crate::package_tests::with_config_resolved::{ResolvedForkConfig, TestCaseWithResolvedConfig};
use crate::test_case_summary::{Single, TestCaseSummary};
use anyhow::{Result, bail};
use blockifier::execution::call_info::CallInfo;
use blockifier::execution::contract_class::TrackedResource;
use blockifier::execution::entry_point::EntryPointExecutionContext;
use blockifier::execution::entry_point_execution::{
    extract_extended_vm_resources, prepare_call_arguments, run_entry_point,
};
use blockifier::execution::errors::EntryPointExecutionError;
use blockifier::state::cached_state::CachedState;
use cairo_vm::Felt252;
use cairo_vm::types::program::Program;
use cairo_vm::vm::errors::cairo_run_errors::CairoRunError;
use cairo_vm::vm::errors::vm_errors::VirtualMachineError;
use cairo_vm::vm::runners::cairo_runner::CairoRunner;
use camino::{Utf8Path, Utf8PathBuf};
use cheatnet::constants as cheatnet_constants;
use cheatnet::forking::data::ForkData;
use cheatnet::forking::state::ForkStateReader;
use cheatnet::runtime_extensions::cheatable_starknet_runtime_extension::CheatableStarknetRuntimeExtension;
use cheatnet::runtime_extensions::forge_runtime_extension::{
    ForgeExtension, ForgeRuntime, add_resources_to_top_call, compute_and_store_execution_summary,
    get_all_used_resources, update_top_call_l1_resources, update_top_call_resources,
    update_top_call_vm_trace,
};
use cheatnet::runtime_extensions::outer_call_runtime_extension::OuterCallExtension;
use cheatnet::runtime_extensions::outer_call_runtime_extension::rpc::UsedResources;
use cheatnet::state::{BlockInfoReader, CheatnetState, EncounteredErrors, ExtendedStateReader};
use cheatnet::trace_data::CallTrace;
use execution::finalize_execution;
use hints::hints_by_representation;
use rand::prelude::StdRng;
use runtime::starknet::context::{build_context, set_max_steps};
use runtime::{ExtendedRuntime, StarknetRuntime};
use scarb_oracle_hint_service::OracleHintService;
use shared::vm::VirtualMachineExt;
use starknet_api::execution_resources::GasVector;
use std::cell::RefCell;
use std::default::Default;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::Sender;
use tokio::task::JoinHandle;
use universal_sierra_compiler_api::representation::RawCasmProgram;

use cairo_debugger::CairoDebugger;

pub mod config_run;
mod execution;
mod hints;
mod setup;
mod syscall_handler;
pub mod target;

use crate::debugging::{build_contracts_data_store, build_debugging_trace};
pub use hints::hints_to_params;
use setup::VmExecutionContext;
pub use syscall_handler::has_segment_arena;
pub use syscall_handler::syscall_handler_offset;

#[must_use]
#[tracing::instrument(skip_all, level = "debug")]
pub fn run_test(
    case: Arc<TestCaseWithResolvedConfig>,
    casm_program: Arc<RawCasmProgram>,
    forge_config: Arc<ForgeConfig>,
    versioned_program_path: Arc<Utf8PathBuf>,
    test_annotations: TestAnnotations,
    contract_backtrace_mapping: Arc<LazyContractBacktraceDataMapping>,
    send: Sender<()>,
) -> JoinHandle<TestCaseSummary<Single>> {
    tokio::task::spawn_blocking(move || {
        // Due to the inability of spawn_blocking to be abruptly cancelled,
        // a channel is used to receive information indicating
        // that the execution of the task is no longer necessary.
        if send.is_closed() {
            return TestCaseSummary::Interrupted {};
        }

        let run_result = case.try_into_program(&casm_program).and_then(|program| {
            run_test_case(
                &case,
                &program,
                &casm_program,
                &RuntimeConfig::from(&forge_config.test_runner_config),
                None,
                &versioned_program_path,
            )
        });

        if send.is_closed() {
            return TestCaseSummary::Interrupted {};
        }

        extract_test_case_summary(
            run_result,
            &case,
            &forge_config,
            &versioned_program_path,
            &test_annotations,
            &contract_backtrace_mapping,
        )
    })
}

#[tracing::instrument(skip_all, level = "debug")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_fuzz_test(
    case: Arc<TestCaseWithResolvedConfig>,
    program: Program,
    casm_program: Arc<RawCasmProgram>,
    forge_config: Arc<ForgeConfig>,
    versioned_program_path: Arc<Utf8PathBuf>,
    test_annotations: TestAnnotations,
    contract_backtrace_mapping: Arc<LazyContractBacktraceDataMapping>,
    send: Sender<()>,
    fuzzing_send: Sender<()>,
    rng: Arc<Mutex<StdRng>>,
) -> JoinHandle<TestCaseSummary<Single>> {
    tokio::task::spawn_blocking(move || {
        // Due to the inability of spawn_blocking to be abruptly cancelled,
        // a channel is used to receive information indicating
        // that the execution of the task is no longer necessary.
        if send.is_closed() | fuzzing_send.is_closed() {
            return TestCaseSummary::Interrupted {};
        }
        let run_result = run_test_case(
            &case,
            &program,
            &casm_program,
            &RuntimeConfig::from(&forge_config.test_runner_config),
            Some(rng),
            &versioned_program_path,
        );

        // TODO: code below is added to fix snforge tests
        // remove it after improve exit-first tests
        // issue #1043
        if send.is_closed() {
            return TestCaseSummary::Interrupted {};
        }

        extract_test_case_summary(
            run_result,
            &case,
            &forge_config,
            &versioned_program_path,
            &test_annotations,
            &contract_backtrace_mapping,
        )
    })
}

pub enum RunStatus {
    Success(Vec<Felt252>),
    Panic(Vec<Felt252>),
}

pub struct RunCompleted {
    pub(crate) status: RunStatus,
    pub(crate) call_trace: Rc<RefCell<CallTrace>>,
    pub(crate) gas_used: GasVector,
    pub(crate) used_resources: UsedResources,
    pub(crate) encountered_errors: EncounteredErrors,
    pub(crate) fuzzer_args: Vec<String>,
    pub(crate) fork_data: Option<ForkData>,
    pub(crate) test_backtrace: TestBacktraceOutcome,
}

pub struct RunError {
    pub(crate) error: Box<CairoRunError>,
    pub(crate) call_trace: Rc<RefCell<CallTrace>>,
    pub(crate) encountered_errors: EncounteredErrors,
    pub(crate) fuzzer_args: Vec<String>,
    pub(crate) fork_data: Option<ForkData>,
    pub(crate) test_backtrace: TestBacktraceOutcome,
}

pub enum RunResult {
    Completed(Box<RunCompleted>),
    Error(Box<RunError>),
}

#[expect(clippy::too_many_lines)]
#[tracing::instrument(skip_all, level = "debug")]
pub fn run_test_case(
    case: &TestCaseWithResolvedConfig,
    program: &Program,
    casm_program: &RawCasmProgram,
    runtime_config: &RuntimeConfig,
    fuzzer_rng: Option<Arc<Mutex<StdRng>>>,
    versioned_program_path: &Utf8Path,
) -> Result<RunResult> {
    let (call, entry_point) =
        setup::build_test_call_and_entry_point(&case.test_details, casm_program, program);

    let debugger = runtime_config
        .launch_debugger
        .then(|| CairoDebugger::connect_and_initialize(versioned_program_path.as_std_path()))
        .transpose()?;

    let mut state_reader = ExtendedStateReader {
        dict_state_reader: cheatnet_constants::build_testing_state(),
        fork_state_reader: get_fork_state_reader(
            runtime_config.cache_dir,
            case.config.fork_config.as_ref(),
        )?,
    };

    if !case.config.disable_predeployed_contracts {
        state_reader.predeploy_contracts();
    }

    let block_info = state_reader.get_block_info()?;
    let chain_id = state_reader.get_chain_id()?;
    let tracked_resource = TrackedResource::from(runtime_config.tracked_resource);
    let mut context = build_context(&block_info, chain_id, &tracked_resource);

    if let Some(max_n_steps) = runtime_config.max_n_steps {
        set_max_steps(&mut context, max_n_steps);
    }
    let mut cached_state = CachedState::new(state_reader);

    let hints = hints_by_representation(&casm_program.assembled_cairo_program);
    let VmExecutionContext {
        mut runner,
        syscall_handler,
        initial_syscall_ptr,
        program_extra_data_length,
    } = setup::initialize_execution_context(
        call.clone(),
        &hints,
        program,
        &mut cached_state,
        &mut context,
    )?;

    if let Some(debugger) = debugger {
        runner.set_vm_hooks(Box::new(debugger));
    }

    let mut cheatnet_state = CheatnetState {
        block_info,
        ..Default::default()
    };
    cheatnet_state.trace_data.is_vm_trace_needed = runtime_config.is_vm_trace_needed;

    let cheatable_runtime = ExtendedRuntime {
        extension: CheatableStarknetRuntimeExtension {
            cheatnet_state: &mut cheatnet_state,
        },
        extended_runtime: StarknetRuntime {
            hint_handler: syscall_handler,
            panic_traceback: None,
        },
    };

    let outer_call_runtime = ExtendedRuntime {
        extension: OuterCallExtension {
            lifetime: &PhantomData,
        },
        extended_runtime: cheatable_runtime,
    };
    let forge_extension = ForgeExtension {
        environment_variables: runtime_config.environment_variables,
        contracts_data: runtime_config.contracts_data,
        fuzzer_rng,
        oracle_hint_service: OracleHintService::new(Some(versioned_program_path.as_std_path())),
    };

    let mut forge_runtime = ExtendedRuntime {
        extension: forge_extension,
        extended_runtime: outer_call_runtime,
    };

    let raw_function_initial_budget = setup::raw_function_initial_budget(
        &case.test_details,
        casm_program,
        &forge_runtime
            .extended_runtime
            .extended_runtime
            .extended_runtime
            .hint_handler
            .base
            .context
            .gas_costs()
            .builtins,
    )?;
    let args = prepare_call_arguments(
        &forge_runtime
            .extended_runtime
            .extended_runtime
            .extended_runtime
            .hint_handler
            .base
            .call
            .clone(),
        &mut runner,
        initial_syscall_ptr,
        &mut forge_runtime
            .extended_runtime
            .extended_runtime
            .extended_runtime
            .hint_handler
            .read_only_segments,
        &entry_point,
        raw_function_initial_budget,
    )?;

    let n_total_args = args.len();

    // Execute.
    let bytecode_length = program.data_len();
    let program_segment_size = bytecode_length + program_extra_data_length;
    let result: Result<CallInfo, CairoRunError> = match run_entry_point(
        &mut runner,
        &mut forge_runtime,
        entry_point,
        args,
        program_segment_size,
    ) {
        Ok(()) => {
            let call_info = finalize_execution(
                &mut runner,
                &mut forge_runtime
                    .extended_runtime
                    .extended_runtime
                    .extended_runtime
                    .hint_handler,
                n_total_args,
                program_extra_data_length,
                tracked_resource,
            )?;

            // TODO(#3744): Confirm if this is needed for the profiler
            let vm_resources_without_inner_calls = extract_extended_vm_resources(
                &runner,
                &forge_runtime
                    .extended_runtime
                    .extended_runtime
                    .extended_runtime
                    .hint_handler,
            )?;

            add_resources_to_top_call(
                &mut forge_runtime,
                &vm_resources_without_inner_calls,
                &tracked_resource,
            );

            update_top_call_vm_trace(&mut forge_runtime, &mut runner);

            Ok(call_info)
        }
        Err(error) => Err(match error {
            EntryPointExecutionError::CairoRunError(err_box) => match *err_box {
                CairoRunError::VmException(err) => CairoRunError::VirtualMachine(err.inner_exc),
                other => other,
            },
            err => bail!(err),
        }),
    };

    let encountered_errors = forge_runtime
        .extended_runtime
        .extended_runtime
        .extension
        .cheatnet_state
        .encountered_errors
        .clone();

    let test_backtrace = capture_test_backtrace(&result, &forge_runtime, &runner, casm_program);

    let call_trace_ref = get_call_trace_ref(&mut forge_runtime);

    update_top_call_resources(&mut forge_runtime, tracked_resource);
    update_top_call_l1_resources(&mut forge_runtime);
    compute_and_store_execution_summary(&call_trace_ref);

    let fuzzer_args = forge_runtime
        .extended_runtime
        .extended_runtime
        .extension
        .cheatnet_state
        .fuzzer_args
        .clone();

    let transaction_context = get_context(&forge_runtime).tx_context.clone();

    let fork_data = cached_state
        .state
        .fork_state_reader
        .as_ref()
        .map(|fork_state_reader| ForkData::new(&fork_state_reader.compiled_contract_class_map()));

    Ok(match result {
        Ok(result) => {
            let used_resources =
                get_all_used_resources(&result, &call_trace_ref, &transaction_context);
            let gas_used =
                calculate_used_gas(&transaction_context, &mut cached_state, &used_resources)?;

            RunResult::Completed(Box::new(RunCompleted {
                status: if result.execution.failed {
                    RunStatus::Panic(result.execution.retdata.0)
                } else {
                    RunStatus::Success(result.execution.retdata.0)
                },
                call_trace: call_trace_ref,
                gas_used,
                used_resources,
                encountered_errors,
                fuzzer_args,
                fork_data,
                test_backtrace,
            }))
        }
        Err(error) => RunResult::Error(Box::new(RunError {
            error: Box::new(error),
            call_trace: call_trace_ref,
            encountered_errors,
            fuzzer_args,
            fork_data,
            test_backtrace,
        })),
    })
}

/// Capture PCs for a panic that originates in the test body itself.
/// Captures backtrace only if **test panics** and **backtrace is enabled**.
/// Mirrors the contract-level logic in `cairo1_execution.rs` (`execute_entry_point_call_cairo1`) and `entry_point.rs` (`extract_trace_and_register_errors`).
/// Note: the test target is not a deployed contract, so instead of `register_error` PCs are returned in a `TestBacktraceContext`.
#[must_use]
fn capture_test_backtrace(
    result: &Result<CallInfo, CairoRunError>,
    forge_runtime: &ForgeRuntime,
    runner: &CairoRunner,
    casm_program: &RawCasmProgram,
) -> TestBacktraceOutcome {
    let panicked = match result {
        Ok(call_info) => call_info.execution.failed,
        Err(_) => true,
    };
    if !panicked {
        return TestBacktraceOutcome::Success;
    }

    let context = is_backtrace_enabled().then(|| {
        let casm_start_offsets = casm_program
            .debug_info
            .iter()
            .map(|(offset, _)| *offset)
            .collect();
        let pcs = match result {
            Ok(_) => forge_runtime
                .extended_runtime
                .extended_runtime
                .extended_runtime
                .panic_traceback
                .clone()
                .unwrap_or_else(|| runner.vm.get_reversed_pc_traceback()),
            Err(_) => runner.vm.get_reversed_pc_traceback(),
        };

        TestBacktraceContext {
            pcs,
            casm_start_offsets,
        }
    });

    TestBacktraceOutcome::Panic(context)
}

fn extract_test_case_summary(
    run_result: Result<RunResult>,
    case: &TestCaseWithResolvedConfig,
    forge_config: &ForgeConfig,
    versioned_program_path: &Utf8Path,
    test_annotations: &TestAnnotations,
    contract_backtrace_mapping: &LazyContractBacktraceDataMapping,
) -> TestCaseSummary<Single> {
    let contracts_data = &forge_config.test_runner_config.contracts_data;
    let trace_args = &forge_config.output_config.trace_args;
    let backtrace_sources = BacktraceSources {
        test_annotations,
        contract_backtrace_mapping,
    };
    match run_result {
        Ok(run_result) => match run_result {
            RunResult::Completed(run_completed) => TestCaseSummary::from_run_completed(
                *run_completed,
                case,
                contracts_data,
                versioned_program_path,
                &backtrace_sources,
                trace_args,
                forge_config.output_config.gas_report,
            ),
            RunResult::Error(run_error) => {
                let mut message = format!(
                    "\n    {}\n",
                    run_error
                        .error
                        .to_string()
                        .replace(" Custom Hint Error: ", "\n    ")
                );
                if let CairoRunError::VirtualMachine(VirtualMachineError::UnfinishedExecution) =
                    *run_error.error
                {
                    message.push_str(
                        "\n    Suggestion: Consider using the flag `--max-n-steps` to increase allowed limit of steps",
                    );
                }
                TestCaseSummary::Failed {
                    name: case.name.clone(),
                    block_number: case.block_number,
                    msg: Some(message).map(|msg| {
                        add_test_backtrace_footer(
                            msg,
                            contracts_data,
                            &run_error.encountered_errors,
                            &run_error.test_backtrace,
                            &case.name,
                            &backtrace_sources,
                        )
                    }),
                    fuzzer_args: run_error.fuzzer_args,
                    test_statistics: (),
                    debugging_trace: trace_args.to_components().map(|components| {
                        build_debugging_trace(
                            &run_error.call_trace.borrow(),
                            components,
                            case.name.clone(),
                            build_contracts_data_store(
                                contracts_data,
                                run_error.fork_data.as_ref(),
                                case.config.disable_predeployed_contracts,
                            ),
                        )
                    }),
                }
            }
        },
        // `ForkStateReader.get_block_info`, `get_fork_state_reader, `calculate_used_gas` may return an error
        // `available_gas` may be specified with Scarb ~2.4
        Err(error) => TestCaseSummary::Failed {
            name: case.name.clone(),
            block_number: case.block_number,
            msg: Some(error.to_string()),
            fuzzer_args: Vec::default(),
            test_statistics: (),
            debugging_trace: None,
        },
    }
}

fn get_fork_state_reader(
    cache_dir: &Utf8Path,
    fork_config: Option<&ResolvedForkConfig>,
) -> Result<Option<ForkStateReader>> {
    fork_config
        .map(|ResolvedForkConfig { url, block_number }| {
            ForkStateReader::new(url.clone(), *block_number, cache_dir)
        })
        .transpose()
}

fn get_context<'a>(runtime: &'a ForgeRuntime) -> &'a EntryPointExecutionContext {
    runtime
        .extended_runtime
        .extended_runtime
        .extended_runtime
        .hint_handler
        .base
        .context
}

fn get_call_trace_ref(runtime: &mut ForgeRuntime) -> Rc<RefCell<CallTrace>> {
    runtime
        .extended_runtime
        .extended_runtime
        .extension
        .cheatnet_state
        .trace_data
        .current_call_stack
        .top()
}
