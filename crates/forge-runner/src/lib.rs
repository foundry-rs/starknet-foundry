use crate::backtrace::{LazyContractBacktraceDataMapping, TestAnnotations};
use crate::coverage_api::run_coverage;
use crate::forge_config::{ExecutionDataToSave, ForgeConfig};
use crate::running::{run_fuzz_test, run_test};
use crate::test_case_summary::TestCaseSummary;
use anyhow::{Result, bail};
use build_trace_data::save_trace_data;
use cairo_lang_sierra::program::{ConcreteTypeLongId, Function, TypeDeclaration};
use camino::Utf8PathBuf;
use cheatnet::runtime_extensions::forge_config_extension::config::RawFuzzerConfig;
use foundry_ui::UI;
use foundry_ui::components::warning::WarningMessage;
use futures::StreamExt;
use futures::stream::FuturesUnordered;
use package_tests::with_config_resolved::TestCaseWithResolvedConfig;
use profiler_api::run_profiler;
use rand::SeedableRng;
use rand::prelude::StdRng;
use shared::spinner::Spinner;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use test_case_summary::{AnyTestCaseSummary, Fuzzing};
use tokio::sync::mpsc::{Sender, channel};
use tokio::task::JoinHandle;
use universal_sierra_compiler_api::representation::RawCasmProgram;

pub mod backtrace;
pub mod build_trace_data;
pub mod coverage_api;
pub mod debugging;
pub mod expected_result;
pub mod filtering;
pub mod forge_config;
mod gas;
pub mod messages;
pub mod package_tests;
pub mod partition;
pub mod profiler_api;
pub mod running;
pub mod scarb;
pub mod test_case_summary;
pub mod test_target_summary;
pub mod tests_summary;

pub use shared::cache::{DEFAULT_CACHE_DIR, resolve_cache_dir};

const BUILTINS: [&str; 11] = [
    "Pedersen",
    "RangeCheck",
    "Bitwise",
    "EcOp",
    "Poseidon",
    "SegmentArena",
    "GasBuiltin",
    "System",
    "RangeCheck96",
    "AddMod",
    "MulMod",
];

pub fn maybe_save_trace_and_profile(
    result: &AnyTestCaseSummary,
    execution_data_to_save: &ExecutionDataToSave,
) -> Result<Option<PathBuf>> {
    if let AnyTestCaseSummary::Single(TestCaseSummary::Passed {
        name,
        block_number,
        trace_data,
        ..
    }) = result
        && execution_data_to_save.is_vm_trace_needed()
    {
        // Test cases run per block share the name, so the block keeps their files apart
        let name = match block_number {
            Some(block_number) => format!("{name}_#block_{block_number}"),
            None => name.clone(),
        };
        let name = sanitize_filename::sanitize(name.replace("::", "_"));
        let trace_path = save_trace_data(&name, trace_data)?;
        if execution_data_to_save.profile {
            // TODO(#3395): Use Ui spinner
            let _spinner = Spinner::create_with_message("Running cairo-profiler");
            run_profiler(&name, &trace_path, &execution_data_to_save.additional_args)?;
        }
        return Ok(Some(trace_path));
    }
    Ok(None)
}

pub fn maybe_generate_coverage(
    execution_data_to_save: &ExecutionDataToSave,
    saved_trace_data_paths: &[PathBuf],
    ui: &UI,
) -> Result<()> {
    if execution_data_to_save.coverage {
        if saved_trace_data_paths.is_empty() {
            ui.println(&WarningMessage::new(
                "No trace data to generate coverage from",
            ));
        } else {
            // TODO(#3395): Use Ui spinner
            let _spinner = Spinner::create_with_message("Running cairo-coverage");
            run_coverage(
                saved_trace_data_paths,
                &execution_data_to_save.additional_args,
            )?;
        }
    }
    Ok(())
}

