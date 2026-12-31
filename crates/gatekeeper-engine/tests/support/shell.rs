use gatekeeper_engine::Result;
use gatekeeper_engine::programs::{Call, Ended, Host, Programs};
use std::collections::BTreeMap;
use std::fs;
use std::fs::File;
use std::io::Write as _;
use std::iter::Peekable;
use std::os::unix::process::ExitStatusExt as _;
use std::path::Path;
use std::process::{ExitStatus, Output};
use std::str::Chars;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// A program a test stands in for: its arguments, its folder and its environment, to an exit code and what it prints.
pub type Fake = fn(&[String], &Path, &BTreeMap<String, String>) -> (i32, String);

/// Runs a line of plain shell in this process, and any other line or program on the host.
#[derive(Clone, Default)]
pub struct Shell {
    pub fakes: Vec<(&'static str, Fake)>,
    pub env: Vec<(String, String)>,
    pub slept: Arc<AtomicU64>,
    /// The longest a line runs on the host.
    pub cap: Option<Duration>,
}

/// The code of a [`Fake`] that runs into its deadline.
pub const TIMEOUT: i32 = i32::MIN;

#[derive(Clone)]
enum Part {
    Text(String),
    Var(String, bool),
    All,
}

type Word = Vec<Part>;

#[derive(Clone, Copy, PartialEq)]
enum After {
    Always,
    Passed,
    Failed,
}

#[derive(Clone)]
enum Command {
    Words(Vec<(String, Word)>, Vec<Word>, Vec<(char, Word)>),
    For(String, Vec<Word>, Vec<(After, Command)>),
}

enum Token {
    Word(Word),
    Op(&'static str),
}

const BUILT_IN: [&str; 17] = [
    ":", "[", "cat", "cp", "echo", "exit", "false", "mkdir", "printf", "rm", "seq", "sh", "sleep",
    "test", "touch", "true", "uname",
];

fn var(chars: &mut Peekable<Chars>, quoted: bool) -> Option<Part> {
    if chars.next_if(|c| *c == '@').is_some() {
        return quoted.then_some(Part::All);
    }
    let braces = chars.next_if(|c| *c == '{').is_some();
    let mut name = String::new();
    while let Some(c) = chars.next_if(|c| c.is_ascii_alphanumeric() || *c == '_') {
        name.push(c);
    }
    let closed = !braces || chars.next() == Some('}');
    (closed && !name.is_empty()).then_some(Part::Var(name, quoted))
}

fn quoted(chars: &mut Peekable<Chars>) -> Option<Word> {
    let (mut word, mut text) = (Vec::new(), String::new());
    loop {
        match chars.next()? {
            '"' => break,
            '`' => return None,
            '$' => {
                word.push(Part::Text(std::mem::take(&mut text)));
                word.push(var(chars, true)?);
            }
            '\\' => match chars.next()? {
                c @ ('"' | '\\' | '$') => text.push(c),
                c => text.extend(['\\', c]),
            },
            c => text.push(c),
        }
    }
    word.push(Part::Text(text));
    Some(word)
}

fn word(chars: &mut Peekable<Chars>) -> Option<Word> {
    let mut word = Vec::new();
    while let Some(c) = chars.next_if(|c| !" \t\n;&|><".contains(*c)) {
        match c {
            '\'' => {
                let mut text = String::new();
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => text.push(c),
                    }
                }
                word.push(Part::Text(text));
            }
            '"' => word.extend(quoted(chars)?),
            '$' => word.push(var(chars, false)?),
            '\\' => word.push(Part::Text(chars.next()?.to_string())),
            '`' | '*' | '?' | '(' | ')' | '~' | '#' => return None,
            c => word.push(Part::Text(c.to_string())),
        }
    }
    Some(word)
}

