//! What counts as a definition in each of the languages that [`super::code`]
//! does not deal with itself.

use ast_grep_language::SupportLang;

use super::code::{Def, Step, field_text, function_kind, one_line};
use super::{Kind, Node};

/// Values of configuration keys are shown up to this length.
const MAX_VALUE: usize = 60;

pub fn classify<'t>(lang: SupportLang, node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match lang {
        SupportLang::Bash => bash(node),
        SupportLang::CSharp => csharp(node, owner),
        SupportLang::Css => css(node),
        SupportLang::Dart => dart(node, owner),
        SupportLang::Elixir => elixir(node),
        SupportLang::Haskell => haskell(node, owner),
        SupportLang::Hcl => hcl(node, owner),
        SupportLang::Json => json(node, owner),
        SupportLang::Kotlin => kotlin(node, owner),
        SupportLang::Lua => lua(node, owner),
        SupportLang::Nix => nix(node, owner),
        SupportLang::Php => php(node, owner),
        SupportLang::Ruby => ruby(node, owner),
        SupportLang::Scala => scala(node, owner),
        SupportLang::Solidity => solidity(node, owner),
        SupportLang::Swift => swift(node, owner),
        SupportLang::Yaml => yaml(node, owner),
        SupportLang::Zig => zig(node, owner),
        _ => Step::Skip,
    }
}

fn child<'t>(node: &Node<'t>, kinds: &[&str]) -> Option<Node<'t>> {
    node.children().find(|c| kinds.contains(&c.kind().as_ref()))
}

fn child_text(node: &Node, kinds: &[&str]) -> String {
    child(node, kinds).map_or(String::new(), |n| one_line(&n.text()))
}

/// What a declaration with a value is, given that functions and types can hold
/// them too.
fn value_kind(owner: Option<Kind>, is_const: bool) -> Kind {
    match owner {
        None | Some(Kind::Module) if is_const => Kind::Const,
        None | Some(Kind::Module) => Kind::Var,
        Some(_) => Kind::Field,
    }
}

/// A definition named after its `name` field, that is searched for others.
fn container<'t>(kind: Kind, node: &Node<'t>) -> Step<'t> {
    Def::named(kind, node).containing(node.field("body")).step()
}

/// A definition of which only the part before the `=` is shown.
fn assigned<'t>(kind: Kind, name: String, node: &Node<'t>) -> Def<'t> {
    Def::new(kind, name, node).until(child(node, &["="]))
}

fn unquote(text: &str) -> String {
    text.trim_matches(['"', '\'']).to_owned()
}

/// A key in a configuration file, along with its value if that is short.
fn key<'t>(
    node: &Node<'t>,
    owner: Option<Kind>,
    contents: Option<Node<'t>>,
    levels: usize,
) -> Step<'t> {
    let mut def = Def::new(Kind::Key, unquote(&field_text(node, "key")), node);
    let long_value = node.field("value").filter(|value| {
        let text = value.text();
        contents.is_some() || text.contains('\n') || text.len() > MAX_VALUE
    });
    def = def.until(long_value);
    // The outermost keys give an overview, the rest is detail.
    def.is_detail =
        owner.is_some() && node.ancestors().filter(|n| n.kind() == node.kind()).count() >= levels;
    def.containing(contents).step()
}

fn bash<'t>(node: &Node<'t>) -> Step<'t> {
    match node.kind().as_ref() {
        "function_definition" => Def::named(Kind::Function, node).step(),
        "variable_assignment" => assigned(Kind::Var, field_text(node, "name"), node)
            .until(node.field("value"))
            .step(),
        "declaration_command" => {
            let mut parts = node.children().filter(|c| c.kind() != "annotation");
            let is_const = parts.next().is_some_and(|c| c.kind() == "readonly")
                || child_text(node, &["word"]).starts_with("-r");
            let kind = if is_const { Kind::Const } else { Kind::Var };
            let names = || {
                node.named_children()
                    .filter(|c| c.kind() == "variable_assignment")
            };
            let Some(first) = names().next() else {
                return Step::Skip;
            };
            let head = node.range().start..first.range().start;
            let define = |assignment: Node<'t>| {
                Def::new(kind, field_text(&assignment, "name"), &assignment)
                    .until(assignment.field("value"))
                    .after(head.clone())
            };
            Step::Define(names().map(define).collect())
        }
        "command" if matches!(field_text(node, "name").as_str(), "source" | ".") => {
            let file = node.named_children().nth(1);
            let name = file.map_or(String::new(), |f| unquote(&f.text()));
            Def::new(Kind::Import, name, node).step()
        }
        "if_statement" | "elif_clause" | "else_clause" | "list" => Step::Enter,
        _ => Step::Skip,
    }
}

