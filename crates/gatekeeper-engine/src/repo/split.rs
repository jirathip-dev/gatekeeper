use std::collections::BTreeMap;
use std::ops::{Range, RangeInclusive};

type Lines<'a> = [&'a str];

const EDGE: usize = 2;

struct Marks<'a> {
    old: Vec<(usize, &'a str)>,
    new: Vec<(usize, &'a str)>,
    gone: Vec<bool>,
    made: Vec<bool>,
}

fn mark(marks: &mut [bool], at: impl Iterator<Item = usize>) {
    for i in at {
        if let Some(m) = marks.get_mut(i) {
            *m = true;
        }
    }
}

fn root(mut n: usize) -> usize {
    let mut root = 1;
    while n > 0 {
        root *= 2;
        n /= 4;
    }
    root.min(1024)
}

#[derive(Clone, Copy, PartialEq)]
enum Met {
    Never,
    Some,
    Often,
}

fn crowded<'a>(each: impl Iterator<Item = &'a Met>) -> (usize, usize) {
    let (mut never, mut often) = (0, 1);
    for met in each {
        match met {
            Met::Never => never += 1,
            Met::Often => often += 1,
            Met::Some => break,
        }
    }
    (never, often)
}

fn kept<'a>(lines: &Lines<'a>, trimmed: Range<usize>, other: &Lines) -> Vec<(usize, &'a str)> {
    let mut counts = BTreeMap::<&str, usize>::new();
    for line in other {
        *counts.entry(line).or_default() += 1;
    }
    let most = root(lines.len());
    let part = lines.get(trimmed.clone()).unwrap_or_default();
    let met = part.iter().map(|l| match counts.get(l) {
        None => Met::Never,
        Some(n) if *n >= most => Met::Often,
        Some(_) => Met::Some,
    });
    let met: Vec<Met> = met.collect();
    let stays = |i: usize| match met.get(i) {
        Some(Met::Some) => true,
        Some(Met::Often) => {
            let (above, near) = crowded(met.iter().take(i).rev());
            let (below, far) = crowded(met.iter().skip(i + 1));
            let often = near + far;
            above == 0 || below == 0 || often * 4 >= often + above + below
        }
        _ => false,
    };
    let each = trimmed.zip(part).enumerate();
    each.filter(|(i, _)| stays(*i))
        .map(|(_, (at, line))| (at, *line))
        .collect()
}

pub(super) fn marked(old: &Lines, new: &Lines) -> (Vec<bool>, Vec<bool>) {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let most = old.len().min(new.len()) - head;
    let ends = old.iter().rev().zip(new.iter().rev()).take(most);
    let tail = ends.take_while(|(a, b)| a == b).count();
    let (olds, news) = (head..old.len() - tail, head..new.len() - tail);
    let (keep, take) = (kept(old, olds.clone(), new), kept(new, news.clone(), old));
    let spare = |all: Range<usize>, kept: &[(usize, &str)]| {
        let kept: Vec<usize> = kept.iter().map(|(i, _)| *i).collect();
        all.filter(move |i| kept.binary_search(i).is_err())
    };
    let (mut gone, mut made) = (vec![false; old.len()], vec![false; new.len()]);
    mark(&mut gone, spare(olds, &keep));
    mark(&mut made, spare(news, &take));
    let all = (EDGE..EDGE + keep.len(), EDGE..EDGE + take.len());
    let edged = |side| [vec![(usize::MAX, ""); EDGE], side].concat();
    let mut marks = Marks {
        old: edged(keep),
        new: edged(take),
        gone,
        made,
    };
    marks.compare(all.0, all.1);
    (marks.gone, marks.made)
}

fn wider(reach: &RangeInclusive<usize>, low: usize, high: usize) -> RangeInclusive<usize> {
    let (first, last) = (*reach.start(), *reach.end());
    let first = if first > low { first - 1 } else { first + 1 };
    first..=if last < high { last + 1 } else { last - 1 }
}

impl Marks<'_> {
    fn same(&self, x: usize, y: usize) -> bool {
        let (old, new) = (self.old.get(x), self.new.get(y));
        old.zip(new).is_some_and(|(a, b)| a.1 == b.1)
    }

    fn compare(&mut self, mut xs: Range<usize>, mut ys: Range<usize>) {
        while xs.start < xs.end && ys.start < ys.end && self.same(xs.start, ys.start) {
            (xs.start, ys.start) = (xs.start + 1, ys.start + 1);
        }
        while xs.start < xs.end && ys.start < ys.end && self.same(xs.end - 1, ys.end - 1) {
            (xs.end, ys.end) = (xs.end - 1, ys.end - 1);
        }
        if xs.is_empty() {
            let made = self.new.get(ys).unwrap_or_default();
            mark(&mut self.made, made.iter().map(|(i, _)| *i));
        } else if ys.is_empty() {
            let gone = self.old.get(xs).unwrap_or_default();
            mark(&mut self.gone, gone.iter().map(|(i, _)| *i));
        } else {
            let (x, y) = self.middle(&xs, &ys);
            self.compare(xs.start..x, ys.start..y);
            self.compare(x..xs.end, y..ys.end);
        }
    }

    fn middle(&self, xs: &Range<usize>, ys: &Range<usize>) -> (usize, usize) {
        let zero = self.new.len() + 2;
        let (low, high) = (xs.start + zero - ys.end, xs.end + zero - ys.start);
        let (ahead, behind) = (xs.start + zero - ys.start, xs.end + zero - ys.end);
        let odd = ahead.abs_diff(behind) % 2 == 1;
        let mut down = BTreeMap::from([(ahead, xs.start)]);
        let mut up = BTreeMap::from([(behind, xs.end)]);
        let (mut downs, mut ups) = (ahead..=ahead, behind..=behind);
        loop {
            downs = wider(&downs, low, high);
            for d in downs.clone().rev().step_by(2) {
                let (left, right) = (down.get(&(d - 1)).copied(), down.get(&(d + 1)).copied());
                let mut x = if left >= right {
                    left.map_or(0, |x| x + 1)
                } else {
                    right.unwrap_or(0)
                };
                while x < xs.end && x + zero - d < ys.end && self.same(x, x + zero - d) {
                    x += 1;
                }
                down.insert(d, x);
                if odd && ups.contains(&d) && up.get(&d).is_some_and(|b| *b <= x) {
                    return (x, x + zero - d);
                }
            }
            ups = wider(&ups, low, high);
            for d in ups.clone().rev().step_by(2) {
                let at = |d: usize| up.get(&d).copied().unwrap_or(usize::MAX);
                let (left, right) = (at(d - 1), at(d + 1));
                let mut x = if left < right { left } else { right - 1 };
                while x > xs.start && x + zero - d > ys.start && self.same(x - 1, x + zero - d - 1)
                {
                    x -= 1;
                }
                up.insert(d, x);
                if !odd && downs.contains(&d) && down.get(&d).is_some_and(|f| x <= *f) {
                    return (x, x + zero - d);
                }
            }
        }
    }
}
