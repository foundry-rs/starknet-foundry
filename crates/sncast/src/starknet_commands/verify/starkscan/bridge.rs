//! Bridge to the released Starkscan packaging and submission implementation.
//!
//! Keep source normalization, locked dependency material and upload recovery in
//! one maintained client rather than reimplementing that protocol in sncast.
use anyhow::{Context, Result, anyhow, bail, ensure};
use flate2::read::GzDecoder;
use semver::Version;
use serde_json::Value;
use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};

use super::API_URL;
const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_EXPANDED_BYTES: u64 = 512 * 1024 * 1024;
const MAX_PATHS: usize = 10_000;
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
const CHILD_CLEANUP_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Selection {
    pub source: PathBuf,
    pub package: String,
    pub target: String,
    pub artifact: String,
    pub module: String,
    pub class_hash: String,
    pub policy: String,
    pub scarb: PathBuf,
}

pub struct PreparedPackage {
    directory: TempDir,
    cli: PathBuf,
    package: PathBuf,
    archive: PathBuf,
    pub files: Vec<String>,
}

/// Only released, explicitly supported compiler policies may be selected.
/// The official client independently validates the full compiler identity.
pub fn policy_for_scarb(version: &str) -> Result<&'static str> {
    let policy = match version {
        "2.6.3" => "starkscan-exact-v1",
        "2.10.1" => "starkscan-exact-v2",
        "2.11.2" => "starkscan-exact-v3",
        "2.16.1" => "starkscan-exact-v4",
        "2.15.0" => "starkscan-exact-v5",
        "2.17.0" => "starkscan-exact-v6",
        "2.4.1" => "starkscan-exact-v7",
        "2.9.4" => "starkscan-exact-v8",
        "2.12.0" => "starkscan-exact-v9",
        "2.6.4" => "starkscan-exact-v10",
        "2.11.4" => "starkscan-exact-v11",
        "2.12.2" => "starkscan-exact-v12",
        "2.16.0" => "starkscan-exact-v13",
        "2.5.1" => "starkscan-exact-v14",
        "2.8.4" => "starkscan-exact-v15",
        "2.15.1" => "starkscan-exact-v16",
        "2.4.3" => "starkscan-exact-v17",
        "2.14.0" => "starkscan-exact-v18",
        "2.9.1" => "starkscan-exact-v19",
        "2.9.2" => "starkscan-exact-v20",
        "2.12.1" => "starkscan-exact-v21",
        "2.13.1" => "starkscan-exact-v22",
        "2.18.0" => "starkscan-exact-v23",
        "2.19.0" => "starkscan-exact-v24",
        "2.20.0" => "starkscan-exact-v25",
        "2.21.0" => "starkscan-exact-v26",
        "2.22.0" => "starkscan-exact-v27",
        _ => bail!(
            "Scarb {version} has no supported Starkscan policy; check https://starkscan.co/docs/api/contract-verification"
        ),
    };
    Ok(policy)
}

pub fn check_cli_version(output: &[u8]) -> Result<()> {
    let text = std::str::from_utf8(output).context("Invalid starkscan --version output")?;
    let version = text
        .trim()
        .strip_prefix("starkscan ")
        .context("Unexpected starkscan --version output")?;
    let version = Version::parse(version).context("Invalid Starkscan CLI version")?;
    ensure!(
        version >= Version::new(0, 7, 2) && version.pre.is_empty(),
        "Install released Starkscan CLI 0.7.2 or newer: npm install --global @starkscan/cli"
    );
    Ok(())
}

fn safe_cli_error(bytes: &[u8], api_key: Option<&str>) -> String {
    let mut message = String::from_utf8_lossy(bytes).into_owned();
    if let Some(key) = api_key.filter(|key| !key.is_empty()) {
        message = message.replace(key, "[REDACTED]");
    }
    message.chars().take(8192).collect()
}