fn csharp<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        "namespace_declaration" => container(Kind::Module, node),
        "class_declaration" | "record_declaration" => container(Kind::Class, node),
        "struct_declaration" => container(Kind::Struct, node),
        "interface_declaration" => container(Kind::Interface, node),
        "enum_declaration" => container(Kind::Enum, node),
        "delegate_declaration" => Def::named(Kind::Type, node).step(),
        "method_declaration" | "destructor_declaration" => Def::named(Kind::Method, node).step(),
        "constructor_declaration" => Def::named(Kind::Method, node)
            .until(child(node, &["constructor_initializer"]))
            .step(),
        "operator_declaration" | "conversion_operator_declaration" => {
            Def::new(Kind::Method, "operator", node)
                .until(node.field("body"))
                .step()
        }
        "property_declaration" => Def::named(Kind::Field, node)
            .until(child(node, &["accessor_list"]))
            .until(node.field("value"))
            .step(),
        "indexer_declaration" => Def::new(Kind::Method, "this", node)
            .until(child(node, &["accessor_list"]))
            .until(node.field("value"))
            .step(),
        "field_declaration" | "event_field_declaration" => {
            let declarator = child(node, &["variable_declaration"])
                .and_then(|d| child(&d, &["variable_declarator"]));
            let name = declarator
                .as_ref()
                .map_or(String::new(), |d| field_text(d, "name"));
            Def::new(Kind::Field, name, node)
                .until(declarator.and_then(|d| child(&d, &["="])))
                .step()
        }
        "enum_member_declaration" => Def::named(Kind::Variant, node).step(),
        "using_directive" => {
            let name = child_text(node, &["qualified_name", "identifier"]);
            Def::new(Kind::Import, name, node).step()
        }
        // Without a surrounding class, as in scripts.
        "global_statement" | "preproc_if" | "preproc_else" | "preproc_elif" => Step::Enter,
        "local_function_statement" => Def::named(function_kind(owner), node).step(),
        _ => Step::Skip,
    }
}

fn css<'t>(node: &Node<'t>) -> Step<'t> {
    let block = || child(node, &["block", "keyframe_block_list"]);
    match node.kind().as_ref() {
        "rule_set" => Def::new(Kind::Rule, child_text(node, &["selectors"]), node)
            .until(block())
            .containing(block())
            .step(),
        "import_statement" | "use_statement" | "forward_statement" => {
            Def::new(Kind::Import, one_line(&node.text()), node).step()
        }
        "keyframes_statement" => Def::new(Kind::Rule, child_text(node, &["keyframes_name"]), node)
            .until(block())
            .step(),
        "media_statement" | "supports_statement" | "at_rule" | "scope_statement" => {
            let text = node.text();
            let name = one_line(text.split('{').next().unwrap_or_default());
            Def::new(Kind::Rule, name, node)
                .until(block())
                .containing(block())
                .step()
        }
        // Ordinary properties are of no interest, but variables are.
        "declaration" => {
            let name = child_text(node, &["property_name"]);
            if name.starts_with("--") {
                Def::new(Kind::Field, name, node).step()
            } else {
                Step::Skip
            }
        }
        _ => Step::Skip,
    }
}

