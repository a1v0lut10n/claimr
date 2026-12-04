// SPDX-License-Identifier: Apache-2.0

//! The actions of the parser: what each production of the grammar builds
//! of the AST in [`crate::ast`]. The generated parser calls them as it
//! reduces, bottom-up, so a term of any depth is built without recursion
//! (CLM-0019).
//!
//! The parser names a production by its number. [`PRODUCTIONS`] is the
//! list these actions were written against; a test holds it to the
//! generated parser's, so a change to the grammar that moves the numbers
//! fails there, not in a parse.

use super::generated::{self, Token};
use crate::number::Number;
use crate::{Span, ast};

/// The grammar's productions, by number, as [`Builder::reduce`] has them.
#[cfg(test)]
const PRODUCTIONS: [&str; 72] = [
    "Clause1: Clause1 Clause",
    "Clause1: Clause",
    "Clause0: Clause1",
    "Clause0:",
    "Program: Clause0",
    "Clause: Fact",
    "Clause: Rule",
    "Clause: ConstraintFact",
    "Clause: Implication",
    "Clause: Query",
    "Clause: Directive",
    "Fact: Atom Dot",
    "Rule: Atom Neck Body Dot",
    "ConstraintFact: LBrace ConstraintExpr RBrace Dot",
    "Implication: LBrace ConstraintExpr RBrace Implies Atom Dot",
    "Query: QueryPrefix Body Dot",
    "Indicator1Comma: Indicator1Comma Comma Indicator",
    "Indicator1Comma: Indicator",
    "Directive: Neck Ident Indicator1Comma Dot",
    "Indicator: Name Slash Number",
    "Body: Alt Semi Body",
    "Body: Alt",
    "Alt: Conj Arrow Conj",
    "Alt: Conj",
    "Goal1Comma: Goal1Comma Comma Goal",
    "Goal1Comma: Goal",
    "Conj: Goal1Comma",
    "Goal: Atom",
    "Goal: LBrace ConstraintExpr RBrace",
    "Goal: NotOp Goal",
    "Goal: LParen Body RParen",
    "Constraint1Comma: Constraint1Comma Comma Constraint",
    "Constraint1Comma: Constraint",
    "ConstraintExpr: Constraint1Comma",
    "Constraint: Expr RelOp Expr",
    "RelOp: Eq",
    "RelOp: Neq",
    "RelOp: Lt",
    "RelOp: Gt",
    "RelOp: Le",
    "RelOp: Ge",
    "Name: Ident",
    "Name: QuotedIdent",
    "ArgsOpt: Args",
    "ArgsOpt:",
    "Atom: Name LParen ArgsOpt RParen",
    "Expr1Comma: Expr1Comma Comma Expr",
    "Expr1Comma: Expr",
    "Args: Expr1Comma",
    "Expr: Expr Plus Expr",
    "Expr: Expr Minus Expr",
    "Expr: Expr Star Expr",
    "Expr: Expr Slash Expr",
    "Expr: Minus Expr",
    "Expr: LParen Expr RParen",
    "Expr: Atom",
    "Expr: Var",
    "Expr: Number",
    "Expr: Name",
    "Expr: Tuple",
    "Expr: Expr Dot Expr",
    "Expr: Bar Expr Bar",
    "Expr: StringLit",
    "Expr: Lt Expr Bar Body Gt",
    "Tuple: Lt ArgsOpt Gt",
    "LayoutItem1: LayoutItem1 LayoutItem",
    "LayoutItem1: LayoutItem",
    "LayoutItem0: LayoutItem1",
    "LayoutItem0:",
    "Layout: LayoutItem0",
    "LayoutItem: WS",
    "LayoutItem: Comment",
];

/// Line and column of byte offsets, asked for in increasing order.
pub(super) struct Positions<'i> {
    source: &'i str,
    offset: usize,
    line: usize,
    column: usize,
}

impl<'i> Positions<'i> {
    pub(super) fn new(source: &'i str) -> Self {
        Positions {
            source,
            offset: 0,
            line: 1,
            column: 1,
        }
    }