async fn read_bounded_output(
    mut pipe: impl AsyncRead + Unpin,
    stream: &'static str,
) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = vec![0_u8; 8192];
    loop {
        let read = pipe
            .read(&mut chunk)
            .await
            .context("Read Starkscan CLI output")?;
        if read == 0 {
            return Ok(bytes);
        }
        ensure!(
            read <= MAX_OUTPUT_BYTES - bytes.len(),
            "Starkscan CLI output exceeded the supported limit ({stream})"
        );
        bytes.extend_from_slice(&chunk[..read]);
    }
}

async fn stop_owned_child(child: &mut Child) -> Result<()> {
    // This owns only the direct CLI child, never an arbitrary PID or group.
    // Always attempt reaping, even if termination races with natural exit.
    let termination_error = child.start_kill().err();
    if let Ok(status) = tokio::time::timeout(CHILD_CLEANUP_TIMEOUT, child.wait()).await {
        status.context("Reap owned Starkscan CLI child").map(|_| ())
    } else {
        let error = anyhow!("Owned Starkscan CLI child cleanup timed out after 5 seconds");
        Err(match termination_error {
            Some(termination) => error.context(format!(
                "Could not terminate owned CLI child: {termination}"
            )),
            None => error,
        })
    }
}

async fn bounded_output(
    command: &mut Command,
    limit: Duration,
    timeout_message: &'static str,
) -> Result<std::process::Output> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("Start Starkscan CLI")?;
    bounded_child_output(&mut child, limit, timeout_message).await
}

async fn bounded_child_output(
    child: &mut Child,
    limit: Duration,
    timeout_message: &'static str,
) -> Result<std::process::Output> {
    let streams = child.stdout.take().zip(child.stderr.take());
    let Some((stdout, stderr)) = streams else {
        stop_owned_child(child).await?;
        bail!("Starkscan CLI output pipes are unavailable");
    };
    let captured = tokio::time::timeout(limit, async {
        let (stdout, stderr, status) = tokio::try_join!(
            read_bounded_output(stdout, "stdout"),
            read_bounded_output(stderr, "stderr"),
            async { child.wait().await.context("Wait for Starkscan CLI") },
        )?;
        Ok::<_, anyhow::Error>(std::process::Output {
            status,
            stdout,
            stderr,
        })
    })
    .await;
    let error = match captured {
        Ok(Ok(output)) => return Ok(output),
        Ok(Err(error)) => error,
        Err(_) => anyhow!(timeout_message),
    };
    // try_join/timeout dropped both readers before cleanup: no detached reader
    // task or unbounded partial output survives a failure.
    if let Err(cleanup) = stop_owned_child(child).await {
        return Err(error.context(format!(
            "Owned CLI cleanup could not be proved: {cleanup:#}"
        )));
    }
    Err(error)
}

async fn execute(
    cli: &Path,
    directory: &Path,
    args: &[OsString],
    api_key: Option<&str>,
) -> Result<Value> {
    let mut command = Command::new(cli);
    command
        .current_dir(directory)
        .args([
            "--base-url",
            API_URL,
            "--chain",
            "SN_MAIN",
            "--output-format",
            "json",
        ])
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    command
        .env_remove("STARKSCAN_API_KEY")
        .env_remove("MEZCAL_API_KEY");
    if let Some(key) = api_key {
        command.env("STARKSCAN_API_KEY", key);
    }
    let output = bounded_output(
        &mut command,
        Duration::from_secs(600),
        "Starkscan CLI timed out; do not create another submission before checking job state",
    )
    .await
    .context("Run Starkscan CLI 0.7.2+; install it with npm install --global @starkscan/cli")?;
    if !output.status.success() {
        bail!(
            "Starkscan CLI failed: {}",
            safe_cli_error(
                if output.stderr.is_empty() {
                    &output.stdout
                } else {
                    &output.stderr
                },
                api_key
            )
        );
    }
    let envelope: Value =
        serde_json::from_slice(&output.stdout).context("Invalid Starkscan CLI JSON output")?;
    ensure!(
        envelope.get("ok").and_then(Value::as_bool) == Some(true),
        "Starkscan CLI did not report success"
    );
    envelope
        .get("data")
        .cloned()
        .context("Starkscan CLI JSON omitted data")
}