#[must_use]
#[tracing::instrument(skip_all, level = "debug")]
pub fn run_for_test_case(
    case: Arc<TestCaseWithResolvedConfig>,
    casm_program: Arc<RawCasmProgram>,
    forge_config: Arc<ForgeConfig>,
    versioned_program_path: Arc<Utf8PathBuf>,
    test_annotations: TestAnnotations,
    contract_backtrace_mapping: Arc<LazyContractBacktraceDataMapping>,
    send: Sender<()>,
) -> JoinHandle<Result<AnyTestCaseSummary>> {
    if case.config.fuzzer_config.is_none() {
        tokio::task::spawn(async move {
            let res = run_test(
                case,
                casm_program,
                forge_config,
                versioned_program_path,
                test_annotations,
                contract_backtrace_mapping,
                send,
            )
            .await?;
            Ok(AnyTestCaseSummary::Single(res))
        })
    } else {
        tokio::task::spawn(async move {
            if forge_config.test_runner_config.launch_debugger {
                bail!("--launch-debugger is not supported for fuzzer tests");
            }
            let res = run_with_fuzzing(
                case,
                casm_program,
                forge_config.clone(),
                versioned_program_path,
                test_annotations,
                contract_backtrace_mapping,
                send,
            )
            .await??;
            Ok(AnyTestCaseSummary::Fuzzing(res))
        })
    }
}

#[tracing::instrument(skip_all, level = "debug")]
fn run_with_fuzzing(
    case: Arc<TestCaseWithResolvedConfig>,
    casm_program: Arc<RawCasmProgram>,
    forge_config: Arc<ForgeConfig>,
    versioned_program_path: Arc<Utf8PathBuf>,
    test_annotations: TestAnnotations,
    contract_backtrace_mapping: Arc<LazyContractBacktraceDataMapping>,
    send: Sender<()>,
) -> JoinHandle<Result<TestCaseSummary<Fuzzing>>> {
    tokio::task::spawn(async move {
        let test_runner_config = &forge_config.test_runner_config;
        if send.is_closed() {
            return Ok(TestCaseSummary::Interrupted {});
        }

        let (fuzzing_send, mut fuzzing_rec) = channel(1);

        let (fuzzer_runs, fuzzer_seed) = match case.config.fuzzer_config {
            Some(RawFuzzerConfig { runs, seed }) => (
                runs.unwrap_or(test_runner_config.fuzzer_runs),
                seed.unwrap_or(test_runner_config.fuzzer_seed),
            ),
            _ => (
                test_runner_config.fuzzer_runs,
                test_runner_config.fuzzer_seed,
            ),
        };

        let rng = Arc::new(Mutex::new(StdRng::seed_from_u64(fuzzer_seed)));

        let mut tasks = FuturesUnordered::new();

        let program = case.try_into_program(&casm_program)?;

        for _ in 1..=fuzzer_runs.get() {
            tasks.push(run_fuzz_test(
                case.clone(),
                program.clone(),
                casm_program.clone(),
                forge_config.clone(),
                versioned_program_path.clone(),
                test_annotations.clone(),
                contract_backtrace_mapping.clone(),
                send.clone(),
                fuzzing_send.clone(),
                rng.clone(),
            ));
        }

        let mut results = vec![];
        while let Some(task) = tasks.next().await {
            let result = task?;

            results.push(result.clone());

            if let TestCaseSummary::Failed { .. } = result {
                fuzzing_rec.close();
                break;
            }
        }

        let runs = u32::try_from(
            results
                .iter()
                .filter(|item| {
                    matches!(
                        item,
                        TestCaseSummary::Passed { .. } | TestCaseSummary::Failed { .. }
                    )
                })
                .count(),
        )?;

        let fuzzing_run_summary: TestCaseSummary<Fuzzing> = TestCaseSummary::from(results);

        if let TestCaseSummary::Passed { .. } = fuzzing_run_summary {
            // Because we execute tests parallel, it's possible to
            // get Passed after Skipped. To treat fuzzing a test as Passed
            // we have to ensure that all fuzzing subtests Passed
            if runs != fuzzer_runs.get() {
                return Ok(TestCaseSummary::Interrupted {});
            }
        }

        Ok(fuzzing_run_summary)
    })
}

#[expect(clippy::implicit_hasher)]
#[must_use]
pub fn function_args(
    function: &Function,
    type_declarations: &HashMap<u64, &TypeDeclaration>,
) -> Vec<ConcreteTypeLongId> {
    function
        .signature
        .param_types
        .iter()
        .filter_map(|pt| match type_declarations.get(&pt.id) {
            Some(ty_declaration)
                if !BUILTINS.contains(&ty_declaration.long_id.generic_id.0.as_str()) =>
            {
                Some(ty_declaration.long_id.clone())
            }
            _ => None,
        })
        .collect()
}
