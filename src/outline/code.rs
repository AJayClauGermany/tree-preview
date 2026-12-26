//! Outlines of programming languages, based on definitions.
//!
//! For each language there is one function that looks at a syntax node and says
//! what to do with it: it defines something, it may contain definitions, or it
//! is of no interest. Bodies of functions are never entered.

use std::ops::Range;

use ast_grep_language::SupportLang;

use super::{Kind, Node, Symbol, languages, last_line};

/// How many levels of syntax to look through. Real code stays far below this;
/// it keeps generated or malicious files from exhausting the stack.
const MAX_NESTING: usize = 200;

/// Longer decorators are cut off. Some have whole tables as arguments.
const MAX_DECORATOR: usize = 160;

/// What to do with a syntax node.
pub(super) enum Step<'t> {
    /// It defines these.
    Define(Vec<Def<'t>>),
    /// It defines this, or is a further part of the definition just before it.
    Continue(Def<'t>),
    /// Look at its children.
    Enter,
    /// Look at its children, whose signatures start where this node does. This
    /// is for the likes of `export` and `template <...>`.
    Wrap,
    Skip,
}

pub(super) struct Def<'t> {
    pub kind: Kind,
    name: String,
    node: Node<'t>,
    /// Where a shared keyword is that belongs in front of the signature, for
    /// definitions such as the `B` in `const A = 1, B = 2`.
    head: Option<Range<usize>>,
    pub signature: Range<usize>,
    /// Text to add to the signature, when the name comes after the body.
    suffix: Option<String>,
    /// What to search for nested definitions.
    body: Option<Node<'t>>,
    /// The type it belongs to, if that is not the enclosing symbol.
    pub owner: Option<String>,
    /// Whether to only show it with `--detail`.
    pub is_detail: bool,
}

impl<'t> Def<'t> {
    /// A definition whose signature is all of `node`.
    pub fn new(kind: Kind, name: impl Into<String>, node: &Node<'t>) -> Self {
        Def {
            kind,
            name: name.into(),
            head: None,
            signature: signature_start(node)..node.range().end,
            node: node.clone(),
            suffix: None,
            body: None,
            owner: None,
            is_detail: kind.is_detail(),
        }
    }

    /// Named after its `name` field, with a signature that stops at the `body`
    /// field.
    pub fn named(kind: Kind, node: &Node<'t>) -> Self {
        Def::new(kind, field_text(node, "name"), node).until(node.field("body"))
    }

    /// Ends the signature where `node` starts.
    pub fn until(mut self, node: Option<Node<'t>>) -> Self {
        if let Some(node) = node {
            self.signature.end = self.signature.end.min(node.range().start);
        }
        self
    }

    pub fn containing(mut self, body: Option<Node<'t>>) -> Self {
        self.body = body;
        self
    }

    pub fn after(mut self, head: Range<usize>) -> Self {
        self.head = Some(head);
        self
    }

    pub fn step(self) -> Step<'t> {
        Step::Define(vec![self])
    }
}

/// Whether a node is a decorator, or whatever the language calls those. Where
/// they count as modifiers, like in Java, they are part of the signature anyway.
fn is_decorator(node: &Node) -> bool {
    matches!(
        node.kind().as_ref(),
        "decorator" | "annotation" | "attribute_list" | "attribute_item"
    )
}

/// Decorators are often child nodes of what they decorate; skip them.
fn signature_start(node: &Node) -> usize {
    node.children()
        .find(|c| {
            !is_decorator(c)
                && !matches!(
                    c.kind().as_ref(),
                    "comment" | "preproc_if_in_attribute_list"
                )
        })
        .map_or(node.range().start, |c| c.range().start)
}

pub(super) fn field_text(node: &Node, field: &str) -> String {
    node.field(field)
        .map_or(String::new(), |n| one_line(&n.text()))
}