fn dart<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        "class_declaration" => container(Kind::Class, node),
        "mixin_declaration" => container(Kind::Trait, node),
        "extension_declaration" | "extension_type_declaration" => container(Kind::Impl, node),
        "enum_declaration" => container(Kind::Enum, node),
        "enum_entry" => Def::named(Kind::Variant, node).step(),
        "type_alias" => Def::new(Kind::Type, child_text(node, &["type_identifier"]), node).step(),
        "import_or_export" => {
            let uri = node.dfs().find(|n| n.kind() == "uri");
            let name = uri.map_or(String::new(), |uri| unquote(&uri.text()));
            Def::new(Kind::Import, name, node).step()
        }
        "member_declaration" => Step::Enter,
        "function_declaration"
        | "method_declaration"
        | "declaration"
        | "external_function_declaration"
        | "getter_declaration"
        | "setter_declaration" => {
            // The name is in one of many kinds of signatures, or else this
            // declares a field.
            let signature = node
                .children()
                .filter(|c| c.kind() != "annotation")
                .flat_map(|c| c.dfs().take(5).collect::<Vec<_>>())
                .find(|n| n.kind().ends_with("_signature") && n.kind() != "method_signature");
            if let Some(signature) = signature {
                let name = if signature.kind().contains("constructor") {
                    let text = signature.text();
                    let before = text.split('(').next().unwrap_or_default();
                    before.split_whitespace().last().unwrap_or_default().into()
                } else {
                    field_text(&signature, "name")
                };
                return Def::new(function_kind(owner), name, node)
                    .until(node.field("body"))
                    .until(child(node, &["initializers", "redirection"]))
                    .step();
            }
            dart_variable(node, value_kind(owner, false))
        }
        "top_level_variable_declaration" => {
            let is_const = node.child(0).is_some_and(|c| c.text().starts_with("const"));
            dart_variable(node, value_kind(owner, is_const))
        }
        _ => Step::Skip,
    }
}

fn dart_variable<'t>(node: &Node<'t>, kind: Kind) -> Step<'t> {
    let declared = node.dfs().find(|n| {
        matches!(
            n.kind().as_ref(),
            "initialized_identifier" | "static_final_declaration"
        )
    });
    let Some(declared) = declared else {
        return Step::Skip;
    };
    let name = declared.child(0);
    let name = name.map_or(String::new(), |n| one_line(&n.text()));
    Def::new(kind, name, node)
        .until(child(&declared, &["="]))
        .step()
}

/// In Elixir everything is a call of a macro.
fn elixir<'t>(node: &Node<'t>) -> Step<'t> {
    let is_attribute = node.kind() == "unary_operator";
    let call = if is_attribute {
        child(node, &["call"])
    } else {
        (node.kind() == "call").then(|| node.clone())
    };
    let Some(call) = call else {
        return Step::Skip;
    };
    let target = field_text(&call, "target");
    let arguments = child(&call, &["arguments"]);
    let first = arguments.as_ref().and_then(|a| a.named_children().next());
    let first_text = || {
        first
            .as_ref()
            .map_or(String::new(), |n| one_line(&n.text()))
    };
    // The name in `name`, `name(...)`, `name(...) when ...` and `name(...) :: ...`.
    let name = || {
        let mut current = first.clone();
        while let Some(node) = &current {
            current = match node.kind().as_ref() {
                "binary_operator" => node.field("left"),
                "call" => node.field("target"),
                _ => return one_line(&node.text()),
            };
        }
        String::new()
    };

    if is_attribute {
        return match target.as_str() {
            "type" | "typep" | "opaque" => Def::new(Kind::Type, name(), node).step(),
            "callback" | "macrocallback" => Def::new(Kind::Method, name(), node).step(),
            "doc" | "moduledoc" | "typedoc" | "spec" | "impl" | "behaviour" | "derive"
            | "enforce_keys" | "tag" | "describetag" | "moduletag" => Step::Skip,
            // Without arguments, this uses the value instead of defining it.
            _ if first.is_none() => Step::Skip,
            _ => {
                let mut def = Def::new(Kind::Const, target, node);
                if let Some(first) = &first {
                    def.signature.end = first.range().start;
                }
                def.step()
            }
        };
    }
    let body = child(&call, &["do_block"]);
    let inline = arguments.as_ref().and_then(|a| child(a, &["keywords"]));
    let is_inline = inline.as_ref().is_some_and(|k| k.text().starts_with("do:"));
    let def = |kind, name| {
        Def::new(kind, name, node)
            .until(body.clone())
            .until(inline.clone().filter(|_| is_inline))
    };
    match target.as_str() {
        "defmodule" => def(Kind::Module, first_text())
            .containing(body.clone())
            .step(),
        "defprotocol" => def(Kind::Trait, first_text())
            .containing(body.clone())
            .step(),
        "defimpl" => def(Kind::Impl, first_text())
            .containing(body.clone())
            .step(),
        "def" | "defp" | "defdelegate" => def(Kind::Function, name()).step(),
        "defmacro" | "defmacrop" | "defguard" | "defguardp" => def(Kind::Macro, name()).step(),
        "defstruct" | "defexception" => def(Kind::Struct, target).step(),
        "describe" => def(Kind::Module, unquote(&first_text()))
            .containing(body.clone())
            .step(),
        "test" => def(Kind::Function, unquote(&first_text())).step(),
        "use" | "import" | "alias" | "require" => def(Kind::Import, first_text()).step(),
        _ => Step::Skip,
    }
}