fn archive_paths(path: &Path) -> Result<Vec<String>> {
    let file = File::open(path).context("Read prepared Starkscan archive")?;
    ensure!(
        file.metadata()?.len() <= MAX_ARCHIVE_BYTES,
        "Starkscan archive exceeds 64 MiB"
    );
    let decoder = GzDecoder::new(file).take(MAX_EXPANDED_BYTES + 1);
    let mut archive = tar::Archive::new(decoder);
    let mut files = Vec::new();
    let mut total = 0_u64;
    for entry in archive.entries()? {
        let entry = entry?;
        ensure!(
            entry.header().entry_type().is_file(),
            "Starkscan archive contains a non-regular entry"
        );
        total = total
            .checked_add(entry.size())
            .context("Starkscan archive size overflow")?;
        ensure!(
            total <= MAX_EXPANDED_BYTES && files.len() < MAX_PATHS,
            "Starkscan archive exceeds inspection limits"
        );
        let path = entry.path()?;
        ensure!(
            path.components()
                .all(|part| matches!(part, std::path::Component::Normal(_))),
            "Starkscan archive contains an unsafe path"
        );
        files.push(
            path.to_str()
                .context("Starkscan archive path is not UTF-8")?
                .to_owned(),
        );
    }
    ensure!(!files.is_empty(), "Starkscan archive contains no files");
    files.sort();
    ensure!(
        files.windows(2).all(|pair| pair[0] != pair[1]),
        "Starkscan archive contains duplicate paths"
    );
    Ok(files)
}

impl PreparedPackage {
    pub async fn prepare(cli: PathBuf, selection: Selection) -> Result<Self> {
        let mut command = Command::new(&cli);
        command
            .arg("--version")
            .stdin(Stdio::null())
            .env_remove("STARKSCAN_API_KEY")
            .env_remove("MEZCAL_API_KEY");
        let output = bounded_output(
            &mut command,
            Duration::from_secs(15),
            "starkscan --version timed out",
        )
        .await
        .context("Install Starkscan CLI 0.7.2+: npm install --global @starkscan/cli")?;
        ensure!(output.status.success(), "starkscan --version failed");
        check_cli_version(&output.stdout)?;
        let directory = tempfile::Builder::new()
            .prefix("sncast-starkscan-")
            .tempdir()?;
        let package = directory.path().join("package.json");
        let archive = directory.path().join("source.tar.gz");
        let mut args = vec![OsString::from("verify"), OsString::from("prepare")];
        for (flag, value) in [
            ("--source", selection.source.as_os_str()),
            ("--output", package.as_os_str()),
            ("--archive", archive.as_os_str()),
            ("--package", std::ffi::OsStr::new(&selection.package)),
            ("--target-name", std::ffi::OsStr::new(&selection.target)),
            ("--artifact-id", std::ffi::OsStr::new(&selection.artifact)),
            ("--module-path", std::ffi::OsStr::new(&selection.module)),
            ("--class-hash", std::ffi::OsStr::new(&selection.class_hash)),
            (
                "--toolchain-policy-id",
                std::ffi::OsStr::new(&selection.policy),
            ),
            ("--scarb", selection.scarb.as_os_str()),
            ("--profile", std::ffi::OsStr::new("release")),
            ("--source-visibility", std::ffi::OsStr::new("private")),
            (
                "--retention-policy-id",
                std::ffi::OsStr::new("private-24h-v1"),
            ),
        ] {
            args.push(flag.into());
            args.push(value.to_owned());
        }
        let data = execute(&cli, &selection.source, &args, None).await?;
        ensure!(
            data.get("packageWritten").and_then(Value::as_bool) == Some(true)
                && data.get("archiveWritten").and_then(Value::as_bool) == Some(true),
            "Starkscan CLI did not prepare the source bundle"
        );
        // Inspect the immutable prepared bundle, not a second scan of the workspace.
        let files = archive_paths(&archive)?;
        Ok(Self {
            directory,
            cli,
            package,
            archive,
            files,
        })
    }