pub(super) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether an attribute only matters to the compiler, or to those who read the
/// code itself. Rust has a lot of these.
fn is_minor(decorator: &str) -> bool {
    let Some(text) = decorator.strip_prefix("#[") else {
        return false;
    };
    let name = text
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next();
    matches!(
        name.unwrap_or_default(),
        "allow"
            | "automatically_derived"
            | "cold"
            | "deny"
            | "diagnostic"
            | "doc"
            | "expect"
            | "forbid"
            | "inline"
            | "must_use"
            | "rustfmt"
            | "stable"
            | "track_caller"
            | "warn"
    ) || text.starts_with("rustc_")
        || text.starts_with("cfg_attr(docsrs")
}

/// With `keep_minor`, decorators of little interest are shown too.
pub fn extract(lang: SupportLang, root: &Node, source: &str, keep_minor: bool) -> Vec<Symbol> {
    let mut symbols = Vec::new();
    let extractor = Extractor {
        lang,
        source,
        keep_minor,
    };
    extractor.children(root, None, None, 0, &mut symbols);
    symbols
}

struct Extractor<'s> {
    lang: SupportLang,
    source: &'s str,
    keep_minor: bool,
}

impl Extractor<'_> {
    /// `owner` is the kind of the enclosing symbol and `wrapper` the enclosing
    /// node that asked for [`Step::Wrap`].
    fn children<'t>(
        &self,
        node: &Node<'t>,
        owner: Option<Kind>,
        wrapper: Option<&Node<'t>>,
        nesting: usize,
        out: &mut Vec<Symbol>,
    ) {
        if nesting > MAX_NESTING {
            return;
        }
        let nesting = nesting + 1;
        // Decorators may also be siblings of what comes after them.
        let mut decorators = Vec::new();
        for child in node.named_children() {
            if is_decorator(&child) {
                decorators.push(child);
                continue;
            }
            if child.kind().contains("comment") {
                continue;
            }
            let decorators = std::mem::take(&mut decorators);
            let step = match self.lang {
                SupportLang::Rust => rust(&child, owner),
                SupportLang::Python => python(&child, owner),
                SupportLang::JavaScript | SupportLang::TypeScript | SupportLang::Tsx => {
                    javascript(&child, owner)
                }
                SupportLang::Go => go(&child),
                SupportLang::Java => java(&child),
                SupportLang::C | SupportLang::Cpp => c(&child, owner),
                _ => languages::classify(self.lang, &child, owner),
            };
            match step {
                Step::Continue(def) => {
                    let symbol = self.symbol(def, &decorators, wrapper, nesting);
                    match out.last_mut() {
                        Some(last) if last.name == symbol.name => {
                            last.lines.1 = symbol.lines.1;
                            last.extent.end = symbol.extent.end;
                            last.node.end = symbol.node.end;
                        }
                        _ => out.push(symbol),
                    }
                }
                Step::Define(defs) => {
                    out.extend(
                        defs.into_iter()
                            .map(|def| self.symbol(def, &decorators, wrapper, nesting)),
                    );
                }
                Step::Enter => self.children(&child, owner, None, nesting, out),
                Step::Wrap => {
                    let outermost = wrapper.unwrap_or(&child);
                    self.children(&child, owner, Some(outermost), nesting, out);
                }
                // Salvage what we can from code that does not parse.
                Step::Skip if child.is_error() => self.children(&child, owner, None, nesting, out),
                Step::Skip => {}
            }
        }
    }

    /// `decorators` are those in front of the definition.
    fn symbol<'t>(
        &self,
        def: Def<'t>,
        decorators: &[Node<'t>],
        wrapper: Option<&Node<'t>>,
        nesting: usize,
    ) -> Symbol {
        let scope = wrapper.unwrap_or(&def.node);
        let mut head = def.head;
        let mut signature = def.signature;
        if let Some(wrapper) = wrapper {
            head.as_mut().unwrap_or(&mut signature).start = signature_start(wrapper);
        }
        let start = head.as_ref().unwrap_or(&signature).start;

        let mut text = String::new();
        if let Some(head) = head {
            text = self.tidy(scope, head);
            text.push(' ');
        }
        text.push_str(&self.tidy(scope, signature));
        if let Some(suffix) = def.suffix {
            text.push(' ');
            text.push_str(&suffix);
        }

        let mut children = Vec::new();
        if let Some(body) = &def.body {
            self.children(body, Some(def.kind), None, nesting, &mut children);
        }
        let node = def.node.range();
        let first_line = match wrapper {
            Some(wrapper) => line_at(self.source, start, wrapper),
            // Not that of the head, which may be on a line of its own.
            None => line_at(self.source, start.max(node.start), &def.node),
        };
        let inner = def.node.children().filter(is_decorator);
        let decorators: Vec<_> = decorators.iter().cloned().chain(inner).collect();
        let outermost = decorators.first();
        Symbol {
            kind: def.kind,
            name: def.name,
            decorators: self.decorators(&decorators),
            signature: text,
            lines: (first_line, last_line(&def.node)),
            first_line: outermost.map_or(first_line, |d| first_line.min(d.start_pos().line() + 1)),
            children,
            context: false,
            doc: None,
            body: None,
            omitted: 0,
            owner: def.owner,
            is_detail: def.is_detail,
            extent: outermost
                .map_or(node.start, |d| d.range().start.min(node.start))
                .min(start)..node.end,
            node,
            matched: false,
        }
    }

    fn decorators(&self, nodes: &[Node]) -> Vec<String> {
        let texts = nodes.iter().map(|node| self.tidy(node, node.range()));
        texts
            .filter(|text| self.keep_minor || !is_minor(text))
            .map(|text| match text.char_indices().nth(MAX_DECORATOR) {
                Some((end, _)) => format!("{}…", &text[..end]),
                None => text,
            })
            .collect()
    }

    /// The source text of `range` on one line, without comments or the
    /// punctuation that leads up to a body.
    fn tidy(&self, scope: &Node, range: Range<usize>) -> String {
        let comments = find_comments(scope, &range);

        let mut text = String::new();
        let mut at = range.start;
        for comment in comments {
            text.push_str(&self.source[at..comment.start]);
            text.push(' ');
            at = comment.end;
        }
        text.push_str(&self.source[at..range.end]);

        join_lines(&text)
            .trim_end_matches([' ', '{', ';', ':', '=', ','])
            .to_owned()
    }
}