fn haskell<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        "imports" | "declarations" => Step::Enter,
        "import" => Def::new(Kind::Import, child_text(node, &["module"]), node).step(),
        "data_type" | "newtype" => {
            let constructors = node.field("constructors");
            Def::named(Kind::Type, node)
                .until(child(node, &["="]))
                .containing(constructors)
                .step()
        }
        "data_constructor" => {
            let name = node
                .dfs()
                .find(|n| n.kind() == "constructor")
                .map_or(String::new(), |n| one_line(&n.text()));
            Def::new(Kind::Variant, name, node).step()
        }
        "type_synonym" | "type_synomym" | "type_family" => Def::named(Kind::Type, node).step(),
        "class" => Def::named(Kind::Trait, node)
            .until(child(node, &["where"]))
            .containing(node.field("declarations"))
            .step(),
        "instance" => Def::named(Kind::Impl, node)
            .until(child(node, &["where"]))
            .containing(node.field("declarations"))
            .step(),
        // The type signature comes first, followed by any number of equations.
        "signature" => Def::named(function_kind(owner), node).step(),
        "function" | "bind" => {
            let kind = if node.kind() == "function" {
                Kind::Function
            } else {
                Kind::Var
            };
            let kind = if owner.is_some() { Kind::Method } else { kind };
            Step::Continue(Def::named(kind, node).until(node.field("match")))
        }
        _ => Step::Skip,
    }
}

fn hcl<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        "body" => Step::Enter,
        "block" => {
            // `resource "aws_instance" "web"` is referred to by its labels.
            let labels: Vec<_> = node
                .named_children()
                .filter(|c| c.kind() == "string_lit")
                .map(|label| unquote(&label.text()))
                .collect();
            let name = if labels.is_empty() {
                child_text(node, &["identifier"])
            } else {
                labels.join(".")
            };
            let mut def = Def::new(Kind::Block, name, node)
                .until(child(node, &["block_start"]))
                .containing(child(node, &["body"]));
            def.is_detail = owner.is_some();
            def.step()
        }
        "attribute" => {
            let name = child_text(node, &["identifier"]);
            assigned(value_kind(owner, false), name, node).step()
        }
        _ => Step::Skip,
    }
}

fn json<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        "object" => Step::Enter,
        "pair" => {
            let value = node.field("value");
            let object = value.filter(|v| v.kind() == "object");
            key(node, owner, object, 1)
        }
        _ => Step::Skip,
    }
}

fn yaml<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        "document" | "block_node" | "block_mapping" => Step::Enter,
        "block_mapping_pair" => {
            let value = node.field("value");
            let mapping = value.and_then(|v| child(&v, &["block_mapping"]));
            // The second level is what tells jobs and services apart.
            key(node, owner, mapping, 2)
        }
        _ => Step::Skip,
    }
}