    pub async fn submit(self, publish_source: bool) -> Result<String> {
        let api_key = std::env::var("STARKSCAN_API_KEY").context(
            "Set STARKSCAN_API_KEY using a workspace key from https://starkscan.co/settings/api-keys"
        )?;
        ensure!(
            !api_key.trim().is_empty(),
            "STARKSCAN_API_KEY must not be empty"
        );
        self.submit_with_key(publish_source, &api_key).await
    }

    async fn submit_with_key(self, publish_source: bool, api_key: &str) -> Result<String> {
        let key = format!("sncast-{:032x}", rand::random::<u128>());
        let mut args: Vec<OsString> = vec![
            "verify".into(),
            "submit".into(),
            self.package.as_os_str().to_owned(),
            "--archive".into(),
            self.archive.as_os_str().to_owned(),
            "--visibility".into(),
            "private".into(),
            "--idempotency-key".into(),
            key.clone().into(),
        ];
        if publish_source {
            args.push("--publish-source".into());
        }
        let response = execute(&self.cli, self.directory.path(), &args, Some(api_key))
            .await
            .and_then(|data| {
                let job = data
                    .get("jobId")
                    .and_then(Value::as_str)
                    .context("Starkscan response omitted jobId")?;
                ensure!(
                    job.starts_with("vrf_")
                        && job.len() <= 128
                        && job
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'),
                    "Starkscan returned an invalid job reference"
                );
                Ok(job.to_owned())
            });
        match response {
            Ok(job) => Ok(job),
            Err(error) => {
                let directory = self.directory.keep();
                let publication = if publish_source {
                    " --publish-source"
                } else {
                    ""
                };
                Err(anyhow!(
                    "{error:#}. Keep the prepared package at {} and replay only that same package with --base-url {API_URL} --chain SN_MAIN --idempotency-key {key}{publication}. If a job ID is known, check its state first. If the creation response was lost, replay the identical request with this same key; do not create a different job",
                    directory.display()
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use test_case::test_case;

    #[cfg(unix)]
    async fn ready_writer(directory: &Path, cli: &Path) -> Child {
        let mut child = Command::new(cli)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let expected_pid = child.id().expect("new writer has an owned PID");
        let ready = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match std::fs::read_to_string(directory.join("pid")) {
                    Ok(pid) if !pid.trim().is_empty() => {
                        let pid: u32 = pid.trim().parse()?;
                        ensure!(pid == expected_pid, "writer-ready PID mismatch");
                        ensure!(child.try_wait()?.is_none(), "writer exited before capture");
                        return Ok::<_, anyhow::Error>(());
                    }
                    Ok(_) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error.into()),
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await;
        if !matches!(&ready, Ok(Ok(()))) {
            stop_owned_child(&mut child).await.unwrap();
            panic!("owned writer did not become ready within 2 seconds: {ready:?}");
        }
        assert_eq!(child.id(), Some(expected_pid));
        assert!(child.try_wait().unwrap().is_none());
        child
    }

    #[cfg(unix)]
    async fn assert_owned_child_reaped(child: &mut Child) {
        // Observe before try_wait: the capture itself must have reaped the child,
        // rather than this assertion being the first successful wait.
        let id_before_observation = child.id();
        let status = child.try_wait();
        if id_before_observation.is_some() || !matches!(&status, Ok(Some(_))) {
            stop_owned_child(child).await.unwrap();
        }
        assert!(
            id_before_observation.is_none(),
            "owned writer was not reaped"
        );
        assert!(matches!(status, Ok(Some(_))));
    }

    #[cfg(unix)]
    fn bounded_writer_cli(directory: &Path, stderr: bool) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = directory.join("starkscan");
        let redirect = if stderr { " >&2" } else { "" };
        // A finite 5 MiB writer, then an exec (same PID) with a known natural
        // exit. Even a regressed unbounded capture only buffers that finite data.
        let script = format!(
            r#"#!/bin/sh
set -eu
base="$(dirname "$0")"
printf '%s' "$$" > "$base/pid"
i=0
while [ "$i" -lt 1280 ]; do
 printf '%04096d' 0{redirect}
 i=$((i + 1))
done
exec sleep 5
"#
        );
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test_case(false, false; "execute_stdout")]
    #[test_case(false, true; "execute_stderr")]
    #[test_case(true, false; "version_stdout")]
    #[test_case(true, true; "version_stderr")]
    #[tokio::test]
    async fn live_output_limit_reaps_writer_before_natural_exit(version: bool, stderr: bool) {
        let fixture = tempfile::tempdir().unwrap();
        let cli = bounded_writer_cli(fixture.path(), stderr);
        let started = std::time::Instant::now();
        let error = if version {
            PreparedPackage::prepare(cli, selection(fixture.path()))
                .await
                .err()
                .expect("version writer must exceed its output limit")
        } else {
            execute(&cli, fixture.path(), &[], None).await.unwrap_err()
        };
        assert!(format!("{error:#}").contains("output exceeded the supported limit"));
        assert!(started.elapsed() < Duration::from_secs(4));
    }

    #[cfg(unix)]
    #[test_case(false; "stdout")]
    #[test_case(true; "stderr")]
    #[tokio::test]
    async fn output_limit_reaps_the_live_owned_handle(stderr: bool) {
        let fixture = tempfile::tempdir().unwrap();
        let cli = bounded_writer_cli(fixture.path(), stderr);
        let mut child = ready_writer(fixture.path(), &cli).await;
        let started = std::time::Instant::now();
        let error = bounded_child_output(
            &mut child,
            Duration::from_secs(10),
            "controlled writer timeout",
        )
        .await
        .err()
        .expect("finite writer must exceed its output limit");
        assert!(format!("{error:#}").contains("output exceeded the supported limit"));
        assert!(started.elapsed() < Duration::from_secs(4));
        assert_owned_child_reaped(&mut child).await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn below_limit_valid_envelope_drains_both_streams() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = tempfile::tempdir().unwrap();
        let cli = fixture.path().join("starkscan");
        std::fs::write(
            &cli,
            r#"#!/bin/sh
set -eu
printf '{"ok":true,"data":{"padding":"'
i=0
while [ "$i" -lt 1023 ]; do
 printf '%04096d' 0
 printf 'diagnostic' >&2
 i=$((i + 1))
done
printf '"}}'
"#,
        )
        .unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o700)).unwrap();
        let data = execute(&cli, fixture.path(), &[], None).await.unwrap();
        assert_eq!(data["padding"].as_str().unwrap().len(), 1023 * 4096);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn timeout_reaps_live_owned_child() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = tempfile::tempdir().unwrap();
        let cli = fixture.path().join("starkscan");
        std::fs::write(
            &cli,
            r#"#!/bin/sh
set -eu
base="$(dirname "$0")"
printf '%s' "$$" > "$base/pid"
exec sleep 5
"#,
        )
        .unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut child = ready_writer(fixture.path(), &cli).await;
        let error =
            bounded_child_output(&mut child, Duration::from_millis(200), "controlled timeout")
                .await
                .unwrap_err();
        assert!(error.to_string().contains("controlled timeout"));
        assert_owned_child_reaped(&mut child).await;
    }

    #[test]
    fn released_cli_version_is_required() {
        for v in ["0.7.2", "0.8.0", "1.0.0"] {
            check_cli_version(format!("starkscan {v}\n").as_bytes()).unwrap();
        }
        for v in [
            "starkscan 0.7.1",
            "starkscan 0.6.0",
            "starkscan 0.7.2-beta.1",
            "other 0.7.2",
        ] {
            assert!(check_cli_version(v.as_bytes()).is_err());
        }
    }

    #[test]
    fn compiler_policies_do_not_guess_new_versions() {
        assert_eq!(policy_for_scarb("2.22.0").unwrap(), "starkscan-exact-v27");
        assert_eq!(policy_for_scarb("2.15.1").unwrap(), "starkscan-exact-v16");
        assert_eq!(policy_for_scarb("2.6.3").unwrap(), "starkscan-exact-v1");
        for v in ["2.23.0", "2.22.0-rc.1", "2.22"] {
            assert!(policy_for_scarb(v).is_err());
        }
    }

    #[test]
    fn inspect_prepared_archive_without_extracting_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source.tar.gz");
        let encoder = GzEncoder::new(File::create(&path).unwrap(), Compression::default());
        let mut archive = tar::Builder::new(encoder);
        for name in ["src/contract.cairo", "Scarb.toml"] {
            let mut header = tar::Header::new_gnu();
            header.set_size(3);
            header.set_mode(0o600);
            header.set_cksum();
            archive.append_data(&mut header, name, &b"abc"[..]).unwrap();
        }
        archive.into_inner().unwrap().finish().unwrap();
        assert_eq!(
            archive_paths(&path).unwrap(),
            ["Scarb.toml", "src/contract.cairo"]
        );
        assert!(!dir.path().join("src").exists());
    }

    #[test]
    fn duplicate_and_link_archive_entries_fail_closed() {
        for symlink in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("source.tar.gz");
            let encoder = GzEncoder::new(File::create(&path).unwrap(), Compression::default());
            let mut archive = tar::Builder::new(encoder);
            let mut header = tar::Header::new_gnu();
            header.set_mode(0o600);
            if symlink {
                header.set_entry_type(tar::EntryType::Symlink);
                header.set_size(0);
                header.set_link_name("/etc/passwd").unwrap();
                header.set_cksum();
                archive
                    .append_data(&mut header, "link", std::io::empty())
                    .unwrap();
            } else {
                for _ in 0..2 {
                    header.set_size(1);
                    header.set_cksum();
                    archive
                        .append_data(&mut header, "Scarb.toml", &b"a"[..])
                        .unwrap();
                }
            }
            archive.into_inner().unwrap().finish().unwrap();
            assert!(archive_paths(&path).is_err());
        }
    }

