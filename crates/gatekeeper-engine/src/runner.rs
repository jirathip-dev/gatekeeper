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

const TIED: &str = "({ read -r end; kill -KILL 0; } <&3 &) 3<&0; exec \"$@\" </dev/null";

fn grouped(call: &Call) -> Command {
    let mut args = ["-c", TIED, "sh", call.program].map(str::to_owned).to_vec();
    args.extend_from_slice(call.args);
    let mut command = command(&Call {
        program: "sh",
        args: &args,
        ..*call
    });
    command.stdin(Stdio::piped()).process_group(0);
    command
}

pub(crate) fn start(call: &Call, log: &File, deadline: Instant) -> Result<Ended> {
    let end = || log.try_clone().map_err(|e| Error(e.to_string()));
    let mut command = if call.group {
        grouped(call)
    } else {
        command(call)
    };
    command.stdout(end()?).stderr(end()?);
    let spawned = command.spawn();
    let mut child = spawned.map_err(|e| Error(format!("{}: {e}", call.program)))?;
    let tie = child.stdin.take();
    let ended = until(&mut child, deadline)?;
    let swept = call.group.then(|| sweep(child.id())).transpose();
    if ended == Ended::Timeout {
        stop(&mut child)?;
    }
    drop(tie);
    swept.map(|_| ended)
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

fn stop(child: &mut Child) -> Result<()> {
    child.kill().map_err(|e| Error(e.to_string()))?;
    child.wait().map_err(|e| Error(e.to_string()))?;
    Ok(())
}

fn sweep(group: u32) -> Result<()> {
    let line = format!("kill -KILL -{group}");
    let kill = || {
        let killed = Command::new("sh").args(["-c", &line]).output();
        killed.map_err(|e| Error(format!("{line}: {e}")))
    };
    while kill()?.status.success() && !only_zombies(group) {
        sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn only_zombies(group: u32) -> bool {
    let Ok(all) = std::fs::read_dir("/proc") else {
        return false;
    };
    let mut stats = all
        .flatten()
        .filter_map(|p| std::fs::read_to_string(p.path().join("stat")).ok());
    !stats.any(|stat| lives(&stat, &group.to_string()))
}

fn lives(stat: &str, group: &str) -> bool {
    let after = stat.rsplit_once(") ").map_or("", |(_, rest)| rest);
    let mut fields = after.split(' ');
    let state = fields.next();
    fields.nth(1) == Some(group) && !matches!(state, Some("Z" | "X"))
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
    fn a_zombie_or_a_process_of_another_group_does_not_keep_a_group_alive() {
        assert!(lives("12 (a) b) R 1 77 77 0", "77"));
        let others = ["12 (sh) Z 1 77 77 0", "12 (sh) S 77 78 77 0", ""];
        assert!(!others.iter().any(|stat| lives(stat, "77")));
    }

    fn within(ms: u64) -> Instant {
        Host.now() + Duration::from_millis(ms)
    }

    fn soon() -> Instant {
        within(30_000)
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
        let at = (dir.path(), &env[..], &args[..], false);
        let host: &dyn Programs = &Host;
        let line = "echo \"$SAID $1\"; echo err >&2; exit 3";
        let mut run = |line, by| host.shell(line, at, &mut log, by).expect("ran");
        assert_eq!(run(line, soon()), Ended::Exit(3));
        assert_eq!(run("kill -KILL $$", soon()), Ended::Exit(-1));
        assert_eq!(run("exec sleep 30", within(0)), Ended::Timeout);
        let want = format!(
            "$ sh -c {line} sh a b\nhi a b\nerr\n$ sh -c kill -KILL $$ sh a b\n\
             $ sh -c exec sleep 30 sh a b\nkilled: over five times the budget\n"
        );
        assert_eq!(dir.read("log"), Some(want));
    }

    #[test]
    fn a_whole_group_has_ended_after_an_exit_a_deadline_a_sweep_or_its_starter_s_end() {
        let dir = crate::testing::Dir::of("runner-cap", &[]);
        let log = File::create(dir.path().join("log")).expect("log");
        let args = |end: &str| {
            [
                "-c".to_owned(),
                format!("sleep 30 & echo $! > child; {end}"),
            ]
        };
        let (exits, waits) = (args("echo out; exit 4"), args("wait"));
        let call = |args| Call {
            program: "sh",
            args,
            cwd: dir.path(),
            env: &[],
            group: true,
        };
        for (args, by, want) in [
            (&exits, soon(), Ended::Exit(4)),
            (&waits, within(300), Ended::Timeout),
        ] {
            assert_eq!(start(&call(args), &log, by).expect("ran"), want);
            let child = dir.read("child").expect("child");
            let stat = ok("ps", &["-o", "stat=", "-p", child.trim()], dir.path());
            assert!(stat.map_or(true, |s| s.trim().starts_with('Z')), "{child}");
        }
        assert_eq!(dir.read("log").as_deref(), Some("out\n"));
        let ends: [fn(&mut Child); 2] =
            [|c| drop(c.stdin.take()), |c| sweep(c.id()).expect("swept")];
        for end in ends {
            let mut child = grouped(&call(&waits)).spawn().expect("sh");
            end(&mut child);
            assert_eq!(until(&mut child, soon()).expect("ended"), Ended::Exit(-1));
        }
    }

    #[test]
    fn a_failed_short_command_says_its_line_and_its_error() {
        let here = Path::new(".");
        assert_eq!(ok("sh", &["-c", "echo out"], here).expect("ok"), "out\n");
        let err = ok("sh", &["-c", "echo why >&2; exit 2"], here).expect_err("fails");
        assert_eq!(err.0, "sh -c echo why >&2; exit 2: why");
    }
}
