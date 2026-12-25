//! Reads S-expressions into one flat list of nodes. Nothing here recurses, so a
//! hostile file can't exhaust the stack.
use crate::error::Error;
use std::borrow::Cow;

pub const MAX_DEPTH: usize = 128;
pub const MAX_NODES: usize = 60_000_000;
/// In millimeters. Whatever lies farther out is not a drawing.
pub const MAX_COORDINATE: f64 = 1e5;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    List,
    Atom,
    Text,
}

struct Raw {
    start: u32,
    end: u32,
    next: u32, // the node after this one and everything in it
    kind: Kind,
}

pub struct Tree {
    data: Vec<u8>,
    nodes: Vec<Raw>,
}

impl Tree {
    pub fn parse(data: Vec<u8>, cancelled: &dyn Fn() -> bool) -> Result<Tree, Error> {
        if data.len() >= u32::MAX as usize {
            return Err(Error::TooLarge);
        }
        let line = |at: usize| 1 + data[..at.min(data.len())].iter().filter(|&&c| c == b'\n').count();
        let mut nodes: Vec<Raw> = Vec::with_capacity(data.len() / 12);
        let mut open: Vec<u32> = Vec::new();
        let mut i = if data.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 };
        let mut done = false;
        while i < data.len() {
            let c = data[i];
            if c.is_ascii_whitespace() || c == 0 && done {
                i += 1;
                continue;
            }
            if done {
                break; // what follows the drawing is of no interest
            }
            if nodes.len() >= MAX_NODES {
                return Err(Error::TooLarge);
            }
            if nodes.len() & 0xFFFFF == 0xFFFFF && cancelled() {
                return Err(Error::Cancelled);
            }
            let here = nodes.len() as u32;
            match c {
                b'(' => {
                    if open.len() >= MAX_DEPTH {
                        return Err(Error::TooDeep);
                    }
                    open.push(here);
                    nodes.push(Raw { start: i as u32, end: i as u32, next: 0, kind: Kind::List });
                    i += 1;
                }
                b')' => {
                    let Some(list) = open.pop() else { return Err(Error::Damaged(line(i))) };
                    nodes[list as usize].next = here;
                    done = open.is_empty();
                    i += 1;
                }
                b'"' => {
                    let start = i + 1;
                    let mut end = start;
                    loop {
                        match data.get(end) {
                            None => return Err(Error::Damaged(line(i))),
                            Some(b'"') => break,
                            Some(b'\\') => end += 2,
                            Some(_) => end += 1,
                        }
                    }
                    nodes.push(Raw { start: start as u32, end: end as u32, next: here + 1, kind: Kind::Text });
                    i = end + 1;
                }
                _ => {
                    let start = i;
                    while i < data.len() && !data[i].is_ascii_whitespace() && !matches!(data[i], b'(' | b')') {
                        i += 1;
                    }
                    nodes.push(Raw { start: start as u32, end: i as u32, next: here + 1, kind: Kind::Atom });
                }
            }
            if open.is_empty() && !done {
                return Err(Error::NotSupported); // does not start with a list
            }
        }
        if nodes.is_empty() {
            return Err(Error::Empty);
        }
        if !done {
            return Err(Error::Damaged(line(data.len())));
        }
        Ok(Tree { data, nodes })
    }

    pub fn root(&self) -> Node<'_> {
        Node { tree: self, i: 0 }
    }
}

#[derive(Clone, Copy)]
pub struct Node<'a> {
    tree: &'a Tree,
    i: u32,
}

pub struct Children<'a> {
    tree: &'a Tree,
    i: u32,
    end: u32,
}

impl<'a> Iterator for Children<'a> {
    type Item = Node<'a>;
    fn next(&mut self) -> Option<Node<'a>> {
        if self.i >= self.end {
            return None;
        }
        let node = Node { tree: self.tree, i: self.i };
        self.i = node.raw().next;
        Some(node)
    }
}

