//! Telling that a file cannot contain what is searched for without parsing it,
//! which takes a hundred times as long as looking for a few words in it.

use regex::{Regex, RegexBuilder};
use regex_syntax::hir::{Hir, HirKind};

/// Words that have to occur in a file for a search to find something there.
///
/// This errs on the side of parsing: `Any(vec![])` never matches, while
/// `All(vec![])` always does.
#[derive(Clone, Debug)]
pub enum Needles {
    Word(String),
    /// A word in any case.
    Folded(Regex),
    All(Vec<Needles>),
    Any(Vec<Needles>),
}

impl Needles {
    pub fn anything() -> Self {
        Needles::All(Vec::new())
    }

    /// For a regular expression that is matched against names or signatures.
    ///
    /// Those are put together from pieces of the source, as in `Type.method`,
    /// so only the words of the expression can be relied on, not what is
    /// between them.
    pub fn of_regex(pattern: &str, ignore_case: bool) -> Self {
        let parsed = regex_syntax::parse(pattern);
        let needles = parsed.map_or_else(|_| Needles::anything(), |hir| of_hir(&hir));
        if ignore_case {
            needles.folded()
        } else {
            needles
        }
    }

    fn folded(self) -> Self {
        let fold = |all: Vec<Needles>| all.into_iter().map(Needles::folded).collect();
        match self {
            Needles::Word(word) => RegexBuilder::new(&regex::escape(&word))
                .case_insensitive(true)
                .build()
                .map_or_else(|_| Needles::anything(), Needles::Folded),
            Needles::Folded(_) => self,
            Needles::All(all) => Needles::All(fold(all)),
            Needles::Any(any) => Needles::Any(fold(any)),
        }
    }

    /// For an `--ast` pattern. Everything in it but the `$X` is matched as is.
    pub fn of_code(pattern: &str) -> Self {
        // Comments may not take part in the matching.
        if ["//", "/*", "#", "--"].iter().any(|c| pattern.contains(c)) {
            return Needles::anything();
        }
        let mut code = String::new();
        let mut chars = pattern.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '$' {
                code.push(c);
                continue;
            }
            while chars.next_if(|c| *c == '$' || is_word_char(*c)).is_some() {}
            code.push(' ');
        }
        Needles::All(words(&code).collect())
    }

    pub fn may_match(&self, source: &str) -> bool {
        match self {
            Needles::Word(word) => source.contains(word.as_str()),
            Needles::Folded(word) => word.is_match(source),
            Needles::All(all) => all.iter().all(|n| n.may_match(source)),
            Needles::Any(any) => any.iter().any(|n| n.may_match(source)),
        }
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn words(text: &str) -> impl Iterator<Item = Needles> {
    text.split(|c| !is_word_char(c))
        .filter(|word| !word.is_empty())
        .map(|word| Needles::Word(word.to_owned()))
}

fn of_hir(hir: &Hir) -> Needles {
    match hir.kind() {
        HirKind::Literal(literal) => match std::str::from_utf8(&literal.0) {
            Ok(text) => Needles::All(words(text).collect()),
            Err(_) => Needles::anything(),
        },
        HirKind::Capture(capture) => of_hir(&capture.sub),
        HirKind::Repetition(repetition) if repetition.min > 0 => of_hir(&repetition.sub),
        HirKind::Concat(parts) => Needles::All(parts.iter().map(of_hir).collect()),
        HirKind::Alternation(parts) => Needles::Any(parts.iter().map(of_hir).collect()),
        _ => Needles::anything(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expressions_need_their_words() {
        let may = |pattern: &str, source: &str| Needles::of_regex(pattern, false).may_match(source);
        assert!(may(r"^Server\.Run$", "impl Server { fn Run"));
        assert!(!may(r"^Server\.Run$", "impl Server { fn run"));
        assert!(may("foo|bar", "bar"));
        assert!(!may("foo|bar", "baz"));
        assert!(may("(foo)?bar*", "ba"));
        assert!(!may("(foo)+", "fo"));
        assert!(may("", "") && may(".*", "") && may("[ab]c?", "x"));
        let folded = Needles::of_regex("Foo|bar", true);
        assert!(folded.may_match("foo") && folded.may_match("BAR"));
        assert!(!folded.may_match("fob"));
    }

    #[test]
    fn patterns_need_what_is_not_a_variable() {
        let needles = Needles::of_code("$X.run($$$ARGS, $_)");
        assert!(needles.may_match("a.run()"));
        assert!(!needles.may_match("a.walk()"));
        assert!(Needles::of_code("f(x) // run").may_match(""));
    }
}