/// The line that `offset` is on, given a node that starts at or before it.
fn line_at(source: &str, offset: usize, node: &Node) -> usize {
    let start = node.range().start;
    let skipped = source[start..offset.max(start)].matches('\n').count();
    node.start_pos().line() + 1 + skipped
}

/// The parts of `range` that are comments, in order.
fn find_comments(scope: &Node, range: &Range<usize>) -> Vec<Range<usize>> {
    let mut comments = Vec::new();
    let mut pending = vec![scope.clone()];
    while let Some(node) = pending.pop() {
        for child in node.children() {
            let r = child.range();
            if r.start >= range.end {
                break;
            }
            if r.end <= range.start {
                continue;
            }
            if child.kind().contains("comment") {
                comments.push(r.start.max(range.start)..r.end.min(range.end));
            } else {
                pending.push(child);
            }
        }
    }
    comments.sort_by_key(|c| c.start);
    comments
}

/// Collapses whitespace. Where that joins lines, also undoes the padding and
/// trailing commas of argument lists that were split over them.
fn join_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.trim();
    while let Some(start) = rest.find(char::is_whitespace) {
        out.push_str(&rest[..start]);
        let tail = rest[start..].trim_start();
        let gap = &rest[start..rest.len() - tail.len()];
        rest = tail;
        if gap.contains('\n') {
            if rest.starts_with([')', ']', '>']) {
                if out.ends_with(',') {
                    out.pop();
                }
                continue;
            }
            if out.ends_with(['(', '[', '<']) {
                continue;
            }
        }
        out.push(' ');
    }
    out.push_str(rest);
    out
}

