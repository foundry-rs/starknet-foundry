use crate::helpers::runner::{CastCommand, runner};
use camino::Utf8PathBuf;
use indoc::formatdoc;
use primitive_types::U256;
use serde_json::{Value, json};
use shared::test_utils::output_assert::assert_stderr_contains;
use sncast::accounts::{AccountName, AccountRepository};
use sncast::get_provider;
use sncast::helpers::{devnet::provider::DevnetProvider, token::Token};
use starknet_rust::core::types::{ExecuteInvocation, InvokeTransactionTrace, TransactionTrace};
use starknet_rust::providers::Provider;
use starknet_types_core::felt::Felt;
use std::fs;
use std::net::SocketAddr;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};
use tempfile::{NamedTempFile, TempDir, tempdir};

const CHAIN_ID: &str = "SN_LOCAL_SMOKE";

#[tokio::test]
async fn account_impersonation_skips_validation_until_disabled() {
    let fork = ForkedDevnet::start().await;
    let address = fork.sender.to_hex_string();
    assert!(fork.transfer_strk().await.validate_invocation.is_some());

    fork.impersonate_command("@sender")
        .assert()
        .success()
        .stdout_eq(formatdoc! {"
            Success: Account impersonation enabled

            Account Address: {address}
        "});
    assert!(fork.transfer_strk().await.validate_invocation.is_none());

    fork.impersonate_command(&format!("-{address}"))
        .assert()
        .success()
        .stdout_eq(formatdoc! {"
            Success: Account impersonation disabled

            Account Address: {address}
        "});
    assert!(fork.transfer_strk().await.validate_invocation.is_some());
}

#[tokio::test]
async fn automatic_impersonation_skips_validation_until_disabled() {
    let fork = ForkedDevnet::start().await;
    assert!(fork.transfer_strk().await.validate_invocation.is_some());

    fork.impersonate_command("auto")
        .assert()
        .success()
        .stdout_eq("Success: Automatic impersonation enabled\n");
    assert!(fork.transfer_strk().await.validate_invocation.is_none());

    fork.impersonate_command("-auto")
        .assert()
        .success()
        .stdout_eq("Success: Automatic impersonation disabled\n");
    assert!(fork.transfer_strk().await.validate_invocation.is_some());
}

#[test]
fn impersonation_requires_fork_mode() {
    let (_process, url) = start_devnet(&["--accounts", "0", "--chain-id", CHAIN_ID]);
    let directory = tempdir().unwrap();
    let output = runner(&["devnet", "--url", &url, "impersonate", "auto"])
        .current_dir(directory.path())
        .assert()
        .failure()
        .stdout_eq("");

    assert_stderr_contains(
        output,
        "Error: [..]Account impersonation is supported when forking mode is enabled.[..]",
    );
}

#[tokio::test]
async fn impersonation_json_output() {
    let fork = ForkedDevnet::start().await;
    let output = fork
        .impersonate_command("@sender")
        .arg("--json")
        .assert()
        .success();
    let response: Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    assert_eq!(
        response,
        json!({
            "command": "devnet impersonate",
            "type": "response",
            "enabled": true,
            "account_address": fork.sender,
        })
    );
}

struct ForkedDevnet {
    _fork_process: DevnetProcess,
    _origin_process: DevnetProcess,
    provider: DevnetProvider,
    directory: TempDir,
    accounts_file: Utf8PathBuf,
    sender: Felt,
    recipient: Felt,
}

impl ForkedDevnet {
    async fn start() -> Self {
        let (origin_process, origin_url) =
            start_devnet(&["--accounts", "2", "--chain-id", CHAIN_ID]);
        let (fork_process, fork_url) =
            start_devnet(&["--accounts", "0", "--fork-network", &origin_url]);
        let accounts = DevnetProvider::new(&origin_url)
            .get_predeployed_accounts()
            .await
            .unwrap();
        let [sender, recipient] = accounts.as_slice() else {
            panic!("Expected two accounts on the fork origin");
        };

        let directory = tempdir().unwrap();
        let accounts_file =
            Utf8PathBuf::from_path_buf(directory.path().join("accounts.json")).unwrap();
        AccountRepository::try_new(&accounts_file)
            .unwrap()
            .insert(
                CHAIN_ID.parse().unwrap(),
                AccountName::new("sender").unwrap(),
                sender.into(),
            )
            .unwrap();
        fs::write(
            directory.path().join("snfoundry.toml"),
            format!(
                "[sncast.default.aliases]\nsender = \"{:#x}\"\n",
                sender.address
            ),
        )
        .unwrap();

        Self {
            _fork_process: fork_process,
            _origin_process: origin_process,
            provider: DevnetProvider::new(&fork_url),
            directory,
            accounts_file,
            sender: sender.address,
            recipient: recipient.address,
        }
    }

    fn impersonate_command(&self, selector: &str) -> CastCommand {
        runner(&[
            "devnet",
            "--url",
            self.provider.url.as_str(),
            "impersonate",
            selector,
        ])
        .current_dir(self.directory.path())
    }

    async fn transfer_strk(&self) -> InvokeTransactionTrace {
        let balance_before = self.recipient_balance().await;
        let output = runner(&[
            "--accounts-file",
            self.accounts_file.as_str(),
            "--account",
            "sender",
            "invoke",
            "--url",
            self.provider.url.as_str(),
            "--contract-address",
            &Token::Strk.contract_address().to_hex_string(),
            "--function",
            "transfer",
            "--calldata",
            &self.recipient.to_hex_string(),
            "1",
            "0",
            "--json",
        ])
        .current_dir(self.directory.path())
        .assert()
        .success();
        let result: Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
        let tx_hash: Felt = serde_json::from_value(result["transaction_hash"].clone()).unwrap();

        let rpc = get_provider(&self.provider.url).unwrap();
        let TransactionTrace::Invoke(trace) = rpc.trace_transaction(tx_hash).await.unwrap() else {
            panic!("Expected an invoke trace for {tx_hash:#x}");
        };
        assert!(matches!(
            trace.execute_invocation,
            ExecuteInvocation::Success(_)
        ));
        assert_eq!(self.recipient_balance().await, balance_before + U256::one());
        trace
    }

    async fn recipient_balance(&self) -> U256 {
        self.provider
            .get_account_balance(self.recipient, Some(Token::Strk.into()), None)
            .await
            .unwrap()
            .amount
    }
}

struct DevnetProcess(Child);

impl Drop for DevnetProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start_devnet(args: &[&str]) -> (DevnetProcess, String) {
    let stdout = NamedTempFile::new().unwrap();
    let mut process = DevnetProcess(
        Command::new("starknet-devnet")
            .args([
                "--host",
                "127.0.0.1",
                "--port",
                "0",
                "--block-generation-on",
                "transaction",
            ])
            .args(args)
            .env("RUST_LOG", "info")
            .env("NO_COLOR", "1")
            .stdout(stdout.reopen().unwrap())
            .spawn()
            .expect("Failed to start local Devnet"),
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let output = fs::read_to_string(stdout.path()).unwrap();
        if let Some(address) = output
            .split_inclusive('\n')
            .filter(|line| line.ends_with('\n'))
            .filter_map(|line| line.split_once("Starknet Devnet listening on "))
            .find_map(|(_, address)| address.trim().parse::<SocketAddr>().ok())
        {
            return (process, format!("http://{address}/rpc"));
        }
        assert!(
            process.0.try_wait().unwrap().is_none(),
            "Local Devnet exited during startup"
        );
        assert!(
            Instant::now() < deadline,
            "Local Devnet did not start in time"
        );
        sleep(Duration::from_millis(50));
    }
}
