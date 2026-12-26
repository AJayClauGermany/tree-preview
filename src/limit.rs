//! Leaves out what goes beyond `--limit`, and what `-L` hides from `--summary`,
//! while keeping track of how much that is.

use std::collections::VecDeque;

use crate::entry::{Entry, Omitted};
use crate::outline::Symbol;

/// Shortens the tree to about `limit` lines and returns how many roots do not
/// fit at all.
///
/// Goes level by level, so that what is left is an overview of everything
/// rather than the beginning of it.
pub fn fit(roots: &mut Vec<Entry>, limit: usize) -> Omitted {
    let mut left = limit;
    let mut unlisted = Omitted::default();
    if roots.len() > left {
        for root in roots.drain(left..) {
            unlisted.add_entry(&root);
        }
    }
    left -= roots.len();
    // Do not let what is said about them take up everything.
    let share = left / 2 / roots.len().max(1);
    for root in roots.iter_mut() {
        cut_doc(&mut root.doc, share);
        left -= doc_cost(root.doc.as_ref());
    }

    let mut level: Vec<Group> = roots.iter_mut().map(Group::Entry).collect();
    while !level.is_empty() {
        // Whatever has the fewest children tells the most per line.
        level.sort_by_cached_key(Group::cost);
        let mut next = Vec::new();
        for group in level {
            let cost = group.cost();
            if cost <= left {
                left -= cost;
                group.children(&mut next);
            } else {
                group.shorten(left);
                left = 0;
            }
        }
        level = next;
    }
    unlisted
}