fn tokens(line: &str) -> Option<Vec<Token>> {
    let (mut chars, mut out) = (line.chars().peekable(), Vec::new());
    while let Some(c) = chars.peek().copied() {
        let two = |chars: &mut Peekable<Chars>| {
            chars.next();
            chars.next_if_eq(&c).is_some()
        };
        out.push(match c {
            ' ' | '\t' => {
                chars.next();
                continue;
            }
            ';' | '\n' => {
                chars.next();
                Token::Op(";")
            }
            '&' if two(&mut chars) => Token::Op("&&"),
            '|' if two(&mut chars) => Token::Op("||"),
            '>' => Token::Op(if two(&mut chars) { ">>" } else { ">" }),
            '&' | '|' | '<' => return None,
            _ => Token::Word(word(&mut chars)?),
        });
    }
    Some(out)
}

fn plain(word: &Word) -> Option<String> {
    let text = word.iter().map(|p| match p {
        Part::Text(t) => Some(t.as_str()),
        _ => None,
    });
    text.collect()
}

impl Shell {
    fn list(&self, tokens: &mut Peekable<std::vec::IntoIter<Token>>, cwd: &Path) -> Option<Script> {
        let (mut out, mut after) = (Vec::new(), After::Always);
        loop {
            while matches!(tokens.peek(), Some(Token::Op(";"))) {
                tokens.next();
            }
            let Some(Token::Word(first)) = tokens.peek() else {
                return tokens.peek().is_none().then_some(out);
            };
            match plain(first).as_deref() {
                Some("done") => return Some(out),
                Some("for") => {
                    tokens.next();
                    out.push((after, self.each(tokens, cwd)?));
                }
                _ => out.push((after, self.simple(tokens, cwd)?)),
            }
            after = match tokens.next() {
                None => return Some(out),
                Some(Token::Op(";")) => After::Always,
                Some(Token::Op("&&")) => After::Passed,
                Some(Token::Op("||")) => After::Failed,
                Some(_) => return None,
            };
        }
    }

    fn each(
        &self,
        tokens: &mut Peekable<std::vec::IntoIter<Token>>,
        cwd: &Path,
    ) -> Option<Command> {
        let mut next = || match tokens.next() {
            Some(Token::Word(w)) => Some(w),
            _ => None,
        };
        let name = plain(&next()?)?;
        (plain(&next()?)? == "in").then_some(())?;
        let over: Vec<Word> = std::iter::from_fn(&mut next).collect();
        (plain(&next()?)? == "do").then_some(())?;
        let body = self.list(tokens, cwd)?;
        tokens.next();
        Some(Command::For(name, over, body))
    }

    fn simple(
        &self,
        tokens: &mut Peekable<std::vec::IntoIter<Token>>,
        cwd: &Path,
    ) -> Option<Command> {
        let (mut sets, mut words, mut to) = (Vec::new(), Vec::new(), Vec::new());
        while let Some(token) =
            tokens.next_if(|t| matches!(t, Token::Word(_) | Token::Op(">" | ">>")))
        {
            match token {
                Token::Word(w) => words.push(w),
                Token::Op(op) => {
                    let Some(Token::Word(file)) = tokens.next() else {
                        return None;
                    };
                    to.push((if op == ">" { '>' } else { '+' }, file));
                }
            }
        }
        while let Some((name, value)) = words.first().and_then(assigned) {
            words.remove(0);
            sets.push((name, value));
        }
        let name = plain(words.first()?)?;
        let args: Vec<Option<String>> = words.iter().skip(1).map(plain).collect();
        let known = match (name.as_str(), &args[..]) {
            ("sh", [Some(file), ..]) => self.fake(&name, file) || self.script(file, cwd).is_some(),
            ("sh", _) => false,
            _ => BUILT_IN.contains(&name.as_str()) || self.fakes.iter().any(|(n, _)| *n == name),
        };
        known.then_some(Command::Words(sets, words, to))
    }

    fn fake(&self, name: &str, file: &str) -> bool {
        name == "sh" && self.fakes.iter().any(|(n, _)| *n == file)
    }

    fn script(&self, file: &str, cwd: &Path) -> Option<Script> {
        let text = fs::read_to_string(cwd.join(file)).ok()?;
        self.read(text.strip_prefix("#!/bin/sh\n").unwrap_or(&text), cwd)
    }

    fn read(&self, line: &str, cwd: &Path) -> Option<Script> {
        self.list(&mut tokens(line)?.into_iter().peekable(), cwd)
    }
}

type Script = Vec<(After, Command)>;

