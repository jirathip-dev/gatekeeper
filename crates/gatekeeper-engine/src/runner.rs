use crate::programs::Call;
use crate::{Error, Result};
use std::fs::File;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub(crate) type Env = [(String, String)];

/// How a started process ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Exit(i32),
    Timeout,
}

fn command(call: &Call) -> Command {
    let mut command = Command::new(call.program);
    command.args(call.args).current_dir(call.cwd);
    command.envs(call.env.iter().map(|(k, v)| (k, v)));
    command.stdin(Stdio::null());
    command
}

pub(crate) fn start(call: &Call, log: &File, deadline: Instant) -> Result<Ended> {
    let end = || log.try_clone().map_err(|e| Error(e.to_string()));
    let mut command = command(call);
    command.stdout(end()?).stderr(end()?);
    if call.group {
        command.process_group(0);
    }
    let spawned = command.spawn();
    let mut child = spawned.map_err(|e| Error(format!("{}: {e}", call.program)))?;
    let ended = until(&mut child, deadline)?;
    if ended == Ended::Timeout {
        let group = format!("-{}", child.id());
        let mut kill = Command::new("kill");
        let kill = call.group.then(|| kill.args(["-KILL", "--", &group]));
        stop(&mut child, kill)?;
    }
    Ok(ended)
}

pub(crate) fn output(call: &Call) -> Result<Output> {
    let out = command(call).output();
    out.map_err(|e| Error(format!("{}: {e}", call.program)))
}

fn until(child: &mut Child, deadline: Instant) -> Result<Ended> {
    let mut pause = Duration::from_millis(1);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| Error(e.to_string()))? {
            return Ok(Ended::Exit(status.code().unwrap_or(-1)));
        }
        if Instant::now() >= deadline {
            return Ok(Ended::Timeout);
        }
        sleep(pause);
        pause = pause.saturating_mul(2).min(Duration::from_millis(50));
    }
}

fn stop(child: &mut Child, group_kill: Option<&mut Command>) -> Result<()> {
    let group_killed = group_kill.map(Command::status).transpose();
    child.kill().map_err(|e| Error(e.to_string()))?;
    child.wait().map_err(|e| Error(e.to_string()))?;
    group_killed.map_err(|e| Error(format!("kill -{}: {e}", child.id())))?;
    Ok(())
}

pub(crate) fn attached(program: &str, args: &[String], cwd: &Path) -> Result<i32> {
    let status = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|e| Error(format!("{program}: {e}")))?;
    Ok(status.code().unwrap_or(-1))
}

pub(crate) fn ok(program: &str, args: &[&str], cwd: &Path) -> Result<String> {
    let all: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let out = output(&Call {
        program,
        args: &all,
        cwd,
        env: &[],
        group: false,
    })?;
    passed(program, args, &out)
}

pub(crate) fn passed(program: &str, args: &[&str], out: &Output) -> Result<String> {
    if out.status.success() {
        return Ok(stdout(out));
    }
    Err(Error(format!(
        "{program} {}: {}",
        args.join(" "),
        stderr(out)
    )))
}

pub(crate) fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub(crate) fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).trim().to_owned()
}

pub(crate) fn said(out: &Output) -> String {
    stdout(out) + &String::from_utf8_lossy(&out.stderr)
}

pub(crate) fn last_line(text: &str) -> Option<&str> {
    let last = text.lines().rev().find(|l| !l.trim().is_empty());
    last.map(str::trim)
}

pub(crate) fn failed(name: &str, out: &Output) -> Error {
    Error(format!("{name} exited {}: {}", out.status, stderr(out)))
}

pub(crate) fn found(name: &str, out: &Output, findings: Vec<String>) -> Result<Vec<String>> {
    if findings.is_empty() && !out.status.success() {
        return Err(failed(name, out));
    }
    Ok(findings)
}

pub(crate) fn report(name: &str, out: &Output) -> Result<serde_json::Value> {
    serde_json::from_slice(&out.stdout)
        .map_err(|e| Error(format!("{name} printed no report ({e}): {}", stderr(out))))
}

pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String> {
    ok(
        "git",
        &[&["-c", "core.quotePath=false"], args].concat(),
        root,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs::{Host, Programs};

    #[test]
    fn a_child_is_stopped_and_waited_for_when_the_group_kill_cannot_start() {
        let mut child = Command::new("cat")
            .stdin(Stdio::piped())
            .spawn()
            .expect("cat");
        let err = stop(&mut child, Some(&mut Command::new("/no/such/kill"))).unwrap_err();
        assert!(err.0.starts_with("kill -"), "{}", err.0);
        let ended = child.try_wait().expect("try_wait");
        assert!(ended.is_some_and(|s| !s.success()), "{ended:?}");
    }

    fn within(limit: Duration) -> Instant {
        Host.now() + limit
    }

    fn soon() -> Instant {
        within(Duration::from_secs(30))
    }

    #[test]
    fn an_attached_program_s_exit_code_is_told_and_a_killed_one_s_is_minus_one() {
        let here = Path::new(".");
        let code = |line: &str| attached("sh", &["-c".to_owned(), line.to_owned()], here);
        for (line, want) in [("exit 0", 0), ("exit 7", 7), ("kill -KILL $$", -1)] {
            assert_eq!(code(line).expect(line), want, "{line}");
        }
        assert!(attached("/no/such/program", &[], here).is_err());
    }

    #[test]
    fn a_step_s_line_output_and_end_are_logged() {
        let dir = crate::testing::Dir::of("runner-log", &[]);
        let path = dir.path().join("log");
        let mut log = File::create(&path).expect("log");
        let env = [("SAID".to_owned(), "hi".to_owned())];
        let args = ["a b".to_owned()];
        let at = (dir.path(), &env[..], &args[..]);
        let host: &dyn Programs = &Host;
        let line = "echo \"$SAID $1\"; echo err >&2; exit 3";
        let ended = host.shell(line, at, &mut log, soon()).expect("ran");
        assert_eq!(ended, Ended::Exit(3));
        let ended = host
            .shell("kill -KILL $$", at, &mut log, soon())
            .expect("ran");
        assert_eq!(ended, Ended::Exit(-1));
        let ended = host
            .shell("exec sleep 30", at, &mut log, within(Duration::ZERO))
            .expect("ran");
        assert_eq!(ended, Ended::Timeout);
        let want = format!(
            "$ sh -c {line} sh a b\nhi a b\nerr\n$ sh -c kill -KILL $$ sh a b\n\
             $ sh -c exec sleep 30 sh a b\nkilled: over five times the budget\n"
        );
        assert_eq!(dir.read("log"), Some(want));
    }

    #[test]
    fn a_capped_program_s_whole_group_ends_at_its_deadline() {
        let dir = crate::testing::Dir::of("runner-cap", &[]);
        let run = |line: &str, deadline: Instant| {
            let args = ["-c".to_owned(), line.to_owned()];
            let call = Call {
                program: "sh",
                args: &args,
                cwd: dir.path(),
                env: &[],
                group: true,
            };
            let log = File::create(dir.path().join("log")).expect("log");
            start(&call, &log, deadline).expect("ran")
        };
        assert_eq!(run("echo out; exit 4", soon()), Ended::Exit(4));
        assert_eq!(dir.read("log").as_deref(), Some("out\n"));
        let past = within(Duration::from_millis(300));
        let line = "sleep 30 & echo $! > child; wait";
        assert_eq!(run(line, past), Ended::Timeout);
        let child = dir.read("child").expect("child");
        let alive = || ok("ps", &["-o", "stat=", "-p", child.trim()], dir.path());
        let gone = (0..200).any(|_| {
            sleep(Duration::from_millis(10));
            alive().map_or(true, |stat| stat.trim().starts_with('Z'))
        });
        assert!(gone, "{child}");
    }

    #[test]
    fn a_failed_short_command_says_its_line_and_its_error() {
        let here = Path::new(".");
        assert_eq!(ok("sh", &["-c", "echo out"], here).expect("ok"), "out\n");
        let err = ok("sh", &["-c", "echo why >&2; exit 2"], here).expect_err("fails");
        assert_eq!(err.0, "sh -c echo why >&2; exit 2: why");
    }
}