/// Something with children.
enum Group<'t> {
    Entry(&'t mut Entry),
    Symbol(&'t mut Symbol),
}

impl<'t> Group<'t> {
    /// How many lines the children take up, without what is inside of them.
    fn cost(&self) -> usize {
        match self {
            Group::Entry(entry) => {
                let symbols: usize = entry.symbols.iter().map(symbol_cost).sum();
                symbols + entry.children.iter().map(entry_cost).sum::<usize>()
            }
            Group::Symbol(symbol) => symbol.children.iter().map(symbol_cost).sum(),
        }
    }

    fn children(self, out: &mut Vec<Group<'t>>) {
        match self {
            Group::Entry(entry) => {
                out.extend(entry.symbols.iter_mut().map(Group::Symbol));
                out.extend(entry.children.iter_mut().map(Group::Entry));
            }
            Group::Symbol(symbol) => out.extend(symbol.children.iter_mut().map(Group::Symbol)),
        }
    }

    /// Only keeps the children that fit into `left` lines, and nothing that is
    /// inside of those.
    fn shorten(self, mut left: usize) {
        // One line is for saying that this is not all.
        left = left.saturating_sub(1);
        match self {
            Group::Entry(entry) => {
                let omitted = shorten_symbols(&mut entry.symbols, &mut left);
                if omitted > 0 {
                    left = 0;
                }
                // Directories stand for more than files do.
                let costs = |dirs: bool| {
                    let children = entry.children.iter().filter(move |c| c.is_dir() == dirs);
                    children.map(entry_cost)
                };
                let mut dirs = how_many_fit(costs(true), &mut left);
                let mut files = how_many_fit(costs(false), &mut left);
                let omitted_entries = &mut entry.omitted;
                entry.children.retain(|child| {
                    let room = if child.is_dir() {
                        &mut dirs
                    } else {
                        &mut files
                    };
                    let is_kept = *room > 0;
                    *room = room.saturating_sub(1);
                    if !is_kept {
                        omitted_entries.add_entry(child);
                    }
                    is_kept
                });
                entry.children.iter_mut().for_each(collapse);
                entry.omitted.symbols += omitted;
            }
            Group::Symbol(symbol) => {
                symbol.omitted += shorten_symbols(&mut symbol.children, &mut left);
            }
        }
    }
}

fn entry_cost(entry: &Entry) -> usize {
    1 + entry.info.len() + doc_cost(entry.doc.as_ref())
}

fn symbol_cost(symbol: &Symbol) -> usize {
    1 + doc_cost(symbol.doc.as_ref()) + symbol.body.as_ref().map_or(0, Vec::len)
}

/// How many lines documentation takes up. Without a line break, it is part of
/// the line of what it is about.
fn doc_cost(doc: Option<&String>) -> usize {
    let doc = doc.filter(|doc| doc.contains('\n'));
    doc.map_or(0, |doc| doc.lines().count())
}

/// Shortens documentation to `room` lines.
fn cut_doc(doc: &mut Option<String>, room: usize) {
    if doc_cost(doc.as_ref()) <= room {
        return;
    }
    if let Some(text) = doc {
        let kept = room.saturating_sub(1).max(1);
        let mut lines: Vec<&str> = text.lines().take(kept).collect();
        if room > 1 {
            lines.push("...");
        }
        *text = lines.join("\n");
    }
}

/// Shortens what is printed below a symbol to `room` lines.
fn cut_text(symbol: &mut Symbol, room: usize) {
    cut_doc(&mut symbol.doc, room);
    if let Some(body) = &mut symbol.body {
        body.truncate(room.saturating_sub(doc_cost(symbol.doc.as_ref())));
    }
}

fn how_many_fit(costs: impl Iterator<Item = usize>, left: &mut usize) -> usize {
    let fits = |cost: &usize| {
        let fits = *cost <= *left;
        if fits {
            *left -= cost;
        }
        fits
    };
    costs.take_while(fits).count()
}

/// Returns how many symbols are gone.
fn shorten_symbols(symbols: &mut Vec<Symbol>, left: &mut usize) -> usize {
    let mut kept = how_many_fit(symbols.iter().map(symbol_cost), left);
    // Better the start of the text than nothing.
    if *left > 1
        && let Some(symbol) = symbols.get_mut(kept)
    {
        cut_text(symbol, *left - 1);
        *left = 0;
        kept += 1;
    }
    for symbol in &mut symbols[..kept] {
        symbol.omitted += symbol
            .children
            .drain(..)
            .map(|s| s.count_all())
            .sum::<usize>();
    }
    symbols.drain(kept..).map(|s| s.count_all()).sum()
}

/// Leaves out everything inside of an entry.
fn collapse(entry: &mut Entry) {
    for child in entry.children.drain(..) {
        entry.omitted.add_entry(&child);
    }
    entry.omitted.symbols += entry
        .symbols
        .drain(..)
        .map(|s| s.count_all())
        .sum::<usize>();
}

/// Leaves out what is more than `levels` directories deep, but takes note of
/// how much it is.
pub fn cut_below(entry: &mut Entry, levels: usize) {
    if levels > 0 {
        for child in &mut entry.children {
            cut_below(child, levels - 1);
        }
    } else if !entry.children.is_empty() {
        collapse(entry);
    }
}

/// All files, and the directories that are not opened, one after the other.
pub fn list_files(entries: Vec<Entry>) -> Vec<Entry> {
    let mut files = Vec::new();
    for mut entry in entries {
        let children = std::mem::take(&mut entry.children);
        if !entry.is_dir() || !entry.omitted.is_empty() {
            files.push(entry);
        }
        files.extend(list_files(children));
    }
    files
}

/// For `--flat`, where directories take no lines: keeps the first `limit`
/// results. Returns what is left out, by file.
pub fn cut_off(roots: &mut [Entry], limit: usize) -> Vec<(String, usize)> {
    let mut left = limit;
    let mut omitted = Vec::new();
    let mut pending: VecDeque<&mut Entry> = roots.iter_mut().collect();
    while let Some(entry) = pending.pop_front() {
        let count = cut_off_symbols(&mut entry.symbols, &mut left);
        if count > 0 {
            omitted.push((entry.path.display().to_string(), count));
        }
        for child in entry.children.iter_mut().rev() {
            pending.push_front(child);
        }
    }
    omitted
}

fn cut_off_symbols(symbols: &mut Vec<Symbol>, left: &mut usize) -> usize {
    let mut omitted = 0;
    symbols.retain_mut(|symbol| {
        let is_out = *left == 0;
        if !symbol.context {
            omitted += usize::from(is_out);
            cut_text(symbol, left.saturating_sub(1));
            *left = left.saturating_sub(symbol_cost(symbol));
        }
        omitted += cut_off_symbols(&mut symbol.children, left);
        !is_out
    });
    omitted
}
