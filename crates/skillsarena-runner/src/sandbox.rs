//! Where the agent runs.
//!
//! - `docker`: a throwaway container per task. No capabilities, read-only
//!   root, resource limits, and a network that only reaches the skillsarena
//!   model gateway (so real API keys never enter it). The default whenever
//!   the agent runner is on in connected mode.
//! - `bwrap`: bubblewrap namespaces on Linux. Isolates the filesystem; shares
//!   the network (the agent still talks to the gateway). Weaker; documented so.
//! - `none`: runs the agent directly in a temp folder. For one person on
//!   their own laptop (solo mode), or when explicitly allowed.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Sandbox {
    None,
    Docker(DockerSandbox),
    Bwrap(BwrapSandbox),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DockerSandbox {
    /// Image with the agent CLI installed (see docker/Dockerfile.agent).
    pub image: String,
    /// Docker network the container joins. Use an `--internal` network whose
    /// only other member is skillsarena, or `none` for no network at all.
    pub network: String,
    pub memory: String,
    pub cpus: String,
    pub pids: u32,
    /// `docker` or `podman`.
    pub binary: String,
}

impl Default for DockerSandbox {
    fn default() -> Self {
        Self {
            image: "skillsarena-agent:latest".into(),
            network: "skillsarena-sandbox".into(),
            memory: "2g".into(),
            cpus: "2".into(),
            pids: 256,
            binary: "docker".into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BwrapSandbox {
    /// Extra host paths bound read-only (e.g. where node and claude live).
    #[serde(default)]
    pub ro_binds: Vec<PathBuf>,
}

/// Inside the sandbox, the workspace is here.
pub const SANDBOX_WORKDIR: &str = "/work";

impl Sandbox {
    pub fn name(&self) -> &'static str {
        match self {
            Sandbox::None => "none",
            Sandbox::Docker(_) => "docker",
            Sandbox::Bwrap(_) => "bwrap",
        }
    }

    /// The working directory the program sees.
    pub fn workdir(&self, host: &Path) -> PathBuf {
        match self {
            Sandbox::None => host.to_path_buf(),
            _ => PathBuf::from(SANDBOX_WORKDIR),
        }
    }

    /// Build the command that runs `argv` in `workspace` with exactly `env`
    /// (nothing is inherited except, for `none`/`bwrap`, `PATH`).
    /// `name` labels the container so a timeout can kill it.
    pub fn command(
        &self,
        workspace: &Path,
        argv: &[String],
        env: &[(String, String)],
        name: &str,
    ) -> tokio::process::Command {
        let mut cmd = match self {
            Sandbox::None => {
                let mut c = tokio::process::Command::new(&argv[0]);
                c.args(&argv[1..]).current_dir(workspace).env_clear();
                if let Ok(path) = std::env::var("PATH") {
                    c.env("PATH", path);
                }
                c.envs(env.iter().map(|(k, v)| (k, v)));
                c
            }
            Sandbox::Docker(d) => {
                let mut c = tokio::process::Command::new(&d.binary);
                c.args(["run", "--rm", "-i", "--name", name, "--network", &d.network]);
                c.args([
                    "--read-only",
                    "--tmpfs",
                    "/tmp:rw,size=512m",
                    "--tmpfs",
                    "/home/agent:rw,size=512m",
                ]);
                c.args(["--cap-drop", "ALL", "--security-opt", "no-new-privileges"]);
                c.args([
                    "--pids-limit",
                    &d.pids.to_string(),
                    "--memory",
                    &d.memory,
                    "--cpus",
                    &d.cpus,
                ]);
                c.arg("--user").arg(owner(workspace));
                c.arg("-v")
                    .arg(format!("{}:{SANDBOX_WORKDIR}", workspace.display()));
                c.args(["-w", SANDBOX_WORKDIR, "-e", "HOME=/home/agent"]);
                for (k, v) in env {
                    c.arg("-e").arg(format!("{k}={v}"));
                }
                c.arg(&d.image).args(argv);
                c.env_clear();
                for k in [
                    "PATH",
                    "DOCKER_HOST",
                    "DOCKER_CONFIG",
                    "XDG_RUNTIME_DIR",
                    "HOME",
                ] {
                    if let Ok(v) = std::env::var(k) {
                        c.env(k, v);
                    }
                }
                c
            }
            Sandbox::Bwrap(b) => {
                let mut c = tokio::process::Command::new("bwrap");
                c.args([
                    "--unshare-all",
                    "--share-net",
                    "--die-with-parent",
                    "--new-session",
                ]);
                for p in ["/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc", "/opt"] {
                    if Path::new(p).exists() {
                        c.args(["--ro-bind", p, p]);
                    }
                }
                for p in &b.ro_binds {
                    c.arg("--ro-bind").arg(p).arg(p);
                }
                c.args([
                    "--proc",
                    "/proc",
                    "--dev",
                    "/dev",
                    "--tmpfs",
                    "/tmp",
                    "--dir",
                    "/tmp/home",
                ]);
                c.arg("--bind").arg(workspace).arg(SANDBOX_WORKDIR);
                c.args([
                    "--chdir",
                    SANDBOX_WORKDIR,
                    "--clearenv",
                    "--setenv",
                    "HOME",
                    "/tmp/home",
                ]);
                if let Ok(path) = std::env::var("PATH") {
                    c.args(["--setenv", "PATH", &path]);
                }
                for (k, v) in env {
                    c.args(["--setenv", k, v]);
                }
                c.arg("--").args(argv);
                c
            }
        };
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        cmd
    }

    /// Stop a timed-out run. Killing the `docker` client doesn't stop the
    /// container, so kill it by name.
    pub async fn kill(&self, name: &str) {
        if let Sandbox::Docker(d) = self {
            let _ = tokio::process::Command::new(&d.binary)
                .args(["kill", name])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;
        }
    }
}

/// `uid:gid` of the workspace, so the container can write to the bind mount.
fn owner(path: &Path) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(m) = std::fs::metadata(path) {
            return format!("{}:{}", m.uid(), m.gid());
        }
    }
    let _ = path;
    "10001:10001".into()
}

