//! The R reader: Rd source to [`Topic`].
//!
//! Section dispatch and the inline tag mapping follow rd2qmd
//! (`crates/rd2qmd-core/`), MIT licensed, Copyright (c) 2026 rd2md authors.
//! See NOTICE.md.

use rd_ast::{RdDocument, RdNode, RdTag};

use crate::ir::{Align, Block, Example, Inline, LinkDest, Param, Section, Target, Term, Topic};

/// Parse Rd source and convert it to a [`Topic`].
pub fn parse(source: &str) -> Result<Topic, rd_source::ParseError> {
    let document = rd_source::parse(source.as_bytes())?.into_parts().0;
    Ok(from_document(&document))
}

/// Convert an already-parsed Rd document to a [`Topic`].
pub fn from_document(document: &RdDocument) -> Topic {
    let mut topic = Topic {
        lang: Some("r".to_owned()),
        ..Topic::default()
    };

    for node in document.nodes() {
        let Some(tagged) = node.as_tagged() else {
            continue;
        };
        let children = tagged.children();
        match tagged.tag() {
            RdTag::Name => topic.name = plain_text(children).trim().to_owned(),
            RdTag::Title => topic.title = inlines(children),
            RdTag::Alias => topic.aliases.push(plain_text(children).trim().to_owned()),
            RdTag::Keyword => topic.keywords.push(plain_text(children).trim().to_owned()),
            RdTag::Concept => topic.keywords.push(plain_text(children).trim().to_owned()),
            RdTag::Usage => {
                let code = usage_text(children);
                let code = code.trim();
                if !code.is_empty() {
                    topic.signature = Some(code.to_owned());
                }
            }
            RdTag::Description => topic.description = blocks(children),
            RdTag::Details => topic.details = blocks(children),
            RdTag::Value => topic.value = blocks(children),
            RdTag::Note => topic.note = blocks(children),
            RdTag::Author => topic.author = blocks(children),
            RdTag::References => topic.references = blocks(children),
            RdTag::SeeAlso => topic.seealso = blocks(children),
            RdTag::Arguments => topic.params = params(children),
            RdTag::Examples => topic.examples = examples(children),
            RdTag::Section => {
                // `\section{title}{body}`: the title is the option-like first
                // group, the body the second.
                let groups = groups(children);
                if groups.len() >= 2 {
                    topic.sections.push(Section {
                        title: inlines(&groups[0]),
                        body: blocks(&groups[1]),
                    });
                }
            }
            RdTag::Format | RdTag::Source => {
                topic.sections.push(Section {
                    title: vec![Inline::text(match tagged.tag() {
                        RdTag::Format => "Format",
                        _ => "Source",
                    })],
                    body: blocks(children),
                });
            }
            _ => {}
        }
    }

    topic
}

/// Split a node list into its positional argument groups.
fn groups(nodes: &[RdNode]) -> Vec<Vec<RdNode>> {
    nodes
        .iter()
        .filter_map(|node| node.as_group().map(|g| g.children().to_vec()))
        .collect()
}

/// `\arguments{ \item{name}{description} ... }`
fn params(nodes: &[RdNode]) -> Vec<Param> {
    let mut out = Vec::new();
    for node in nodes {
        let Some(tagged) = node.as_tagged() else {
            continue;
        };
        if tagged.tag() != &RdTag::Item {
            continue;
        }
        let parts = groups(tagged.children());
        if parts.len() < 2 {
            continue;
        }
        let names = plain_text(&parts[0])
            .split(',')
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect();
        out.push(Param {
            names,
            ty: None,
            default: None,
            optional: false,
            body: blocks(&parts[1]),
        });
    }
    out
}

fn examples(nodes: &[RdNode]) -> Vec<Example> {
    let mut out = Vec::new();
    let mut runnable = String::new();

    for node in nodes {
        match node {
            RdNode::Tagged(tagged)
                if matches!(
                    tagged.tag(),
                    RdTag::DontRun | RdTag::DontTest | RdTag::DontShow | RdTag::TestOnly
                ) =>
            {
                let code = plain_text(tagged.children());
                if !code.trim().is_empty() {
                    // Flush what precedes so example order is preserved.
                    push_example(&mut out, &mut runnable, true);
                    out.push(Example {
                        code: code.trim().to_owned(),
                        run: false,
                    });
                }
            }
            other => runnable.push_str(&plain_text(std::slice::from_ref(other))),
        }
    }
    push_example(&mut out, &mut runnable, true);
    out
}