fn kotlin<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    let body = || child(node, &["class_body", "enum_class_body", "function_body"]);
    let name = || child_text(node, &["type_identifier", "simple_identifier"]);
    let container = |kind, name: String| {
        Def::new(kind, name, node)
            .until(body())
            .containing(body())
            .step()
    };
    match node.kind().as_ref() {
        "class_declaration" => {
            let kind = if child(node, &["interface"]).is_some() {
                Kind::Interface
            } else if child(node, &["enum_class_body", "enum"]).is_some() {
                Kind::Enum
            } else {
                Kind::Class
            };
            container(kind, name())
        }
        "object_declaration" => container(Kind::Module, name()),
        "companion_object" => container(Kind::Module, "Companion".into()),
        "function_declaration" => {
            let mut def = Def::new(function_kind(owner), name(), node).until(body());
            def.owner = child(node, &["receiver_type"]).map(|ty| one_line(&ty.text()));
            def.step()
        }
        "secondary_constructor" => Def::new(Kind::Method, "constructor", node)
            .until(child(node, &[":", "statements", "{"]))
            .step(),
        "property_declaration" => {
            let variable = child(node, &["variable_declaration"]);
            let name = variable.map_or(String::new(), |v| child_text(&v, &["simple_identifier"]));
            let is_const = child_text(node, &["binding_pattern_kind"]) == "val";
            assigned(value_kind(owner, is_const), name, node)
                .until(child(node, &["property_delegate", "getter", "setter"]))
                .step()
        }
        "type_alias" => Def::new(Kind::Type, name(), node).step(),
        "enum_entry" => Def::new(Kind::Variant, name(), node)
            .until(child(node, &["class_body"]))
            .step(),
        "import_list" => Step::Enter,
        "import_header" => Def::new(Kind::Import, child_text(node, &["identifier"]), node).step(),
        _ => Step::Skip,
    }
}

fn lua<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        "function_declaration" => {
            let name = field_text(node, "name");
            let kind = if name.contains(':') {
                Kind::Method
            } else {
                function_kind(owner)
            };
            let owner = name.rsplit_once([':', '.']).map(|(o, _)| o.to_owned());
            // One without statements has no body to stop at.
            let mut def = Def::new(kind, name, node)
                .until(node.field("body"))
                .until(child(node, &["end"]));
            def.owner = owner;
            def.step()
        }
        // `local x = ...`
        "variable_declaration" if child(node, &["assignment_statement"]).is_some() => Step::Wrap,
        "assignment_statement" => {
            let name = child_text(node, &["variable_list"]);
            let value = child(node, &["expression_list"]).and_then(|list| list.field("value"));
            let kind = value.as_ref().map(|v| v.kind().into_owned());
            match kind.as_deref() {
                Some("function_definition") => {
                    let owner = name.rsplit_once('.').map(|(o, _)| o.to_owned());
                    let mut def = lua_function(function_kind(None), name, node, value);
                    def.owner = owner;
                    def.step()
                }
                Some("table_constructor") => {
                    assigned(Kind::Var, name, node).containing(value).step()
                }
                Some("function_call")
                    if value.is_some_and(|v| field_text(&v, "name") == "require") =>
                {
                    Def::new(Kind::Import, name, node).step()
                }
                _ => assigned(Kind::Var, name, node).step(),
            }
        }
        "field" => {
            let name = field_text(node, "name");
            let value = node.field("value");
            if name.is_empty() {
                Step::Skip
            } else if value
                .as_ref()
                .is_some_and(|v| v.kind() == "function_definition")
            {
                lua_function(Kind::Method, name, node, value).step()
            } else {
                assigned(Kind::Field, name, node).step()
            }
        }
        "do_statement" | "block" => Step::Enter,
        _ => Step::Skip,
    }
}