/// Functions are methods when defined inside a type.
pub(super) fn function_kind(owner: Option<Kind>) -> Kind {
    match owner {
        None | Some(Kind::Module) => Kind::Function,
        Some(_) => Kind::Method,
    }
}

fn rust<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    let container = |kind| Def::named(kind, node).containing(node.field("body")).step();
    match node.kind().as_ref() {
        "function_item" | "function_signature_item" => {
            Def::named(function_kind(owner), node).step()
        }
        "struct_item" => match node.field("body") {
            // The fields of tuple structs are part of the signature.
            Some(body) if body.kind() == "ordered_field_declaration_list" => {
                Def::new(Kind::Struct, field_text(node, "name"), node).step()
            }
            _ => container(Kind::Struct),
        },
        "union_item" => container(Kind::Union),
        "enum_item" => container(Kind::Enum),
        "trait_item" => container(Kind::Trait),
        "mod_item" => container(Kind::Module),
        "impl_item" => {
            // Name it after the plain type, so that searching for a type finds
            // its implementations too.
            let ty = node.field("type");
            let base = ty.as_ref().and_then(|t| t.field("type")).or(ty);
            Def::new(
                Kind::Impl,
                base.map_or(String::new(), |t| one_line(&t.text())),
                node,
            )
            .until(node.field("body"))
            .containing(node.field("body"))
            .step()
        }
        "type_item" | "associated_type" => Def::named(Kind::Type, node).step(),
        "const_item" => Def::named(Kind::Const, node)
            .until(node.field("value"))
            .step(),
        "static_item" => Def::named(Kind::Var, node)
            .until(node.field("value"))
            .step(),
        "macro_definition" => {
            let mut def = Def::named(Kind::Macro, node);
            if let Some(name) = node.field("name") {
                def.signature.end = name.range().end;
            }
            def.step()
        }
        "field_declaration" => Def::named(Kind::Field, node).step(),
        "enum_variant" => Def::new(Kind::Variant, field_text(node, "name"), node).step(),
        "use_declaration" => Def::new(Kind::Import, field_text(node, "argument"), node).step(),
        "extern_crate_declaration" => Def::named(Kind::Import, node).step(),
        "foreign_mod_item" | "declaration_list" => Step::Enter,
        _ => Step::Skip,
    }
}

fn python<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        "function_definition" => Def::named(function_kind(owner), node).step(),
        "class_definition" => Def::named(Kind::Class, node)
            .containing(node.field("body"))
            .step(),
        "assignment" => {
            let kind = match owner {
                Some(_) => Kind::Field,
                None => Kind::Var,
            };
            let name = field_text(node, "left");
            // By convention, all-capitals means constant.
            let is_const = kind == Kind::Var
                && name.contains(|c: char| c.is_uppercase())
                && !name.contains(|c: char| c.is_lowercase());
            Def::new(if is_const { Kind::Const } else { kind }, name, node)
                .until(node.field("right"))
                .step()
        }
        "type_alias_statement" => Def::new(Kind::Type, field_text(node, "left"), node).step(),
        "import_statement" | "import_from_statement" | "future_import_statement" => {
            let name = match node.field("module_name") {
                Some(module) => one_line(&module.text()),
                None => field_text(node, "name"),
            };
            Def::new(Kind::Import, name, node).step()
        }
        // Definitions are often conditional on platform, version and such.
        "if_statement"
        | "elif_clause"
        | "else_clause"
        | "try_statement"
        | "except_clause"
        | "finally_clause"
        | "with_statement"
        | "block"
        | "decorated_definition"
        | "expression_statement" => Step::Enter,
        _ => Step::Skip,
    }
}

fn is_js_function(node: &Node) -> bool {
    matches!(
        node.kind().as_ref(),
        "arrow_function" | "function_expression" | "generator_function"
    )
}