impl<'a> Node<'a> {
    fn raw(self) -> &'a Raw {
        &self.tree.nodes[self.i as usize]
    }
    /// Its place in the file, to come back to it with `Tree::at`.
    pub fn index(self) -> u32 {
        self.i
    }
    pub fn is_list(self) -> bool {
        self.raw().kind == Kind::List
    }
    /// Not a list, and without quotes.
    pub fn is_word(self) -> bool {
        self.raw().kind == Kind::Atom
    }
    fn children(self) -> Children<'a> {
        let raw = self.raw();
        let end = if raw.kind == Kind::List { raw.next } else { self.i + 1 };
        Children { tree: self.tree, i: self.i + 1, end }
    }
    pub fn bytes(self) -> &'a [u8] {
        let raw = self.raw();
        &self.tree.data[raw.start as usize..raw.end as usize]
    }
    /// The first word of a list. Empty for anything else.
    pub fn tag(self) -> &'a [u8] {
        match self.children().next() {
            Some(first) if !first.is_list() => first.bytes(),
            _ => b"",
        }
    }
    /// What follows the first word of a list.
    pub fn args(self) -> Children<'a> {
        let mut all = self.children();
        all.next();
        all
    }
    pub fn arg(self, n: usize) -> Option<Node<'a>> {
        self.args().nth(n)
    }
    pub fn lists(self) -> impl Iterator<Item = Node<'a>> {
        self.args().filter(|n| n.is_list())
    }
    pub fn find(self, tag: &str) -> Option<Node<'a>> {
        self.lists().find(|n| n.tag() == tag.as_bytes())
    }
    pub fn all(self, tag: &'static str) -> impl Iterator<Item = Node<'a>> {
        self.lists().filter(move |n| n.tag() == tag.as_bytes())
    }
    /// Is this word among the arguments?
    pub fn has(self, word: &str) -> bool {
        self.args().any(|n| n.raw().kind == Kind::Atom && n.bytes() == word.as_bytes())
    }
    /// A switch such as `hide`, `(hide)` or `(hide yes)`.
    pub fn on(self, word: &str) -> bool {
        self.has(word) || self.find(word).is_some_and(|n| n.arg(0).is_none_or(|v| matches!(v.bytes(), b"yes" | b"true")))
    }
    pub fn text(self) -> Cow<'a, str> {
        let bytes = self.bytes();
        if self.raw().kind != Kind::Text || !bytes.contains(&b'\\') {
            return String::from_utf8_lossy(bytes);
        }
        let mut out = Vec::with_capacity(bytes.len());
        let mut it = bytes.iter();
        while let Some(&c) = it.next() {
            out.push(match c {
                b'\\' => match it.next() {
                    Some(b'n') => b'\n',
                    Some(b't') => b'\t',
                    Some(b'r') => b'\r',
                    Some(&other) => other,
                    None => break,
                },
                other => other,
            });
        }
        Cow::Owned(String::from_utf8_lossy(&out).into_owned())
    }
    pub fn arg_text(self, n: usize) -> Cow<'a, str> {
        self.arg(n).filter(|a| !a.is_list()).map_or(Cow::Borrowed(""), Node::text)
    }
    /// The text in a list such as `(layer "F.Cu")` in this one.
    pub fn value(self, tag: &str) -> Option<Cow<'a, str>> {
        self.find(tag).and_then(|n| n.arg(0)).filter(|a| !a.is_list()).map(Node::text)
    }
    /// Numbers that are not finite, or beyond any drawing, count as missing.
    pub fn number(self) -> Option<f64> {
        if self.is_list() {
            return None;
        }
        let v: f64 = std::str::from_utf8(self.bytes()).ok()?.parse().ok()?;
        (v.is_finite() && v.abs() <= MAX_COORDINATE).then_some(v)
    }
    pub fn num(self, n: usize) -> Option<f64> {
        self.arg(n).and_then(Node::number)
    }
    pub fn num_of(self, tag: &str) -> Option<f64> {
        self.find(tag).and_then(|n| n.num(0))
    }
    pub fn pair(self) -> Option<[f64; 2]> {
        Some([self.num(0)?, self.num(1)?])
    }
    pub fn point(self, tag: &str) -> Option<[f64; 2]> {
        self.find(tag)?.pair()
    }
}

impl Tree {
    pub fn at(&self, index: u32) -> Node<'_> {
        Node { tree: self, i: index.min(self.nodes.len() as u32 - 1) }
    }
}