/// `node` assigns the function `value` to `name`.
fn lua_function<'t>(kind: Kind, name: String, node: &Node<'t>, value: Option<Node<'t>>) -> Def<'t> {
    let end = value
        .as_ref()
        .and_then(|v| v.field("body").or_else(|| child(v, &["end"])));
    Def::new(kind, name, node).until(end)
}

fn nix<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        "let_expression"
        | "attrset_expression"
        | "rec_attrset_expression"
        | "let_attrset_expression"
        | "function_expression"
        | "with_expression"
        | "assert_expression"
        | "parenthesized_expression"
        | "binding_set" => Step::Enter,
        "binding" => {
            let name = field_text(node, "attrpath");
            let value = node.field("expression");
            let kind = value.as_ref().map(|v| v.kind().into_owned());
            match kind.as_deref() {
                Some("function_expression") => {
                    // Show the arguments, of which there may be several.
                    let mut body = value;
                    while let Some(function) = &body
                        && function.kind() == "function_expression"
                    {
                        body = function.field("body");
                    }
                    Def::new(Kind::Function, name, node).until(body).step()
                }
                Some("attrset_expression" | "rec_attrset_expression") => {
                    assigned(value_kind(owner, false), name, node)
                        .containing(value)
                        .step()
                }
                _ => assigned(value_kind(owner, false), name, node).step(),
            }
        }
        _ => Step::Skip,
    }
}

fn php<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        // Usually it has no body, and applies to the rest of the file.
        "namespace_definition" if node.field("body").is_some() => container(Kind::Module, node),
        "class_declaration" => container(Kind::Class, node),
        "interface_declaration" => container(Kind::Interface, node),
        "trait_declaration" => container(Kind::Trait, node),
        "enum_declaration" => container(Kind::Enum, node),
        "function_definition" | "method_declaration" => {
            Def::named(function_kind(owner), node).step()
        }
        "const_declaration" => {
            let element = child(node, &["const_element"]);
            let name = element
                .as_ref()
                .map_or(String::new(), |e| child_text(e, &["name"]));
            Def::new(Kind::Const, name, node)
                .until(element.and_then(|e| child(&e, &["="])))
                .step()
        }
        "property_declaration" => {
            let element = child(node, &["property_element"]);
            let name = element
                .as_ref()
                .map_or(String::new(), |e| field_text(e, "name"));
            Def::new(Kind::Field, name, node)
                .until(element.and_then(|e| child(&e, &["="])))
                .step()
        }
        "enum_case" => Def::named(Kind::Variant, node).step(),
        "namespace_use_declaration" => {
            let clause = node.dfs().find(|n| n.kind() == "qualified_name");
            let name = clause.map_or(String::new(), |c| one_line(&c.text()));
            Def::new(Kind::Import, name, node).step()
        }
        "use_declaration" => {
            let name = child_text(node, &["name", "qualified_name"]);
            Def::new(Kind::Import, name, node).step()
        }
        "if_statement" | "else_clause" | "compound_statement" => Step::Enter,
        _ => Step::Skip,
    }
}