/// JavaScript and TypeScript.
fn javascript<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    // `node` binds `name` to `value`, which may well be a function or class.
    let binding = |kind, name, node: &Node<'t>, value: Option<Node<'t>>| {
        let body = value.as_ref().and_then(|v| v.field("body"));
        match value {
            Some(v) if is_js_function(&v) => Def::new(function_kind(owner), name, node).until(body),
            Some(v) if v.kind() == "class" => Def::new(Kind::Class, name, node)
                .until(body.clone())
                .containing(body),
            value => Def::new(kind, name, node).until(value),
        }
    };
    match node.kind().as_ref() {
        "function_declaration" | "generator_function_declaration" | "function_signature" => {
            Def::named(function_kind(owner), node).step()
        }
        "method_definition" | "method_signature" | "abstract_method_signature" => {
            Def::named(Kind::Method, node).step()
        }
        "class_declaration" | "abstract_class_declaration" => Def::named(Kind::Class, node)
            .containing(node.field("body"))
            .step(),
        "interface_declaration" => Def::named(Kind::Interface, node)
            .containing(node.field("body"))
            .step(),
        "enum_declaration" => Def::named(Kind::Enum, node)
            .containing(node.field("body"))
            .step(),
        "internal_module" | "module" => Def::named(Kind::Module, node)
            .containing(node.field("body"))
            .step(),
        "type_alias_declaration" => {
            let object = node.field("value").filter(|v| v.kind() == "object_type");
            Def::named(Kind::Type, node)
                .until(object.clone())
                .containing(object)
                .step()
        }
        "lexical_declaration" | "variable_declaration" => {
            let is_const = node.child(0).is_some_and(|c| c.kind() == "const");
            let kind = if is_const { Kind::Const } else { Kind::Var };
            let declarators: Vec<_> = node
                .named_children()
                .filter(|c| c.kind() == "variable_declarator")
                .collect();
            let Some(first) = declarators.first() else {
                return Step::Skip;
            };
            let head = node.range().start..first.range().start;
            Step::Define(
                declarators
                    .iter()
                    .map(|d| {
                        binding(kind, field_text(d, "name"), d, d.field("value"))
                            .after(head.clone())
                    })
                    .collect(),
            )
        }
        // `Foo.prototype.bar = function () {}` and `exports.foo = () => {}`
        "assignment_expression" => match node.field("right") {
            Some(right) if is_js_function(&right) || right.kind() == "class" => {
                binding(Kind::Var, field_text(node, "left"), node, Some(right)).step()
            }
            _ => Step::Skip,
        },
        "field_definition" | "public_field_definition" => {
            let name = match node.field("property") {
                Some(property) => one_line(&property.text()),
                None => field_text(node, "name"),
            };
            binding(Kind::Field, name, node, node.field("value")).step()
        }
        "property_signature" => Def::named(Kind::Field, node).step(),
        "enum_assignment" => Def::named(Kind::Variant, node).step(),
        "property_identifier" | "string" if owner == Some(Kind::Enum) => {
            Def::new(Kind::Variant, one_line(&node.text()), node).step()
        }
        "import_statement" => Def::new(Kind::Import, field_text(node, "source"), node).step(),
        "export_statement" => {
            if node.field("declaration").is_some() {
                Step::Wrap
            } else if let Some(value) = node.field("value") {
                binding(Kind::Const, "default".into(), node, Some(value)).step()
            } else if node.field("source").is_some() {
                Def::new(Kind::Import, field_text(node, "source"), node).step()
            } else {
                // `export { a, b }` only names what is defined elsewhere.
                Step::Skip
            }
        }
        "ambient_declaration" => Step::Wrap,
        "expression_statement" | "statement_block" => Step::Enter,
        _ => Step::Skip,
    }
}