    #[test]
    fn empty_archive_is_not_a_source_bundle() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source.tar.gz");
        let encoder = GzEncoder::new(File::create(&path).unwrap(), Compression::default());
        let mut archive = tar::Builder::new(encoder);
        archive.finish().unwrap();
        archive.into_inner().unwrap().finish().unwrap();
        assert!(archive_paths(&path).is_err());
    }

    #[cfg(unix)]
    fn fake_cli(directory: &Path, fail_submission: bool) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let fixture = directory.join("fixture.tar.gz");
        let encoder = GzEncoder::new(File::create(fixture).unwrap(), Compression::default());
        let mut archive = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o600);
        header.set_size(3);
        header.set_cksum();
        archive
            .append_data(&mut header, "Scarb.toml", &b"abc"[..])
            .unwrap();
        archive.into_inner().unwrap().finish().unwrap();
        if fail_submission {
            std::fs::write(directory.join("fail"), "").unwrap();
        }
        // This mock's configured default deliberately conflicts with API_URL.
        std::fs::write(
            directory.join("configured-base-url"),
            "https://configured.example.invalid",
        )
        .unwrap();
        let path = directory.join("starkscan");
        std::fs::write(
            &path,
            r#"#!/bin/sh
set -eu
base="$(dirname "$0")"
if [ "$1" = "--version" ]; then printf 'starkscan 0.7.2\n'; exit 0; fi
printf '%s\n' "$@" > "$base/args"
action=''
out=''
archive=''
base_url="$(cat "$base/configured-base-url")"
while [ "$#" -gt 0 ]; do
 case "$1" in
  prepare|submit) action="$1"; shift ;;
  --base-url) base_url="$2"; shift 2 ;;
  --output) out="$2"; shift 2 ;;
  --archive) archive="$2"; shift 2 ;;
  *) shift ;;
 esac
