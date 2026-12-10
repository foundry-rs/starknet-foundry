use crate::helpers::constants::{
    DEVNET_ACCOUNTS_NUMBER, DEVNET_FORK_BLOCK_NUMBER, DEVNET_SEED, URL,
};
use crate::helpers::fixtures::{
    deploy_braavos_account, deploy_cairo_0_account, deploy_keystore_account,
    deploy_latest_oz_account, deploy_ready_account,
};
use shared::test_utils::nextest::is_nextest;
use shared::test_utils::node_url::testnet_node_url;
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::string::ToString;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;
use url::Url;

/// Detects `nextest` list phase: `<https://github.com/foundry-rs/starknet-foundry/pull/4297#discussion_r3147207375>`.
/// This allows us to avoid devnet lifecycle side effects.
fn is_nextest_list_mode() -> bool {
    is_nextest()
        && (std::env::var("NEXTEST_TEST_PHASE").as_deref() == Ok("list")
            // Fallback for older versions of `nextest` that don't set `NEXTEST_TEST_PHASE`.
            || std::env::args().any(|a| a == "--list"))
}

fn verify_devnet_availability(address: &str) -> bool {
    TcpStream::connect(address).is_ok()
}

#[expect(clippy::zombie_processes)]
#[cfg(test)]
#[ctor::ctor(unsafe)]
fn start_devnet() {
    if is_nextest_list_mode() {
        return;
    }

    let port = Url::parse(URL).unwrap().port().unwrap_or(80).to_string();
    let host = Url::parse(URL)
        .unwrap()
        .host()
        .expect("Can't parse devnet URL!")
        .to_string();
    let addr = format!("{host}:{port}");

    if is_nextest() {
        if verify_devnet_availability(&addr) {
            return;
        }
    } else {
        loop {
            if verify_devnet_availability(&addr) {
                stop_devnet();
            } else {
                break;
            }
        }
    }

    Command::new("starknet-devnet")
        .args([
            "--port",
            &port,
            "--seed",
            &DEVNET_SEED.to_string(),
            "--state-archive-capacity",
            "full",
            "--fork-network",
            testnet_node_url().as_str(),
            "--fork-block",
            &DEVNET_FORK_BLOCK_NUMBER.to_string(),
            "--fork-upstream-caching",
            "true",
            "--initial-balance",
            "9999999999999999999999999999999",
            "--accounts",
            &DEVNET_ACCOUNTS_NUMBER.to_string(),
        ])
        .stdout(Stdio::null())
        .spawn()
        .expect("Failed to start devnet!");

    let now = Instant::now();
    let timeout = Duration::from_secs(30);

    loop {
        if verify_devnet_availability(&addr) {
            break;
        } else if now.elapsed() >= timeout {
            eprintln!("Timed out while waiting for devnet!");
            std::process::exit(1);
        }
    }

    let rt = Runtime::new().expect("Could not instantiate Runtime");

    rt.block_on(deploy_keystore_account());
    rt.block_on(deploy_cairo_0_account());
    rt.block_on(deploy_latest_oz_account());
    rt.block_on(deploy_ready_account());
    rt.block_on(deploy_braavos_account());
}

#[cfg(test)]
#[dtor::dtor(unsafe)]
fn stop_devnet() {
    if is_nextest() {
        return;
    }

    let port = Url::parse(URL).unwrap().port().unwrap_or(80).to_string();
    let pattern = format!("starknet-devnet.*{port}.*{DEVNET_SEED}");

    Command::new("pkill")
        .args(["-f", &pattern])
        .output()
        .expect("Failed to kill devnet processes");
}