fn push_example(out: &mut Vec<Example>, buffer: &mut String, run: bool) {
    let code = buffer.trim();
    if !code.is_empty() {
        out.push(Example {
            code: code.to_owned(),
            run,
        });
    }
    buffer.clear();
}

// -- blocks ---------------------------------------------------------------

/// Convert a node list to blocks, grouping inline runs into paragraphs on
/// blank lines.
fn blocks(nodes: &[RdNode]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut pending: Vec<Inline> = Vec::new();

    for node in nodes {
        if let Some(block) = as_block(node) {
            flush_paragraph(&mut out, &mut pending);
            out.push(block);
            continue;
        }

        if let RdNode::Text(text) = node {
            // A blank line ends the paragraph.
            let mut parts = text.split("\n\n").peekable();
            while let Some(part) = parts.next() {
                let collapsed = collapse(part);
                // A separator between two inline nodes is worth one space; the
                // same whitespace at the start of a paragraph is not.
                if !collapsed.is_empty() && !(collapsed.trim().is_empty() && pending.is_empty()) {
                    pending.push(Inline::Text(collapsed));
                }
                if parts.peek().is_some() {
                    flush_paragraph(&mut out, &mut pending);
                }
            }
            continue;
        }

        pending.extend(inlines(std::slice::from_ref(node)));
    }

    flush_paragraph(&mut out, &mut pending);
    out
}

fn flush_paragraph(out: &mut Vec<Block>, pending: &mut Vec<Inline>) {
    while matches!(pending.last(), Some(Inline::Text(t)) if t.trim().is_empty()) {
        pending.pop();
    }
    if pending.is_empty() {
        return;
    }
    out.push(Block::Paragraph(std::mem::take(pending)));
}