    /// The position of `offset`: 1-based line and column (in characters).
    pub(super) fn span(&mut self, offset: usize) -> Span {
        let offset = offset.min(self.source.len());
        if offset < self.offset {
            (self.offset, self.line, self.column) = (0, 1, 1);
        }
        for c in self.source[self.offset..offset].chars() {
            if c == '\n' {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
        }
        self.offset = offset;
        Span {
            line: self.line,
            column: self.column,
            offset,
        }
    }
}

/// CLM-0022: an alternative of a body: a conjunction, or `C -> T`.
pub(super) enum Alt {
    Plain(Vec<ast::Goal>),
    IfThen(Vec<ast::Goal>, Vec<ast::Goal>),
}

/// What a symbol of the grammar is worth on the parser's stack.
pub(super) enum V<'i> {
    /// A token nothing is made of, or a symbol that is not there.
    Nothing,
    /// A token's text.
    Text(&'i str),
    /// A clause, and the offset where it starts.
    Clause((ast::Clause, u32)),
    Clauses(Vec<(ast::Clause, u32)>),
    /// A goal, a conjunction or a body: its goals.
    Goals(Vec<ast::Goal>),
    Alt(Alt),
    Atom(ast::Atom),
    Expr(ast::Expr),
    /// Arguments, or the items of a tuple.
    Exprs(Vec<ast::Expr>),
    Constraint(ast::Constraint),
    Constraints(Vec<ast::Constraint>),
    ConstraintExpr(ast::ConstraintExpr),
    RelOp(ast::RelOp),
    /// A name is its content, however spelled.
    Name(String),
    Indicator(ast::Indicator),
    Indicators(Vec<ast::Indicator>),
}

/// The next child, which the grammar says is of this kind.
macro_rules! take {
    ($children:ident, $kind:ident) => {
        match $children.next() {
            Some(V::$kind(value)) => value,
            _ => unreachable!("the grammar puts a {} here", stringify!($kind)),
        }
    };
}

/// The program a parse built, each clause with the position where it
/// starts.
pub(super) fn program(source: &str, program: V) -> Vec<(ast::Clause, Span)> {
    let V::Clauses(clauses) = program else {
        unreachable!("a program is its clauses")
    };
    let mut positions = Positions::new(source);
    let clauses = clauses.into_iter();
    clauses
        .map(|(clause, at)| (clause, positions.span(at as usize)))
        .collect()
}

#[derive(Default)]
pub(super) struct Builder;

impl<'i> generated::Actions<'i> for Builder {
    type Value = V<'i>;

