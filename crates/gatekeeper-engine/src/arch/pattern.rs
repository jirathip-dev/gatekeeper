use crate::text::in_word;
use std::iter::Peekable;
use std::str::Chars;

type Parsed<T> = Result<T, String>;

#[derive(Clone)]
enum Node {
    Char(char),
    Any,
    Class(Vec<(char, char)>, bool),
    Start,
    End,
    Word,
    Group(Vec<Vec<Node>>),
    Star(Box<Node>),
}

struct Cont<'a> {
    seq: &'a [Node],
    next: Option<&'a Cont<'a>>,
}

pub(crate) struct Pattern {
    top: [Node; 1],
    needles: Option<Vec<String>>,
    ci: bool,
}

impl Pattern {
    pub(crate) fn new(src: &str, ci: bool) -> Parsed<Self> {
        let src = fold(src, ci);
        let top = [Node::Group(alts(&mut src.chars().peekable(), false)?)];
        let needles = needles(&top);
        Ok(Self { top, needles, ci })
    }

    pub(crate) fn hits(&self, line: &str) -> bool {
        let line = fold(line, self.ci);
        let needles = self.needles.as_ref();
        if needles.is_some_and(|all| !all.iter().any(|n| line.contains(n.as_str()))) {
            return false;
        }
        let s: Vec<char> = line.chars().collect();
        (0..=s.len()).any(|p| go(&self.top, None, &s, p))
    }
}

fn fold(text: &str, ci: bool) -> String {
    if ci {
        text.to_lowercase()
    } else {
        text.to_owned()
    }
}

fn go(seq: &[Node], k: Option<&Cont>, line: &[char], at: usize) -> bool {
    let Some((node, rest)) = seq.split_first() else {
        return k.is_none_or(|c| go(c.seq, c.next, line, at));
    };
    match node {
        Node::Group(alts) => {
            let c = Cont { seq: rest, next: k };
            alts.iter().any(|a| go(a, Some(&c), line, at))
        }
        Node::Star(inner) => {
            let again = Cont { seq, next: k };
            go(std::slice::from_ref(inner.as_ref()), Some(&again), line, at)
                || go(rest, k, line, at)
        }
        n => step(n, line, at).is_some_and(|q| go(rest, k, line, q)),
    }
}

fn step(n: &Node, s: &[char], p: usize) -> Option<usize> {
    let at = s.get(p).copied();
    let word = |c: Option<&char>| c.is_some_and(|c| in_word(*c));
    let ok = match n {
        Node::Char(c) => at == Some(*c),
        Node::Any => at.is_some(),
        Node::Class(r, neg) => {
            at.is_some_and(|a| r.iter().any(|(lo, hi)| (*lo..=*hi).contains(&a)) != *neg)
        }
        Node::Start => return (p == 0).then_some(p),
        Node::End => return (p == s.len()).then_some(p),
        Node::Word => {
            let before = word(p.checked_sub(1).and_then(|i| s.get(i)));
            return (before != word(s.get(p))).then_some(p);
        }
        Node::Group(_) | Node::Star(_) => false,
    };
    ok.then_some(p + 1)
}

fn needles(seq: &[Node]) -> Option<Vec<String>> {
    let lit = |n: &Node| match n {
        Node::Char(c) => Some(*c),
        _ => None,
    };
    match seq.first()? {
        Node::Word | Node::Start => needles(seq.get(1..)?),
        Node::Char(_) => Some(vec![seq.iter().map_while(lit).collect()]),
        Node::Group(alts) => {
            let each: Option<Vec<_>> = alts.iter().map(|a| needles(a)).collect();
            Some(each?.concat())
        }
        _ => None,
    }
}

fn nullable(n: &Node) -> bool {
    match n {
        Node::Char(_) | Node::Any | Node::Class(..) => false,
        Node::Start | Node::End | Node::Word | Node::Star(_) => true,
        Node::Group(alts) => alts.iter().any(|a| a.iter().all(nullable)),
    }
}

fn repeat(c: char, seq: &mut Vec<Node>) -> Parsed<Node> {
    let Some(last) = seq.pop() else {
        return Err(format!("`{c}` repeats nothing"));
    };
    if c != '?' && nullable(&last) {
        return Err(format!("`{c}` repeats something that can match nothing"));
    }
    Ok(match c {
        '?' => Node::Group(vec![vec![last], vec![]]),
        '+' => {
            seq.push(last.clone());
            Node::Star(Box::new(last))
        }
        _ => Node::Star(Box::new(last)),
    })
}

fn alts(cs: &mut Peekable<Chars>, inner: bool) -> Parsed<Vec<Vec<Node>>> {
    let mut all = vec![sequence(cs)?];
    while cs.next_if_eq(&'|').is_some() {
        all.push(sequence(cs)?);
    }
    match cs.next() {
        None if inner => Err("an unclosed `(`".into()),
        Some(_) if !inner => Err("a `)` with no `(`".into()),
        _ => Ok(all),
    }
}

fn sequence(cs: &mut Peekable<Chars>) -> Parsed<Vec<Node>> {
    let mut seq = vec![];
    while let Some(c) = cs.next_if(|c| !matches!(c, '|' | ')')) {
        let node = match c {
            '(' => {
                if cs.next_if_eq(&'?').is_some() && cs.next() != Some(':') {
                    return Err("only `(?:` groups are supported".into());
                }
                Node::Group(alts(cs, true)?)
            }
            '[' => class(cs)?,
            '\\' => escape(cs.next())?,
            '.' => Node::Any,
            '^' => Node::Start,
            '$' => Node::End,
            '{' | '}' => return Err("counted repeats `{n}` are not supported".into()),
            '*' | '+' | '?' => repeat(c, &mut seq)?,
            c => Node::Char(c),
        };
        seq.push(node);
    }
    Ok(seq)
}

fn escape(c: Option<char>) -> Parsed<Node> {
    let set = |r: &[(char, char)]| Ok(Node::Class(r.to_vec(), false));
    match c {
        Some('b') => Ok(Node::Word),
        Some('d') => set(&[('0', '9')]),
        Some('w') => set(&[('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')]),
        Some('s') => set(&[(' ', ' '), ('\t', '\r')]),
        Some('n') => Ok(Node::Char('\n')),
        Some('t') => Ok(Node::Char('\t')),
        Some(c) if c.is_ascii_punctuation() => Ok(Node::Char(c)),
        Some(c) => Err(format!("`\\{c}` is not supported")),
        None => Err("a trailing `\\`".into()),
    }
}

fn class(cs: &mut Peekable<Chars>) -> Parsed<Node> {
    let neg = cs.next_if_eq(&'^').is_some();
    let mut r = vec![];
    loop {
        let c = match cs.next() {
            None => return Err("an unclosed `[`".into()),
            Some(']') if !r.is_empty() => return Ok(Node::Class(r, neg)),
            Some('\\') => match escape(cs.next())? {
                Node::Class(set, _) => {
                    r.extend(set);
                    continue;
                }
                Node::Char(c) => c,
                _ => return Err("`\\b` is not supported".into()),
            },
            Some(c) => c,
        };
        let mut ahead = cs.clone();
        if ahead.next() == Some('-') && ahead.peek().is_some_and(|x| *x != ']') {
            cs.next();
            let hi = cs.next().unwrap_or(c);
            if hi < c {
                return Err(format!("the range `{c}-{hi}` runs backwards"));
            }
            r.push((c, hi));
        } else {
            r.push((c, c));
        }
    }
}

#[cfg(test)]
mod tests;