/// A block-level Rd construct, or `None` if the node is inline.
fn as_block(node: &RdNode) -> Option<Block> {
    let tagged = node.as_tagged()?;
    let children = tagged.children();
    match tagged.tag() {
        RdTag::Itemize => Some(Block::List {
            ordered: false,
            items: list_items(children),
        }),
        RdTag::Enumerate => Some(Block::List {
            ordered: true,
            items: list_items(children),
        }),
        RdTag::Describe => Some(Block::Terms(terms(children))),
        RdTag::Preformatted => Some(Block::Code {
            lang: None,
            value: plain_text(children).trim_end().to_owned(),
        }),
        RdTag::Deqn => Some(Block::DisplayMath(latex_of(tagged.children()))),
        RdTag::Tabular => Some(table(children)),
        RdTag::Out => Some(Block::Html(plain_text(children))),
        RdTag::If | RdTag::IfElse => {
            let (target, then, otherwise) = conditional_parts(children)?;
            match target {
                // Both targets, or an unrecognised condition: keep the content
                // without a guard rather than emitting `if c [x] else [x]`.
                None => Some(Block::Group(blocks(&then))),
                Some(target) => Some(Block::Targeted {
                    target,
                    then: blocks(&then),
                    otherwise: blocks(&otherwise),
                }),
            }
        }
        // `#ifdef unix` selects on the build platform, which Typst has no
        // notion of. The content is kept: dropping it would lose documentation
        // on the very platform it was written for.
        RdTag::IfDef | RdTag::IfNDef => Some(Block::Group(blocks(&platform_parts(children)))),
        RdTag::Subsection => {
            let parts = groups(children);
            if parts.len() >= 2 {
                // Rendered as a heading followed by its body; the body blocks
                // are hoisted, since the IR has no nested-section block.
                let mut out = vec![Block::Heading {
                    level: 2,
                    content: inlines(&parts[0]),
                }];
                out.extend(blocks(&parts[1]));
                Some(Block::Group(out))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Resolve an Rd output-format condition to a Typst target.
///
/// Rd names an output format; Typst compiles one document to several. `html`
/// and `latex` map onto Typst's two targets. `text` is for plain-text output
/// only and has no Typst equivalent, so it renders in neither. An unrecognised
/// condition yields `None`, and the caller keeps the content unconditionally
/// rather than dropping it.
fn condition_target(condition: &str) -> Option<Option<Target>> {
    let mut html = false;
    let mut print = false;
    let mut known = false;

    for part in condition.split(',') {
        match part.trim() {
            "html" => {
                html = true;
                known = true;
            }
            "latex" | "pdf" => {
                print = true;
                known = true;
            }
            "text" => known = true,
            "" => {}
            // An unknown condition is not a reason to hide content.
            _ => return None,
        }
    }

    if !known {
        return None;
    }
    Some(match (html, print) {
        (true, true) => None, // both targets: unconditional
        (true, false) => Some(Target::Html),
        (false, true) => Some(Target::Print),
        (false, false) => Some(Target::Html), // `text` only: neither target
    })
}

/// `\if{fmt}{then}` and `\ifelse{fmt}{then}{else}`.
///
/// Both branches are kept and guarded with Typst's `target()`, rather than one
/// being resolved away here: the same document compiles to both PDF and HTML.
fn conditional_parts(children: &[RdNode]) -> Option<(Option<Target>, Vec<RdNode>, Vec<RdNode>)> {
    let parts = groups(children);
    if parts.len() < 2 {
        return None;
    }
    let target = condition_target(plain_text(&parts[0]).trim())?;
    let otherwise = parts.get(2).cloned().unwrap_or_default();
    Some((target, parts[1].clone(), otherwise))
}

/// `#ifdef unix` / `#ifndef windows`.
///
/// These select on the *build platform*, which Typst has no notion of, so the
/// content is kept unconditionally. Dropping it would lose documentation on
/// the platform it was written for.
fn platform_parts(children: &[RdNode]) -> Vec<RdNode> {
    let parts = groups(children);
    parts.get(1).cloned().unwrap_or_default()
}
/// Split `\itemize`/`\enumerate` children into items.
///
/// Unlike `\describe` and `\arguments`, `\item` here is a zero-arity marker:
/// the item's content follows it as siblings, up to the next marker.
fn list_items(nodes: &[RdNode]) -> Vec<Vec<Block>> {
    let mut items: Vec<Vec<RdNode>> = Vec::new();
    for node in nodes {
        let is_marker = node
            .as_tagged()
            .is_some_and(|tagged| tagged.tag() == &RdTag::Item);
        if is_marker {
            items.push(Vec::new());
        } else if let Some(current) = items.last_mut() {
            current.push(node.clone());
        }
        // Content before the first marker is not part of any item.
    }
    items.iter().map(|item| blocks(item)).collect()
}

fn terms(nodes: &[RdNode]) -> Vec<Term> {
    nodes
        .iter()
        .filter_map(|node| node.as_tagged())
        .filter(|tagged| tagged.tag() == &RdTag::Item)
        .filter_map(|tagged| {
            let parts = groups(tagged.children());
            (parts.len() >= 2).then(|| Term {
                term: inlines(&parts[0]),
                body: blocks(&parts[1]),
            })
        })
        .collect()
}

/// `\tabular{lcr}{ a \tab b \cr ... }`
///
/// Both the column spec and the cells arrive as positional groups, not as a
/// tag option.
fn table(nodes: &[RdNode]) -> Block {
    let parts = groups(nodes);
    let spec = parts.first().map(|g| plain_text(g)).unwrap_or_default();
    let cells: &[RdNode] = parts.get(1).map(Vec::as_slice).unwrap_or(nodes);

    let align = spec
        .trim()
        .chars()
        .filter_map(|c| match c {
            'l' => Some(Align::Left),
            'c' => Some(Align::Center),
            'r' => Some(Align::Right),
            _ => None,
        })
        .collect();

    let mut rows: Vec<Vec<Vec<Inline>>> = Vec::new();
    let mut row: Vec<Vec<Inline>> = Vec::new();
    let mut cell: Vec<RdNode> = Vec::new();

    for node in cells {
        match node.as_tagged().map(|t| t.tag()) {
            Some(RdTag::Tab) => {
                row.push(inlines(&cell));
                cell.clear();
            }
            Some(RdTag::Cr) => {
                row.push(inlines(&cell));
                cell.clear();
                rows.push(std::mem::take(&mut row));
            }
            _ => cell.push(node.clone()),
        }
    }
    if !cell.is_empty() {
        row.push(inlines(&cell));
    }
    if !row.is_empty() {
        rows.push(row);
    }
    // Trailing `\cr` produces a final empty row.
    rows.retain(|row| row.iter().any(|cell| !cell.is_empty()));

    Block::Table { align, rows }
}

// -- inlines --------------------------------------------------------------

fn inlines(nodes: &[RdNode]) -> Vec<Inline> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            RdNode::Text(text) => out.push(Inline::Text(collapse(text))),
            RdNode::RCode(code) | RdNode::Verb(code) => out.push(Inline::Code(code.clone())),
            RdNode::Comment(_) => {}
            RdNode::Group(group) => out.extend(inlines(group.children())),
            RdNode::Raw(_) => {}
            RdNode::Tagged(tagged) => {
                let children = tagged.children();
                match tagged.tag() {
                    RdTag::Code
                    | RdTag::Samp
                    | RdTag::Kbd
                    | RdTag::Env
                    | RdTag::Command
                    | RdTag::Option
                    | RdTag::File
                    | RdTag::Var => out.push(Inline::Code(plain_text(children))),
                    RdTag::Emph | RdTag::Cite | RdTag::Dfn => {
                        out.push(Inline::Emph(inlines(children)))
                    }
                    RdTag::Strong | RdTag::Bold => out.push(Inline::Strong(inlines(children))),
                    RdTag::Pkg | RdTag::Acronym | RdTag::Abbr => {
                        out.extend(inlines(children));
                    }
                    RdTag::CranPkg => {
                        let pkg = plain_text(children);
                        out.push(Inline::Link {
                            dest: LinkDest::Url(format!(
                                "https://CRAN.R-project.org/package={pkg}"
                            )),
                            children: vec![Inline::Code(pkg)],
                        });
                    }
                    RdTag::SQuote => out.push(Inline::Text(format!(
                        "\u{2018}{}\u{2019}",
                        plain_text(children)
                    ))),
                    RdTag::DQuote => out.push(Inline::Text(format!(
                        "\u{201c}{}\u{201d}",
                        plain_text(children)
                    ))),
                    RdTag::Url => {
                        let url = plain_text(children);
                        out.push(Inline::Link {
                            dest: LinkDest::Url(url),
                            children: Vec::new(),
                        });
                    }
                    RdTag::Email => out.push(Inline::Link {
                        dest: LinkDest::Email(plain_text(children)),
                        children: Vec::new(),
                    }),
                    RdTag::Doi => out.push(Inline::Link {
                        dest: LinkDest::Doi(plain_text(children)),
                        children: Vec::new(),
                    }),
                    RdTag::Href => {
                        // `\href{url}{text}`
                        let parts = groups(children);
                        let (url, text) = match parts.len() {
                            0 => (plain_text(children), Vec::new()),
                            1 => (plain_text(&parts[0]), Vec::new()),
                            _ => (plain_text(&parts[0]), inlines(&parts[1])),
                        };
                        out.push(Inline::Link {
                            dest: LinkDest::Url(url),
                            children: text,
                        });
                    }
                    RdTag::Link | RdTag::LinkS4Class => {
                        let topic = plain_text(children);
                        // `\link[pkg]{topic}` and `\link[pkg:dest]{topic}`
                        let package = tagged.option().map(plain_text).and_then(|opt| {
                            let opt = opt.trim().to_owned();
                            opt.split(':')
                                .next()
                                .map(str::to_owned)
                                .filter(|p| !p.is_empty())
                        });
                        out.push(Inline::Link {
                            dest: LinkDest::Topic {
                                package,
                                topic: topic.clone(),
                            },
                            children: vec![Inline::Code(topic)],
                        });
                    }
                    RdTag::Eqn => out.push(Inline::Math(latex_of(children))),
                    RdTag::Sexpr => {
                        // R code needing a live session. Shown, not evaluated.
                        out.push(Inline::Sexpr(plain_text(children).trim().to_owned()))
                    }
                    RdTag::If | RdTag::IfElse => match conditional_parts(children) {
                        Some((None, then, _)) => out.extend(inlines(&then)),
                        Some((Some(target), then, otherwise)) => out.push(Inline::Targeted {
                            target,
                            then: inlines(&then),
                            otherwise: inlines(&otherwise),
                        }),
                        None => out.extend(inlines(children)),
                    },
                    RdTag::IfDef | RdTag::IfNDef => out.extend(inlines(&platform_parts(children))),
                    RdTag::Verb => out.push(Inline::Verb(plain_text(children))),
                    RdTag::Dots | RdTag::LDots => out.push(Inline::Code("...".to_owned())),
                    RdTag::Sspace => out.push(Inline::Text(" ".to_owned())),
                    RdTag::Enc => {
                        // `\enc{encoded}{ascii}`: prefer the encoded form.
                        let parts = groups(children);
                        if parts.is_empty() {
                            out.extend(inlines(children));
                        } else {
                            out.extend(inlines(&parts[0]));
                        }
                    }
                    // Unknown or structural: descend rather than drop.
                    _ => out.extend(inlines(children)),
                }
            }
            // `RdNode` is non-exhaustive: a future leaf kind is skipped.
            _ => {}
        }
    }
    out
}

/// `\eqn{latex}{ascii}` keeps the LaTeX form; the ASCII fallback is dropped.
fn latex_of(children: &[RdNode]) -> String {
    let parts = groups(children);
    if parts.is_empty() {
        plain_text(children).trim().to_owned()
    } else {
        plain_text(&parts[0]).trim().to_owned()
    }
}

/// Marks the generic of a method in usage text, until its call is rewritten.
const METHOD_MARK: char = '\u{0}';

/// `\usage` as R shows it: a method entry `\method{generic}{class}(args)` (or
/// `\S3method`, `\S4method`) becomes a comment naming the class, then the call
/// as a user writes it, `generic(args)`, or `x %*% y` and `x[i, j]` for
/// operators.
fn usage_text(nodes: &[RdNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        let method = node.as_tagged().and_then(|tagged| {
            let s4 = match tagged.tag() {
                RdTag::Method | RdTag::S3Method => false,
                RdTag::S4Method => true,
                _ => return None,
            };
            let parts = groups(tagged.children());
            (parts.len() >= 2).then(|| {
                (
                    plain_text(&parts[0]).trim().to_owned(),
                    plain_text(&parts[1]).trim().to_owned(),
                    s4,
                )
            })
        });
        match method {
            Some((generic, class, s4)) => {
                if s4 {
                    out.push_str(&format!("## S4 method for signature '{class}'\n"));
                } else {
                    out.push_str(&format!("## S3 method for class '{class}'\n"));
                }
                out.push(METHOD_MARK);
                out.push_str(&generic);
                out.push(METHOD_MARK);
            }
            None => push_plain(std::slice::from_ref(node), &mut out),
        }
    }
    rewrite_method_calls(&out)
}

/// Replace each marked `generic` followed by `(args)` with the call.
fn rewrite_method_calls(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(METHOD_MARK) {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find(METHOD_MARK) else {
            out.push_str(after);
            return out;
        };
        let generic = &after[..end];
        let tail = &after[end + 1..];
        match call_arguments(tail) {
            Some((args, used)) => {
                out.push_str(&method_call(generic, &args));
                rest = &tail[used..];
            }
            None => {
                out.push_str(generic);
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The arguments of `(a, b = f(1, 2), ...)` at the start of `text`, split at
/// top-level commas, and the length of the parenthesized text.
fn call_arguments(text: &str) -> Option<(Vec<String>, usize)> {
    if !text.starts_with('(') {
        return None;
    }
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut args = Vec::new();
    let mut current = String::new();
    for (index, character) in text.char_indices() {
        if let Some(q) = quote {
            current.push(character);
            if character == q {
                quote = None;
            }
            continue;
        }
        match character {
            '"' | '\'' | '`' => {
                quote = Some(character);
                current.push(character);
            }
            '(' | '[' | '{' => {
                if depth > 0 {
                    current.push(character);
                }
                depth += 1;
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let last = current.trim();
                    if !last.is_empty() || !args.is_empty() {
                        args.push(last.to_owned());
                    }
                    return Some((args, index + 1));
                }
                current.push(character);
            }
            ',' if depth == 1 => {
                args.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(character),
        }
    }
    None
}

/// A method call as a user writes it.
fn method_call(generic: &str, args: &[String]) -> String {
    let binary = generic.starts_with('%') && generic.ends_with('%') && generic.len() > 1
        || matches!(
            generic,
            "+" | "-" | "*" | "/" | "^" | "==" | "!=" | "<" | ">" | "<=" | ">=" | "&" | "|"
        );
    match (generic, args) {
        (_, [a, b]) if binary => format!("{a} {generic} {b}"),
        ("-" | "!" | "+", [a]) => format!("{generic}{a}"),
        ("[" | "[[", [x, rest @ ..]) => {
            let close = if generic == "[" { "]" } else { "]]" };
            format!("{x}{generic}{}{close}", rest.join(", "))
        }
        ("$", [x, name]) => format!("{x}${name}"),
        ("[<-" | "[[<-", [x, rest @ .., value]) => {
            let open = &generic[..generic.len() - 2];
            let close = if open == "[" { "]" } else { "]]" };
            format!("{x}{open}{}{close} <- {value}", rest.join(", "))
        }
        ("$<-", [x, name, value]) => format!("{x}${name} <- {value}"),
        _ if generic.ends_with("<-") && !args.is_empty() => {
            let (value, front) = args.split_last().unwrap();
            format!(
                "{}({}) <- {value}",
                &generic[..generic.len() - 2],
                front.join(", ")
            )
        }
        _ => format!("{generic}({})", args.join(", ")),
    }
}

/// Flatten nodes to their text content, dropping markup.
fn plain_text(nodes: &[RdNode]) -> String {
    let mut out = String::new();
    push_plain(nodes, &mut out);
    out
}

fn push_plain(nodes: &[RdNode], out: &mut String) {
    for node in nodes {
        match node {
            RdNode::Text(text) | RdNode::RCode(text) | RdNode::Verb(text) => out.push_str(text),
            RdNode::Comment(_) | RdNode::Raw(_) => {}
            RdNode::Group(group) => push_plain(group.children(), out),
            RdNode::Tagged(tagged) => push_plain(tagged.children(), out),
            // `RdNode` is non-exhaustive: a future leaf kind is skipped.
            _ => {}
        }
    }
}

/// Collapse Rd's source line wrapping into single spaces.
///
/// Rd is whitespace-insensitive within a paragraph, and Typst would otherwise
/// inherit the original hard wrapping. Leading and trailing whitespace
/// collapses to a single space rather than vanishing: inline text arrives
/// split across several nodes, and the space between `\code{f}` and the word
/// after it lives at exactly that boundary.
fn collapse(value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    let leading = value.starts_with(char::is_whitespace);
    let trailing = value.ends_with(char::is_whitespace);
    let core = value.split_whitespace().collect::<Vec<_>>().join(" ");

    if core.is_empty() {
        // Whitespace-only: one space, since something separated its neighbours.
        return " ".to_owned();
    }

    let mut out = String::with_capacity(core.len() + 2);
    if leading {
        out.push(' ');
    }
    out.push_str(&core);
    if trailing {
        out.push(' ');
    }
    out
}

#[cfg(test)]
mod usage_tests {
    use super::method_call;

    fn call(generic: &str, args: &[&str]) -> String {
        method_call(
            generic,
            &args.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
        )
    }

    #[test]
    fn method_calls_as_written() {
        assert_eq!(call("print", &["x", "..."]), "print(x, ...)");
        assert_eq!(call("%*%", &["x", "y"]), "x %*% y");
        assert_eq!(call("Ops", &["e1", "e2"]), "Ops(e1, e2)");
        assert_eq!(
            call("[", &["x", "i", "j", "...", "drop = FALSE"]),
            "x[i, j, ..., drop = FALSE]"
        );
        assert_eq!(call("$", &["x", "name"]), "x$name");
        assert_eq!(call("[<-", &["x", "i", "value"]), "x[i] <- value");
        assert_eq!(call("names<-", &["x", "value"]), "names(x) <- value");
        assert_eq!(call("-", &["e1"]), "-e1");
    }
}