fn ruby<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    // Methods may lack a body, or have one that starts after a `=` or `;`.
    let method = |kind| {
        Def::named(kind, node)
            .until(child(node, &[";", "=", "end"]))
            .step()
    };
    match node.kind().as_ref() {
        "module" => Def::named(Kind::Module, node)
            .until(child(node, &[";", "comment", "end"]))
            .containing(node.field("body"))
            .step(),
        "class" => Def::named(Kind::Class, node)
            .until(child(node, &[";", "comment", "end"]))
            .containing(node.field("body"))
            .step(),
        "singleton_class" | "body_statement" => Step::Enter,
        "method" => method(function_kind(owner)),
        "singleton_method" => method(Kind::Method),
        "assignment" => {
            let left = node.field("left");
            if !left.is_some_and(|l| l.kind() == "constant") {
                return Step::Skip;
            }
            let name = field_text(node, "left");
            let value = node.field("right");
            let block = value.and_then(|v| child(&v, &["do_block", "block"]));
            match block {
                // `Point = Struct.new(:x) do`
                Some(block) => Def::new(Kind::Class, name, node)
                    .until(Some(block.clone()))
                    .containing(block.field("body"))
                    .step(),
                None => assigned(Kind::Const, name, node).step(),
            }
        }
        "call" => {
            let arguments = node.field("arguments");
            let first = arguments.as_ref().and_then(|a| a.named_children().next());
            let first = first.map_or(String::new(), |n| unquote(&n.text()));
            match field_text(node, "method").as_str() {
                "require" | "require_relative" | "load" | "autoload" | "include" | "extend"
                | "prepend"
                    if node.field("receiver").is_none() =>
                {
                    Def::new(Kind::Import, first, node).step()
                }
                "attr_reader" | "attr_writer" | "attr_accessor" => {
                    let Some(arguments) = arguments else {
                        return Step::Skip;
                    };
                    let head = node.range().start..arguments.range().start;
                    let define = |symbol: Node<'t>| {
                        let name = symbol.text().trim_start_matches(':').to_owned();
                        Def::new(Kind::Field, name, &symbol).after(head.clone())
                    };
                    Step::Define(arguments.named_children().map(define).collect())
                }
                // Visibility can be given a definition to apply to.
                "private" | "protected" | "public" | "private_class_method" | "module_function"
                    if arguments.is_some() =>
                {
                    Step::Wrap
                }
                _ => Step::Skip,
            }
        }
        "argument_list" => Step::Wrap,
        "if" | "unless" | "then" | "else" => Step::Enter,
        _ => Step::Skip,
    }
}

fn scala<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        "package_clause" if node.field("body").is_some() => container(Kind::Module, node),
        "class_definition" => container(Kind::Class, node),
        "trait_definition" => container(Kind::Trait, node),
        "object_definition" | "package_object" => container(Kind::Module, node),
        "enum_definition" => container(Kind::Enum, node),
        "given_definition" => container(Kind::Impl, node),
        "function_definition" | "function_declaration" => {
            Def::named(function_kind(owner), node).step()
        }
        "val_definition" | "val_declaration" | "var_definition" | "var_declaration" => {
            let name = match node.field("pattern") {
                Some(pattern) => one_line(&pattern.text()),
                None => field_text(node, "name"),
            };
            let is_const = node.kind().starts_with("val");
            assigned(value_kind(owner, is_const), name, node).step()
        }
        "type_definition" => Def::named(Kind::Type, node).step(),
        "simple_enum_case" | "full_enum_case" => Def::named(Kind::Variant, node).step(),
        "import_declaration" => {
            let text = one_line(&node.text());
            let name = text.trim_start_matches("import ").to_owned();
            Def::new(Kind::Import, name, node).step()
        }
        "extension_definition" => Step::Wrap,
        "enum_case_definitions" | "template_body" => Step::Enter,
        _ => Step::Skip,
    }
}

fn solidity<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        "contract_declaration" => container(Kind::Class, node),
        "interface_declaration" => container(Kind::Interface, node),
        "library_declaration" => container(Kind::Module, node),
        "struct_declaration" => container(Kind::Struct, node),
        "enum_declaration" => container(Kind::Enum, node),
        "function_definition" | "modifier_definition" => {
            Def::named(function_kind(owner), node).step()
        }
        "constructor_definition" | "fallback_receive_definition" => {
            let name = node.child(0).map_or(String::new(), |c| one_line(&c.text()));
            let name = name.split('(').next().unwrap_or_default().to_owned();
            Def::new(Kind::Method, name, node)
                .until(node.field("body"))
                .step()
        }
        "event_definition" | "error_declaration" | "user_defined_type_definition" => {
            Def::named(Kind::Type, node).step()
        }
        "constant_variable_declaration" => Def::named(Kind::Const, node)
            .until(child(node, &["="]))
            .step(),
        "state_variable_declaration" | "struct_member" => Def::named(Kind::Field, node)
            .until(child(node, &["="]))
            .step(),
        "enum_value" => Def::new(Kind::Variant, one_line(&node.text()), node).step(),
        "import_directive" => {
            Def::new(Kind::Import, unquote(&child_text(node, &["string"])), node).step()
        }
        _ => Step::Skip,
    }
}