fn go<'t>(node: &Node<'t>) -> Step<'t> {
    // The keyword is shared by everything between the parentheses.
    let keyword = node.child(0).map_or(0..0, |c| c.range());
    let specs = |define: &dyn Fn(&Node<'t>) -> Def<'t>| {
        let mut defs = Vec::new();
        for child in node.named_children() {
            if child.kind().ends_with("_spec_list") {
                let specs = child
                    .named_children()
                    .filter(|c| c.kind().ends_with("_spec"));
                defs.extend(specs.map(|c| define(&c).after(keyword.clone())));
            } else if !child.kind().contains("comment") {
                defs.push(define(&child).after(keyword.clone()));
            }
        }
        Step::Define(defs)
    };
    match node.kind().as_ref() {
        "function_declaration" => Def::named(Kind::Function, node).step(),
        "method_declaration" | "method_elem" => {
            let mut def = Def::named(Kind::Method, node);
            // `(s *Server[T])` belongs to `Server`.
            def.owner = node.field("receiver").and_then(|receiver| {
                let ty = receiver.dfs().find(|n| n.kind() == "type_identifier")?;
                Some(one_line(&ty.text()))
            });
            def.step()
        }
        "type_declaration" => specs(&|spec| {
            let ty = spec.field("type");
            let is = |kind| ty.as_ref().is_some_and(|t| t.kind() == kind);
            if is("struct_type") {
                let fields = ty.and_then(|t| {
                    t.named_children()
                        .find(|c| c.kind() == "field_declaration_list")
                });
                Def::named(Kind::Struct, spec)
                    .until(fields.clone())
                    .containing(fields)
            } else if is("interface_type") {
                let brace = ty
                    .as_ref()
                    .and_then(|t| t.children().find(|c| c.kind() == "{"));
                Def::named(Kind::Interface, spec)
                    .until(brace)
                    .containing(ty)
            } else {
                Def::named(Kind::Type, spec)
            }
        }),
        "const_declaration" => {
            specs(&|spec| Def::named(Kind::Const, spec).until(spec.field("value")))
        }
        "var_declaration" => specs(&|spec| Def::named(Kind::Var, spec).until(spec.field("value"))),
        "import_declaration" => {
            specs(&|spec| Def::new(Kind::Import, field_text(spec, "path"), spec))
        }
        "field_declaration" => {
            // Embedded fields go by the name of their type.
            let name = if node.field("name").is_some() {
                field_text(node, "name")
            } else {
                field_text(node, "type")
            };
            Def::new(Kind::Field, name, node)
                .until(node.field("tag"))
                .step()
        }
        "type_elem" => Def::new(Kind::Field, one_line(&node.text()), node).step(),
        _ => Step::Skip,
    }
}

fn java<'t>(node: &Node<'t>) -> Step<'t> {
    let container = |kind| Def::named(kind, node).containing(node.field("body")).step();
    match node.kind().as_ref() {
        "class_declaration" | "record_declaration" => container(Kind::Class),
        "interface_declaration" | "annotation_type_declaration" => container(Kind::Interface),
        "enum_declaration" => container(Kind::Enum),
        "method_declaration"
        | "constructor_declaration"
        | "compact_constructor_declaration"
        | "annotation_type_element_declaration" => Def::named(Kind::Method, node).step(),
        "field_declaration" | "constant_declaration" => {
            let declarator = node.field("declarator");
            let name = declarator
                .as_ref()
                .map_or(String::new(), |d| field_text(d, "name"));
            Def::new(Kind::Field, name, node)
                .until(declarator.and_then(|d| d.field("value")))
                .step()
        }
        "enum_constant" => Def::named(Kind::Variant, node).step(),
        "import_declaration" => {
            let path = node
                .named_children()
                .find(|c| c.kind().ends_with("identifier"));
            Def::new(
                Kind::Import,
                path.map_or(String::new(), |p| one_line(&p.text())),
                node,
            )
            .step()
        }
        "enum_body_declarations" => Step::Enter,
        _ => Step::Skip,
    }
}

/// Finds the name inside a C declarator, such as the `f` in `*f(int x)`, and
/// whether it is that of a function.
fn c_declarator(declarator: Option<Node>) -> (String, bool) {
    let mut is_function = false;
    let mut current = declarator;
    while let Some(node) = current {
        let kind = node.kind();
        let inner = node.field("declarator").or_else(|| {
            matches!(
                kind.as_ref(),
                "parenthesized_declarator" | "reference_declarator" | "attributed_declarator"
            )
            .then(|| node.named_children().next())
            .flatten()
        });
        let Some(inner) = inner else {
            return (one_line(&node.text()), is_function);
        };
        // `(*f)(int)` is a pointer to a function, not a function.
        if kind == "function_declarator" && inner.kind() != "parenthesized_declarator" {
            is_function = true;
        }
        current = Some(inner);
    }
    (String::new(), false)
}