fn assigned(word: &Word) -> Option<(String, Word)> {
    let split = word
        .iter()
        .position(|p| matches!(p, Part::Text(t) if t == "="))?;
    let name = plain(&word[..split].to_vec())?;
    let ok = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    ok.then(|| (name, word[split + 1..].to_vec()))
}

struct Run<'a> {
    shell: &'a Shell,
    cwd: &'a Path,
    vars: BTreeMap<String, String>,
    args: Vec<String>,
    deadline: Instant,
    out: String,
    err: String,
    both: String,
    ended: Option<Ended>,
}

fn format(pattern: &str, args: &[String]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    loop {
        let (mut chars, before) = (pattern.chars(), args.len());
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(c) => out.push(c),
                    None => out.push('\\'),
                },
                '%' => match chars.next() {
                    Some('%') => out.push('%'),
                    _ => out.push_str(args.next().map_or("", |a| a)),
                },
                c => out.push(c),
            }
        }
        if args.len() == 0 || args.len() == before {
            return out;
        }
    }
}

fn holds(cwd: &Path, args: &[&str]) -> bool {
    match args {
        ["!", rest @ ..] => !holds(cwd, rest),
        ["-e", path] => cwd.join(path).exists(),
        ["-f", path] => cwd.join(path).is_file(),
        ["-d", path] => cwd.join(path).is_dir(),
        ["-n", text] | [text] => !text.is_empty(),
        ["-z", text] => text.is_empty(),
        [a, "=", b] => a == b,
        [a, "!=", b] => a != b,
        _ => panic!("test {args:?}: the stand-in shell has no such test"),
    }
}