    #[inline]
    fn token(&mut self, _: Token, text: &'i str) -> V<'i> {
        V::Text(text)
    }

    fn reduce(
        &mut self,
        production: u16,
        start: u32,
        _end: u32,
        mut c: std::vec::Drain<'_, V<'i>>,
    ) -> V<'i> {
        match production {
            // `Clause1: Clause1 Clause`
            0 => {
                let mut all = take!(c, Clauses);
                let (clause, at) = take!(c, Clause);
                all.push((clause, at));
                V::Clauses(all)
            }
            // `Clause1: Clause`
            1 => {
                let (clause, at) = take!(c, Clause);
                V::Clauses(vec![(clause, at)])
            }
            // `Clause0: Clause1`
            2 => c.next().unwrap_or(V::Nothing),
            // `Clause0:`
            3 => V::Clauses(Vec::new()),
            // `Program: Clause0`
            4 => c.next().unwrap_or(V::Nothing),
            // `Clause: Fact`
            5 => c.next().unwrap_or(V::Nothing),
            // `Clause: Rule`
            6 => c.next().unwrap_or(V::Nothing),
            // `Clause: ConstraintFact`
            7 => c.next().unwrap_or(V::Nothing),
            // `Clause: Implication`
            8 => c.next().unwrap_or(V::Nothing),
            // `Clause: Query`
            9 => c.next().unwrap_or(V::Nothing),
            // `Clause: Directive`
            10 => c.next().unwrap_or(V::Nothing),
            // `Fact: Atom Dot`
            11 => V::Clause((ast::Clause::Fact(take!(c, Atom)), start)),
            // `Rule: Atom Neck Body Dot`
            12 => {
                // A rule whose body contains at least one constraint goal
                // is a `ConstraintRule` (the EBNF's `constraint_rule`);
                // otherwise a plain `Rule`.
                let head = take!(c, Atom);
                c.next();
                let body = take!(c, Goals);
                let clause = if ast::body_has_constraint(&body) {
                    ast::Clause::ConstraintRule { head, body }
                } else {
                    ast::Clause::Rule { head, body }
                };
                V::Clause((clause, start))
            }
            // `ConstraintFact: LBrace ConstraintExpr RBrace Dot`
            13 => {
                c.next();
                V::Clause((ast::Clause::ConstraintFact(take!(c, ConstraintExpr)), start))
            }
            // `Implication: LBrace ConstraintExpr RBrace Implies Atom Dot`
            14 => {
                c.next();
                let constraint = take!(c, ConstraintExpr);
                c.next();
                c.next();
                let head = take!(c, Atom);
                V::Clause((ast::Clause::Implication { constraint, head }, start))
            }
            // `Query: QueryPrefix Body Dot`
            15 => {
                c.next();
                V::Clause((ast::Clause::Query(take!(c, Goals)), start))
            }
            // `Indicator1Comma: Indicator1Comma Comma Indicator`
            16 => {
                let mut all = take!(c, Indicators);
                c.next();
                all.push(take!(c, Indicator));
                V::Indicators(all)
            }
            // `Indicator1Comma: Indicator`
            17 => V::Indicators(vec![take!(c, Indicator)]),
            // `Directive: Neck Ident Indicator1Comma Dot`
            18 => {
                // CLM-0027: a directive, `:- table ancestor/2.`; the name
                // is checked at compile time.
                c.next();
                let name = take!(c, Text).to_string();
                let indicators = take!(c, Indicators);
                V::Clause((ast::Clause::Directive { name, indicators }, start))
            }
            // `Indicator: Name Slash Number`
            19 => {
                let name = take!(c, Name);
                c.next();
                let arity = number(take!(c, Text));
                V::Indicator(ast::Indicator { name, arity })
            }
            // `Body: Alt Semi Body`
            20 => {
                // CLM-0022: `Alt ';' Body` — an if-then-else when the
                // alternative is `C -> T`, a disjunction otherwise.
                let alt = take!(c, Alt);
                c.next();
                let rest = take!(c, Goals);
                V::Goals(match alt {
                    Alt::IfThen(cond, then) => {
                        vec![ast::Goal::IfThenElse {
                            cond,
                            then,
                            els: Some(rest),
                        }]
                    }
                    Alt::Plain(conj) => vec![ast::Goal::Or(conj, rest)],
                })
            }
            // `Body: Alt`
            21 => V::Goals(match take!(c, Alt) {
                // CLM-0022: a body of one alternative — a conjunction, or
                // an if-then whose else fails.
                Alt::IfThen(cond, then) => {
                    vec![ast::Goal::IfThenElse {
                        cond,
                        then,
                        els: None,
                    }]
                }
                Alt::Plain(conj) => conj,
            }),
            // `Alt: Conj Arrow Conj`
            22 => {
                let cond = take!(c, Goals);
                c.next();
                V::Alt(Alt::IfThen(cond, take!(c, Goals)))
            }
            // `Alt: Conj`
            23 => V::Alt(Alt::Plain(take!(c, Goals))),
            // `Goal1Comma: Goal1Comma Comma Goal`
            24 => {
                // A goal is a list — one goal, or the goals of a
                // parenthesised conjunction — which is spliced here, so
                // parentheses leave no trace (CLM-0022).
                let mut all = take!(c, Goals);
                c.next();
                all.extend(take!(c, Goals));
                V::Goals(all)
            }
            // `Goal1Comma: Goal`
            25 => c.next().unwrap_or(V::Nothing),
            // `Conj: Goal1Comma`
            26 => c.next().unwrap_or(V::Nothing),
            // `Goal: Atom`
            27 => V::Goals(vec![ast::Goal::Atom(take!(c, Atom))]),
            // `Goal: LBrace ConstraintExpr RBrace`
            28 => {
                c.next();
                V::Goals(vec![ast::Goal::Constraint(take!(c, ConstraintExpr))])
            }
            // `Goal: NotOp Goal`
            29 => {
                c.next();
                V::Goals(vec![ast::Goal::Not(take!(c, Goals))])
            }
            // `Goal: LParen Body RParen`
            30 => {
                // CLM-0022: `( Body )` — a disjunction or if-then-else
                // stays one goal; a grouped conjunction is its goals,
                // spliced into the enclosing one.
                c.next();
                c.next().unwrap_or(V::Nothing)
            }
            // `Constraint1Comma: Constraint1Comma Comma Constraint`
            31 => {
                let mut all = take!(c, Constraints);
                c.next();
                all.push(take!(c, Constraint));
                V::Constraints(all)
            }
            // `Constraint1Comma: Constraint`
            32 => V::Constraints(vec![take!(c, Constraint)]),
            // `ConstraintExpr: Constraint1Comma`
            33 => V::ConstraintExpr(ast::ConstraintExpr {
                terms: take!(c, Constraints),
            }),
            // `Constraint: Expr RelOp Expr`
            34 => {
                let left = take!(c, Expr);
                let op = take!(c, RelOp);
                let right = take!(c, Expr);
                V::Constraint(ast::Constraint { left, op, right })
            }
            // `RelOp: Eq`
            35 => V::RelOp(ast::RelOp::Eq),
            // `RelOp: Neq`
            36 => V::RelOp(ast::RelOp::Neq),
            // `RelOp: Lt`
            37 => V::RelOp(ast::RelOp::Lt),
            // `RelOp: Gt`
            38 => V::RelOp(ast::RelOp::Gt),
            // `RelOp: Le`
            39 => V::RelOp(ast::RelOp::Le),
            // `RelOp: Ge`
            40 => V::RelOp(ast::RelOp::Ge),
            // `Name: Ident`
            41 => V::Name(take!(c, Text).to_string()),
            // `Name: QuotedIdent`
            42 => {
                // CLM-0011: a quoted atom loses its outer quotes and has
                // its backslash escapes resolved — `\\'` is a quote,
                // `\\\\` a backslash, any other `\\c` is `c`. The AST
                // carries CONTENT; identity is content, quoting is
                // spelling (docs/design/2026-09-10-quoted-atoms.md).
                let quoted = take!(c, Text);
                V::Name(unescape(&quoted[1..quoted.len() - 1]))
            }
            // `ArgsOpt: Args`
            43 => c.next().unwrap_or(V::Nothing),
            // `ArgsOpt:`
            44 => V::Exprs(Vec::new()),
            // `Atom: Name LParen ArgsOpt RParen`
            45 => {
                let name = take!(c, Name);
                c.next();
                let args = take!(c, Exprs);
                V::Atom(ast::Atom { name, args })
            }
            // `Expr1Comma: Expr1Comma Comma Expr`
            46 => {
                let mut all = take!(c, Exprs);
                c.next();
                all.push(take!(c, Expr));
                V::Exprs(all)
            }
            // `Expr1Comma: Expr`
            47 => V::Exprs(vec![take!(c, Expr)]),
            // `Args: Expr1Comma`
            48 => c.next().unwrap_or(V::Nothing),
            // `Expr: Expr Plus Expr`
            49 => binary(ast::ArithOp::Add, c),
            // `Expr: Expr Minus Expr`
            50 => binary(ast::ArithOp::Sub, c),
            // `Expr: Expr Star Expr`
            51 => binary(ast::ArithOp::Mul, c),
            // `Expr: Expr Slash Expr`
            52 => binary(ast::ArithOp::Div, c),
            // `Expr: Minus Expr`
            53 => {
                c.next();
                V::Expr(ast::Expr::Neg(Box::new(take!(c, Expr))))
            }
            // `Expr: LParen Expr RParen`
            54 => {
                // Parentheses only group; they leave no trace in the AST.
                c.next();
                c.next().unwrap_or(V::Nothing)
            }
            // `Expr: Atom`
            55 => V::Expr(ast::Expr::Atom(Box::new(take!(c, Atom)))),
            // `Expr: Var`
            56 => V::Expr(ast::Expr::Var(take!(c, Text).to_string())),
            // `Expr: Number`
            57 => V::Expr(ast::Expr::Number(number(take!(c, Text)))),
            // `Expr: Name`
            58 => V::Expr(ast::Expr::Ident(take!(c, Name))),
            // `Expr: Tuple`
            59 => {
                // CLM-0014: `<>` and `<a, b, c>` — a list with no tail (it
                // ends in `<>`).
                V::Expr(ast::Expr::List {
                    items: take!(c, Exprs),
                    tail: None,
                })
            }
            // `Expr: Expr Dot Expr`
            60 => {
                let left = take!(c, Expr);
                c.next();
                V::Expr(concat(left, take!(c, Expr)))
            }
            // `Expr: Bar Expr Bar`
            61 => {
                // CLM-0015: `|L|` — the length of the list `L`, a numeric
                // term.
                c.next();
                V::Expr(ast::Expr::Len(Box::new(take!(c, Expr))))
            }
            // `Expr: StringLit`
            62 => {
                // CLM-0017: a string literal is the list of its
                // characters, each a one-character atom: `"abc"` is
                // `<a, b, c>`, `""` is `<>`.
                let string = take!(c, Text);
                let characters = unescape(&string[1..string.len() - 1]);
                let items = characters.chars().map(|c| ast::Expr::Ident(c.to_string()));
                V::Expr(ast::Expr::List {
                    items: items.collect(),
                    tail: None,
                })
            }
            // `Expr: Lt Expr Bar Body Gt`
            63 => {
                // CLM-0025: `<T | Body>` — the list of the instances of
                // `T` for each solution of `Body` (docs/design/
                // 2026-11-09-aggregation-list-comprehensions-and-sum.md).
                c.next();
                let template = Box::new(take!(c, Expr));
                c.next();
                let body = take!(c, Goals);
                V::Expr(ast::Expr::Comprehension { template, body })
            }
            // `Tuple: Lt ArgsOpt Gt`
            64 => {
                c.next();
                c.next().unwrap_or(V::Nothing)
            }
            // Layout is the lexer's: the parser reduces none of it.
            _ => V::Nothing,
        }
    }
}

fn binary<'i>(op: ast::ArithOp, mut c: std::vec::Drain<'_, V<'i>>) -> V<'i> {
    let left = Box::new(take!(c, Expr));
    c.next();
    let right = Box::new(take!(c, Expr));
    V::Expr(ast::Expr::Binary { op, left, right })
}

/// Decimal literals denote exact rationals: `18.5` is 37/2.
fn number(text: &str) -> Number {
    Number::from_literal(text)
        .expect("Number token text is a valid literal by construction of the terminal regex")
}

/// CLM-0016: `X . Y` — the concatenation of two lists. With a literal
/// tuple on the left it is the chain of CLM-0014: `<a, b> . T` is the
/// items followed by the tail `T`, the empty chain `<> . T` is `T`
/// itself, and `<a> . <b> . T` is the one chain `<a, b> . T` (the same
/// term; the answer printer would print it so). Any other left operand
/// is a concatenation constraint.
fn concat(mut left: ast::Expr, mut right: ast::Expr) -> ast::Expr {
    if !matches!(left, ast::Expr::List { tail: None, .. }) {
        return ast::Expr::Concat(Box::new(left), Box::new(right));
    }
    let mut tuple = match &mut left {
        ast::Expr::List { items, .. } => std::mem::take(items),
        _ => Vec::new(),
    };
    if tuple.is_empty() {
        return right;
    }
    if let ast::Expr::List { items, tail } = &mut right {
        tuple.extend(std::mem::take(items));
        return ast::Expr::List {
            items: tuple,
            tail: tail.take(),
        };
    }
    ast::Expr::List {
        items: tuple,
        tail: Some(Box::new(right)),
    }
}

/// CLM-0017: resolve backslash escapes between the delimiters of a
/// quoted atom or a string literal.
fn unescape(inner: &str) -> String {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(escaped) = chars.next() {
                    out.push(escaped);
                }
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// The actions name productions by number: the numbers must be the
    /// generated parser's. If this fails after a change to the grammar,
    /// bring [`super::PRODUCTIONS`] and the arms of `reduce` in line
    /// with the list in `generated.rs`.
    #[test]
    fn the_actions_number_productions_as_the_parser_does() {
        assert_eq!(super::PRODUCTIONS, super::generated::PRODUCTIONS);
    }
}