fn swift<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    match node.kind().as_ref() {
        // Everything that has members is a class to the grammar.
        "class_declaration" => {
            let kind = match child_text(node, &["struct", "enum", "extension"]).as_str() {
                "struct" => Kind::Struct,
                "enum" => Kind::Enum,
                "extension" => Kind::Impl,
                _ => Kind::Class,
            };
            container(kind, node)
        }
        "protocol_declaration" => container(Kind::Interface, node),
        "function_declaration" => Def::named(function_kind(owner), node).step(),
        "protocol_function_declaration" => Def::named(Kind::Method, node).step(),
        "init_declaration" | "deinit_declaration" | "subscript_declaration" => {
            let name = child_text(node, &["init", "deinit", "subscript"]);
            Def::new(Kind::Method, name, node)
                .until(node.field("body"))
                .until(child(node, &["computed_property"]))
                .step()
        }
        "property_declaration" | "protocol_property_declaration" => {
            let is_const = child_text(node, &["value_binding_pattern"]) == "let";
            let name = field_text(node, "name");
            let name = name.trim_start_matches("var ").to_owned();
            assigned(value_kind(owner, is_const), name, node)
                .until(child(
                    node,
                    &[
                        "computed_property",
                        "willset_didset_block",
                        "protocol_property_requirements",
                    ],
                ))
                .step()
        }
        "typealias_declaration" | "associatedtype_declaration" => {
            Def::named(Kind::Type, node).step()
        }
        // `case a, b` defines several.
        "enum_entry" => {
            let names: Vec<_> = node.field_children("name").collect();
            let name = names
                .iter()
                .map(|n| one_line(&n.text()))
                .collect::<Vec<_>>()
                .join(", ");
            Def::new(Kind::Variant, name, node).step()
        }
        "import_declaration" => {
            Def::new(Kind::Import, child_text(node, &["identifier"]), node).step()
        }
        _ => Step::Skip,
    }
}

fn zig<'t>(node: &Node<'t>, owner: Option<Kind>) -> Step<'t> {
    let name = || child_text(node, &["identifier"]);
    match node.kind().as_ref() {
        "function_declaration" => Def::named(function_kind(owner), node).step(),
        "variable_declaration" => {
            // Types are values, so they are declared like any other constant.
            let ty = child(
                node,
                &[
                    "struct_declaration",
                    "enum_declaration",
                    "union_declaration",
                    "opaque_declaration",
                    "error_set_declaration",
                ],
            );
            if let Some(ty) = ty {
                let kind = match ty.kind().as_ref() {
                    "enum_declaration" | "error_set_declaration" => Kind::Enum,
                    "union_declaration" => Kind::Union,
                    _ => Kind::Struct,
                };
                return Def::new(kind, name(), node)
                    .until(child(&ty, &["{"]))
                    .containing(Some(ty))
                    .step();
            }
            let is_import = child(node, &["builtin_function"])
                .is_some_and(|f| child_text(&f, &["builtin_identifier"]) == "@import");
            if is_import {
                return Def::new(Kind::Import, name(), node).step();
            }
            let is_const = child(node, &["const"]).is_some();
            let kind = if is_const { Kind::Const } else { Kind::Var };
            assigned(kind, name(), node).step()
        }
        "container_field" => {
            let kind = if owner == Some(Kind::Enum) {
                Kind::Variant
            } else {
                Kind::Field
            };
            Def::named(kind, node).step()
        }
        // The members of an error set.
        "identifier" if owner == Some(Kind::Enum) => {
            Def::new(Kind::Variant, one_line(&node.text()), node).step()
        }
        "test_declaration" => {
            let name = unquote(&child_text(node, &["string", "identifier"]));
            Def::new(Kind::Function, name, node)
                .until(child(node, &["block"]))
                .step()
        }
        _ => Step::Skip,
    }
}