impl Run<'_> {
    fn words(&self, word: &Word) -> Vec<String> {
        let mut all = vec![String::new()];
        let all_args = word.iter().any(|p| matches!(p, Part::All));
        let text = |p: &Part| matches!(p, Part::Text(t) if !all_args || !t.is_empty());
        let mut any = word.iter().any(text);
        let push = |all: &mut Vec<String>, text: &str| {
            all.last_mut().expect("a word").push_str(text);
        };
        for part in word {
            match part {
                Part::Text(t) => push(&mut all, t),
                Part::All => {
                    for (i, arg) in self.args.iter().skip(1).enumerate() {
                        if i > 0 {
                            all.push(String::new());
                        }
                        push(&mut all, arg);
                        any = true;
                    }
                }
                Part::Var(name, quoted) => {
                    let nth = name.parse().ok().and_then(|n: usize| self.args.get(n));
                    let text = nth.or_else(|| self.vars.get(name)).map_or("", |v| v);
                    if *quoted {
                        push(&mut all, text);
                        any = true;
                        continue;
                    }
                    for (i, piece) in text.split_whitespace().enumerate() {
                        if i > 0 {
                            all.push(String::new());
                        }
                        push(&mut all, piece);
                        any = true;
                    }
                }
            }
        }
        if any { all } else { Vec::new() }
    }

    fn one(&self, word: &Word) -> String {
        self.words(word).join(" ")
    }

    fn say(&mut self, text: &str) {
        self.out.push_str(text);
        self.both.push_str(text);
    }

    fn complain(&mut self, text: &str) {
        self.err.push_str(text);
        self.both.push_str(text);
    }

    fn list(&mut self, script: &Script) -> i32 {
        let mut code = 0;
        for (after, command) in script {
            let skip = match after {
                After::Always => false,
                After::Passed => code != 0,
                After::Failed => code == 0,
            };
            if skip {
                continue;
            }
            code = match command {
                Command::For(name, over, body) => {
                    let over: Vec<String> = over.iter().flat_map(|w| self.words(w)).collect();
                    let mut code = 0;
                    for value in over {
                        self.vars.insert(name.clone(), value);
                        code = self.list(body);
                        if self.ended.is_some() {
                            break;
                        }
                    }
                    code
                }
                Command::Words(sets, words, to) => self.command(sets, words, to),
            };
            if self.ended.is_some() {
                break;
            }
        }
        code
    }

    fn command(&mut self, sets: &[(String, Word)], words: &[Word], to: &[(char, Word)]) -> i32 {
        let words: Vec<String> = words.iter().flat_map(|w| self.words(w)).collect();
        let mut env = self.vars.clone();
        for (name, value) in sets {
            env.insert(name.clone(), self.one(value));
        }
        let (out, both) = (self.out.len(), self.both.len());
        let code = self.program(&words, &env);
        for (how, file) in to {
            let said = self.out.split_off(out);
            self.both.truncate(both);
            let path = self.cwd.join(self.one(file));
            let mut open = File::options();
            let open = open.create(true).append(*how == '+').write(true);
            let Ok(mut file) = open.truncate(*how == '>').open(&path) else {
                self.complain(&format!("sh: {}: cannot create\n", path.display()));
                return 1;
            };
            file.write_all(said.as_bytes()).expect("written");
        }
        code
    }

    fn faked(
        &mut self,
        name: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
    ) -> Option<i32> {
        let shell = self.shell;
        let named = |n: &str| shell.fakes.iter().find(|(f, _)| *f == n);
        let fake = match args.first() {
            Some(file) if name == "sh" => named(file).map(|f| (f, &args[1..])),
            _ => named(name).map(|f| (f, args)),
        };
        if let Some(((_, fake), args)) = fake {
            let (code, said) = fake(args, self.cwd, env);
            if code == 0 {
                self.say(&said);
            } else {
                self.complain(&said);
            }
            if code == TIMEOUT {
                self.ended = Some(Ended::Timeout);
            }
            return Some(code);
        }
        None
    }

    fn program(&mut self, words: &[String], env: &BTreeMap<String, String>) -> i32 {
        let (name, args) = words.split_first().expect("a command");
        let shell = self.shell;
        if let Some(code) = self.faked(name, args, env) {
            return code;
        }
        let texts: Vec<&str> = args.iter().map(String::as_str).collect();
        match (name.as_str(), &texts[..]) {
            ("true" | ":", _) => 0,
            ("false", _) => 1,
            ("exit", code) => {
                let code = code.first().map_or(0, |c| c.parse().expect("a code"));
                self.ended = Some(Ended::Exit(code));
                code
            }
            ("echo", _) => {
                self.say(&(args.join(" ") + "\n"));
                0
            }
            ("printf", [pattern, ..]) => {
                self.say(&format(pattern, &args[1..]));
                0
            }
            ("test", rest) | ("[", [rest @ .., "]"]) => i32::from(!holds(self.cwd, rest)),
            ("sh", [file, ..]) => {
                let script = shell.script(file, self.cwd).expect("read before");
                let args = std::mem::replace(&mut self.args, args.to_vec());
                let code = self.list(&script);
                self.args = args;
                self.ended = self.ended.take().filter(|e| *e == Ended::Timeout);
                code
            }
            ("sleep", [secs]) => {
                let secs = Duration::from_secs_f64(secs.parse().expect("seconds"));
                let left = self.deadline.saturating_duration_since(shell.now());
                let ms = u64::try_from(secs.min(left).as_millis()).expect("a short sleep");
                shell.slept.fetch_add(ms, Ordering::Relaxed);
                if secs > left {
                    self.ended = Some(Ended::Timeout);
                }
                0
            }
            ("seq", ["-f", pattern, last]) => {
                for n in 1..=last.parse::<u32>().expect("a number") {
                    self.say(&(pattern.replace("%g", &n.to_string()) + "\n"));
                }
                0
            }
            ("uname", _) => {
                self.say("Stand-in 1.0\n");
                0
            }
            _ => self.file(name, &texts),
        }
    }

    fn file(&mut self, name: &str, args: &[&str]) -> i32 {
        let at = |p: &str| self.cwd.join(p);
        let done = match (name, args) {
            ("cat", files) => {
                let texts: std::io::Result<Vec<String>> =
                    files.iter().map(|f| fs::read_to_string(at(f))).collect();
                texts.map(|t| self.say(&t.concat()))
            }
            ("mkdir", ["-p", dirs @ ..]) => dirs.iter().try_for_each(|d| fs::create_dir_all(at(d))),
            ("mkdir", [dir]) => fs::create_dir(at(dir)),
            ("touch", files) => files.iter().try_for_each(|f| {
                let open = File::options().create(true).append(true).open(at(f));
                open.map(drop)
            }),
            ("rm", [_flag @ ("-f" | "-rf"), paths @ ..]) => paths.iter().try_for_each(|p| {
                let gone = if at(p).is_dir() {
                    fs::remove_dir_all(at(p))
                } else {
                    fs::remove_file(at(p))
                };
                gone.or_else(|e| match e.kind() {
                    std::io::ErrorKind::NotFound => Ok(()),
                    _ => Err(e),
                })
            }),
            ("rm", [file]) => fs::remove_file(at(file)),
            ("cp", [from, to]) => {
                let to = if at(to).is_dir() {
                    at(to).join(Path::new(from).file_name().expect("a name"))
                } else {
                    at(to)
                };
                fs::read(at(from)).and_then(|bytes| fs::write(to, bytes))
            }
            _ => panic!("{name} {args:?}: the stand-in shell has no such command"),
        };
        if done.is_err() {
            let file = args.last().unwrap_or(&"");
            self.complain(&format!("{name}: {file}: No such file or directory\n"));
        }
        i32::from(done.is_err())
    }
}