done
[ "$base_url" = 'https://api.starkscan.co' ] || exit 93
printf '%s\n' "$action" >> "$base/calls"
if [ "$action" = prepare ]; then
 [ -z "${STARKSCAN_API_KEY:-}" ] || exit 90
 cp "$base/fixture.tar.gz" "$archive"
 printf '{}' > "$out"
 printf '{"ok":true,"data":{"packageWritten":true,"archiveWritten":true}}'
elif [ "$action" = submit ]; then
 [ "${STARKSCAN_API_KEY:-}" = 'test-only-not-a-credential' ] || exit 91
 if [ -f "$base/overflow-submit" ]; then
  printf '%s' "$$" > "$base/pid"
  printf '%s' "$STARKSCAN_API_KEY"
  i=0
  while [ "$i" -lt 1280 ]; do
   printf '%04096d' 0
   i=$((i + 1))
  done
  exec sleep 5
 fi
 if [ -f "$base/fail" ]; then
  printf 'upload interrupted for vrf_example: %s' "$STARKSCAN_API_KEY" >&2
  exit 1
 fi
 printf '{"ok":true,"data":{"jobId":"vrf_example"}}'
else exit 92
fi
"#,
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    #[cfg(unix)]
    fn selection(source: &Path) -> Selection {
        Selection {
            source: source.to_owned(),
            package: "example".into(),
            target: "example".into(),
            artifact: "example_Distributor".into(),
            module: "example::Distributor".into(),
            class_hash: "0x1".into(),
            policy: "starkscan-exact-v27".into(),
            scarb: source.join("scarb"),
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn submission_keeps_keys_out_of_args_and_requires_publication_opt_in() {
        for publish in [false, true] {
            let fixture = tempfile::tempdir().unwrap();
            let cli = fake_cli(fixture.path(), false);
            let prepared = PreparedPackage::prepare(cli, selection(fixture.path()))
                .await
                .unwrap();
            let private = prepared.directory.path().to_owned();
            assert_eq!(prepared.files, ["Scarb.toml"]);
            let job = prepared
                .submit_with_key(publish, "test-only-not-a-credential")
                .await
                .unwrap();
            assert_eq!(job, "vrf_example");
            assert!(!private.exists());
            let args = std::fs::read_to_string(fixture.path().join("args")).unwrap();
            assert!(!args.contains("test-only-not-a-credential"));
            assert_eq!(args.lines().any(|arg| arg == "--publish-source"), publish);
            assert!(args.contains("https://api.starkscan.co\n--chain\nSN_MAIN"));
            assert!(args.contains("--visibility\nprivate"));
            assert!(args.contains("--idempotency-key\nsncast-"));
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn failed_submission_preserves_exact_private_package_and_retry_key() {
        for publish in [false, true] {
            let fixture = tempfile::tempdir().unwrap();
            let cli = fake_cli(fixture.path(), true);
            let prepared = PreparedPackage::prepare(cli, selection(fixture.path()))
                .await
                .unwrap();
            let private = prepared.directory.path().to_owned();
            let error = prepared
                .submit_with_key(publish, "test-only-not-a-credential")
                .await
                .unwrap_err()
                .to_string();
            assert!(private.join("package.json").is_file());
            assert!(private.join("source.tar.gz").is_file());
            assert!(error.contains("vrf_example"));
            assert!(error.contains("--base-url https://api.starkscan.co --chain SN_MAIN"));
            assert!(!error.contains("configured.example.invalid"));
            assert!(error.contains("--idempotency-key sncast-"));
            assert!(!error.contains("test-only-not-a-credential"));
            assert!(error.contains("[REDACTED]"));
            assert_eq!(error.contains("--publish-source"), publish);
            std::fs::remove_dir_all(private).unwrap();
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn output_failure_preserves_package_key_and_publication_without_retry() {
        for publish in [false, true] {
            let fixture = tempfile::tempdir().unwrap();
            let cli = fake_cli(fixture.path(), false);
            std::fs::write(fixture.path().join("overflow-submit"), "").unwrap();
            let prepared = PreparedPackage::prepare(cli, selection(fixture.path()))
                .await
                .unwrap();
            let private = prepared.directory.path().to_owned();
            let package = std::fs::read(&prepared.package).unwrap();
            let archive = std::fs::read(&prepared.archive).unwrap();
            let error = prepared
                .submit_with_key(publish, "test-only-not-a-credential")
                .await
                .unwrap_err();
            let error = format!("{error:#}");
            let args = std::fs::read_to_string(fixture.path().join("args")).unwrap();
            let args: Vec<_> = args.lines().collect();
            let key = args
                .windows(2)
                .find(|pair| pair[0] == "--idempotency-key")
                .unwrap()[1];
            assert!(key.starts_with("sncast-"));
            assert!(error.contains(key));
            assert!(error.contains("--base-url https://api.starkscan.co --chain SN_MAIN"));
            assert!(!error.contains("configured.example.invalid"));
            assert!(error.contains("output exceeded the supported limit"));
            assert!(!error.contains("test-only-not-a-credential"));
            assert_eq!(error.contains("--publish-source"), publish);
            assert_eq!(
                std::fs::read(private.join("package.json")).unwrap(),
                package
            );
            assert_eq!(
                std::fs::read(private.join("source.tar.gz")).unwrap(),
                archive
            );
            let calls = std::fs::read_to_string(fixture.path().join("calls")).unwrap();
            assert_eq!(
                calls.lines().filter(|action| *action == "submit").count(),
                1
            );
            std::fs::remove_dir_all(private).unwrap();
        }
    }

    /// Optional interoperability check against a separately installed official
    /// CLI. Prepares local source only: never creates or uploads a hosted job.
    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "set SNCAST_STARKSCAN_TEST_CLI to a released Starkscan executable"]
    async fn released_cli_prepares_source_without_a_hosted_job() {
        let cli = PathBuf::from(
            std::env::var_os("SNCAST_STARKSCAN_TEST_CLI").expect("released CLI path"),
        );
        let source = tempfile::tempdir().unwrap();
        std::fs::create_dir(source.path().join("src")).unwrap();
        std::fs::write(
            source.path().join("Scarb.toml"),
            r#"[package]
name = "example"
version = "0.1.0"
edition = "2024_07"
cairo-version = "=2.22.0"
[dependencies]
starknet = "2.22.0"
[[target.starknet-contract]]
sierra = true
"#,
        )
        .unwrap();
        std::fs::write(
            source.path().join("Scarb.lock"),
            "version = 1\n\n[[package]]\nname = \"example\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        std::fs::write(
            source.path().join("src/lib.cairo"),
            "#[starknet::contract]\nmod Distributor { #[storage] struct Storage {} }\n",
        )
        .unwrap();
        std::fs::write(source.path().join(".env"), "TEST_ONLY=do-not-upload").unwrap();
        std::fs::write(
            source.path().join("keystore.json"),
            "test-only-do-not-upload",
        )
        .unwrap();
        let prepared = PreparedPackage::prepare(cli, selection(source.path()))
            .await
            .unwrap();
        assert_eq!(
            prepared.files,
            ["Scarb.lock", "Scarb.toml", "src/lib.cairo"]
        );
        let package: Value =
            serde_json::from_slice(&std::fs::read(&prepared.package).unwrap()).unwrap();
        assert_eq!(package["toolchainPolicyId"], "starkscan-exact-v27");
        assert_eq!(package["sourceVisibility"], "private");
        assert_ne!(package["publishSource"], true);
        // Deliberately do not call submit: no hosted verification or publication.
    }
}