fn c_type_kind(specifier: &Node) -> Option<Kind> {
    match specifier.kind().as_ref() {
        "struct_specifier" => Some(Kind::Struct),
        "union_specifier" => Some(Kind::Union),
        "enum_specifier" => Some(Kind::Enum),
        "class_specifier" => Some(Kind::Class),
        _ => None,
    }
}

/// C and C++.
fn c<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    // A type defined within another declaration: `struct { int x; } name;`
    let inline_type = || {
        let ty = node.field("type")?;
        let kind = c_type_kind(&ty)?;
        Some((kind, ty.field("body")?))
    };
    match node.kind().as_ref() {
        "function_definition" => {
            let (name, _) = c_declarator(node.field("declarator"));
            let kind = if name.contains("::") {
                Kind::Method
            } else {
                function_kind(owner)
            };
            let initializers = node
                .children()
                .find(|c| c.kind() == "field_initializer_list");
            let owner = name.rsplit_once("::").map(|(owner, _)| owner.to_owned());
            let mut def = Def::new(kind, name, node)
                .until(node.field("body"))
                .until(initializers);
            def.owner = owner;
            def.step()
        }
        "declaration" | "field_declaration" => {
            if inline_type().is_some() {
                return Step::Enter;
            }
            let declarator = node.field("declarator");
            let value = declarator
                .as_ref()
                .and_then(|d| d.field("value"))
                .or_else(|| node.field("default_value"));
            let (name, is_function) = c_declarator(declarator);
            let kind = match function_kind(owner) {
                kind if is_function => kind,
                Kind::Method => Kind::Field,
                _ => Kind::Var,
            };
            let def = Def::new(kind, name, node);
            // Keep the `= 0` of pure virtual functions.
            if is_function { def } else { def.until(value) }.step()
        }
        "type_definition" => {
            let (name, _) = c_declarator(node.field("declarator"));
            match inline_type() {
                Some((kind, body)) => {
                    let mut def = Def::new(kind, name.clone(), node)
                        .until(Some(body.clone()))
                        .containing(Some(body));
                    def.suffix = Some(name);
                    def.step()
                }
                None => Def::new(Kind::Type, name, node).step(),
            }
        }
        "struct_specifier" | "union_specifier" | "enum_specifier" | "class_specifier" => {
            // Without a body it is only a mention.
            match (c_type_kind(node), node.field("body")) {
                (Some(kind), Some(body)) => Def::named(kind, node).containing(Some(body)).step(),
                _ => Step::Skip,
            }
        }
        "enumerator" => Def::named(Kind::Variant, node).step(),
        "namespace_definition" => Def::named(Kind::Module, node)
            .containing(node.field("body"))
            .step(),
        "alias_declaration" | "concept_definition" => Def::named(Kind::Type, node).step(),
        "preproc_include" => Def::new(Kind::Import, field_text(node, "path"), node).step(),
        "using_declaration" => Def::new(Kind::Import, one_line(&node.text()), node).step(),
        // Macros without a value are mostly include guards.
        "preproc_def" if node.field("value").is_none() => Step::Skip,
        "preproc_def" | "preproc_function_def" => {
            let mut def = Def::named(Kind::Macro, node);
            if let Some(last) = node.field("parameters").or_else(|| node.field("name")) {
                def.signature.end = last.range().end;
            }
            def.step()
        }
        "template_declaration" => Step::Wrap,
        "preproc_ifdef"
        | "preproc_if"
        | "preproc_else"
        | "preproc_elif"
        | "preproc_elifdef"
        | "linkage_specification"
        | "declaration_list" => Step::Enter,
        _ => Step::Skip,
    }
}