struct Said {
    ended: Ended,
    out: String,
    err: String,
    both: String,
}

impl Shell {
    /// Whether the line runs in this process and not on the host.
    #[allow(dead_code, reason = "one of the two harnesses asks")]
    pub fn knows(&self, line: &str, cwd: &Path) -> bool {
        self.read(line, cwd).is_some()
    }

    fn seen(&self, call: &Call) -> Vec<(String, String)> {
        self.env.iter().chain(call.env).cloned().collect()
    }

    fn run(&self, call: &Call, deadline: Instant) -> Option<Said> {
        let name = call.program.rsplit('/').next()?;
        let (script, args) = match call.args {
            [c, line, args @ ..] if call.program == "sh" && c == "-c" => {
                (self.read(line, call.cwd)?, args.to_vec())
            }
            args if self.fakes.iter().any(|(n, _)| *n == name) => {
                let words = std::iter::once(name).chain(args.iter().map(String::as_str));
                let words = words.map(|w| vec![Part::Text(w.to_owned())]);
                let command = Command::Words(Vec::new(), words.collect(), Vec::new());
                (vec![(After::Always, command)], Vec::new())
            }
            args => {
                let text = fs::read_to_string(call.program).ok()?;
                let script = self.read(text.strip_prefix("#!/bin/sh\n")?, call.cwd)?;
                let mut all = vec![call.program.to_owned()];
                all.extend_from_slice(args);
                (script, all)
            }
        };
        let mut run = Run {
            shell: self,
            cwd: call.cwd,
            vars: std::env::vars().chain(call.env.iter().cloned()).collect(),
            args,
            deadline,
            out: String::new(),
            err: String::new(),
            both: String::new(),
            ended: None,
        };
        let code = run.list(&script);
        Some(Said {
            ended: run.ended.unwrap_or(Ended::Exit(code)),
            out: run.out,
            err: run.err,
            both: run.both,
        })
    }
}

impl Programs for Shell {
    fn now(&self) -> Instant {
        Host.now() + Duration::from_millis(self.slept.load(Ordering::Relaxed))
    }

    fn start(&self, call: &Call, log: &mut File, deadline: Instant) -> Result<Ended> {
        let call = &Call {
            env: &self.seen(call),
            ..*call
        };
        let Some(said) = self.run(call, deadline) else {
            let cap = self.cap.map(|cap| Host.now() + cap);
            return Host.start(call, log, cap.unwrap_or(deadline));
        };
        log.write_all(said.both.as_bytes()).expect("the log");
        Ok(said.ended)
    }

    fn output(&self, call: &Call) -> Result<Output> {
        let hour = self.now() + Duration::from_hours(1);
        let call = &Call {
            env: &self.seen(call),
            ..*call
        };
        let Some(said) = self.run(call, hour) else {
            return Host.output(call);
        };
        let Ended::Exit(code) = said.ended else {
            panic!("no deadline")
        };
        Ok(Output {
            status: ExitStatus::from_raw(code << 8),
            stdout: said.out.into_bytes(),
            stderr: said.err.into_bytes(),
        })
    }
}