/// Output of a sandboxed process.
#[derive(Debug, Clone)]
pub struct Output {
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// Most output kept from a process.
const MAX_OUTPUT: usize = 4 * 1024 * 1024;

/// Run a command with a timeout, keeping at most 4 MiB of each stream.
pub async fn run(
    sandbox: &Sandbox,
    mut cmd: tokio::process::Command,
    name: &str,
    timeout: std::time::Duration,
) -> std::io::Result<Output> {
    use tokio::io::AsyncReadExt;
    let mut child = cmd.spawn()?;
    let mut stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    let read_out = async {
        let mut buf = Vec::new();
        let _ = (&mut stdout)
            .take(MAX_OUTPUT as u64)
            .read_to_end(&mut buf)
            .await;
        buf
    };
    let read_err = async {
        let mut buf = Vec::new();
        let _ = (&mut stderr)
            .take(MAX_OUTPUT as u64)
            .read_to_end(&mut buf)
            .await;
        buf
    };
    let all = async {
        let (o, e) = tokio::join!(read_out, read_err);
        let status = child.wait().await;
        (o, e, status)
    };
    match tokio::time::timeout(timeout, all).await {
        Ok((o, e, status)) => Ok(Output {
            status: status?.code(),
            stdout: String::from_utf8_lossy(&o).into_owned(),
            stderr: String::from_utf8_lossy(&e).into_owned(),
            timed_out: false,
        }),
        Err(_) => {
            sandbox.kill(name).await;
            Ok(Output {
                status: None,
                stdout: String::new(),
                stderr: String::new(),
                timed_out: true,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docker_command_is_locked_down() {
        let s = Sandbox::Docker(DockerSandbox::default());
        let ws = tempfile::tempdir().unwrap();
        let cmd = s.command(
            ws.path(),
            &["claude".into(), "-p".into()],
            &[("ANTHROPIC_BASE_URL".into(), "http://gw".into())],
            "sa-1",
        );
        let args: Vec<String> = cmd
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let joined = args.join(" ");
        for needle in [
            "--rm",
            "--read-only",
            "--cap-drop ALL",
            "no-new-privileges",
            "--network skillsarena-sandbox",
            "--pids-limit 256",
            "ANTHROPIC_BASE_URL=http://gw",
            "skillsarena-agent:latest claude -p",
        ] {
            assert!(joined.contains(needle), "missing {needle} in {joined}");
        }
        // The host environment (where real API keys live) isn't passed through.
        assert!(!joined.contains("ANTHROPIC_API_KEY"));
    }

    #[tokio::test]
    async fn none_sandbox_runs_and_times_out() {
        let ws = tempfile::tempdir().unwrap();
        let s = Sandbox::None;
        let out = run(
            &s,
            s.command(
                ws.path(),
                &["sh".into(), "-c".into(), "echo hi; echo err >&2".into()],
                &[],
                "x",
            ),
            "x",
            std::time::Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert_eq!(out.stdout.trim(), "hi");
        assert_eq!(out.stderr.trim(), "err");
        assert_eq!(out.status, Some(0));
        let out = run(
            &s,
            s.command(ws.path(), &["sleep".into(), "5".into()], &[], "x"),
            "x",
            std::time::Duration::from_millis(200),
        )
        .await
        .unwrap();
        assert!(out.timed_out);
    }

    #[tokio::test]
    async fn none_sandbox_does_not_inherit_env() {
        // SAFETY-free check: a variable only the parent has must not leak.
        let ws = tempfile::tempdir().unwrap();
        let s = Sandbox::None;
        let out = run(
            &s,
            s.command(
                ws.path(),
                &[
                    "sh".into(),
                    "-c".into(),
                    "echo \"[$CARGO_PKG_NAME]\"".into(),
                ],
                &[],
                "x",
            ),
            "x",
            std::time::Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert_eq!(out.stdout.trim(), "[]");
    }
}
