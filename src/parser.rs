//! Recursive-descent + Pratt expression parser for cho-lang.

use crate::ast::*;
use crate::diag::{Diagnostic, Span};
use crate::lexer::{Token, TokenKind};

pub fn parse(tokens: &[Token]) -> Result<Program, Vec<Diagnostic>> {
    let mut parser = Parser {
        tokens,
        pos: 0,
        errors: Vec::new(),
        no_struct_lit: false,
    };
    let program = parser.parse_program();
    if parser.errors.is_empty() {
        Ok(program)
    } else {
        Err(parser.errors)
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    errors: Vec<Diagnostic>,
    no_struct_lit: bool,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn peek_next(&self) -> &Token {
        self.tokens
            .get(self.pos + 1)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    fn advance(&mut self) -> &Token {
        let idx = self.pos;
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        self.tokens
            .get(idx)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn skip_semis(&mut self) {
        while matches!(self.kind(), TokenKind::Semi) {
            self.advance();
        }
    }

    fn expect(&mut self, expected: &TokenKind, banglish: &str, serious: &str) -> Option<Span> {
        if self.kind() == expected {
            Some(self.advance().span)
        } else {
            let span = self.peek().span;
            self.errors
                .push(Diagnostic::error("E0101", Some(span), banglish, serious));
            None
        }
    }

    fn expect_ident(&mut self, context_bn: &str, context_en: &str) -> Option<(String, Span)> {
        match self.kind().clone() {
            TokenKind::Ident(name) => {
                let span = self.advance().span;
                Some((name, span))
            }
            _ => {
                let span = self.peek().span;
                self.errors.push(Diagnostic::error(
                    "E0102",
                    Some(span),
                    format!("Ekhane {} er nam lagbe!", context_bn),
                    format!("expected {} identifier", context_en),
                ));
                None
            }
        }
    }

    fn parse_program(&mut self) -> Program {
        let mut items = Vec::new();
        self.skip_semis();

        while !matches!(self.kind(), TokenKind::Eof) {
            match self.kind() {
                TokenKind::Ano => {
                    if let Some(imp) = self.parse_import() {
                        items.push(imp);
                    } else {
                        self.synchronize_top_level();
                    }
                }
                TokenKind::Joro => {
                    if let Some(lnk) = self.parse_link() {
                        items.push(lnk);
                    } else {
                        self.synchronize_top_level();
                    }
                }
                TokenKind::Kaj => {
                    if let Some(func) = self.parse_function() {
                        items.push(Item::Function(func));
                    } else {
                        self.synchronize_top_level();
                    }
                }
                TokenKind::Baire => {
                    if let Some(ext) = self.parse_extern_function() {
                        items.push(Item::ExternFunction(ext));
                    } else {
                        self.synchronize_top_level();
                    }
                }
                TokenKind::Gothon => {
                    if let Some(st) = self.parse_struct() {
                        items.push(st);
                    } else {
                        self.synchronize_top_level();
                    }
                }
                TokenKind::Dhoron => {
                    if let Some(en) = self.parse_enum() {
                        items.push(en);
                    } else {
                        self.synchronize_top_level();
                    }
                }
                _ => {
                    let span = self.peek().span;
                    self.errors.push(Diagnostic::error(
                        "E0100",
                        Some(span),
                        "Top-level e 'ano', 'kaj', 'baire kaj', 'rup' ba 'jat' lekha jabe!",
                        "expected top-level item ('ano', 'kaj', 'baire', 'rup', or 'jat')",
                    ));
                    self.advance();
                }
            }
            self.skip_semis();
        }

        Program { items }
    }

    fn synchronize_top_level(&mut self) {
        while !matches!(
            self.kind(),
            TokenKind::Eof
                | TokenKind::Ano
                | TokenKind::Joro
                | TokenKind::Kaj
                | TokenKind::Baire
                | TokenKind::Gothon
                | TokenKind::Dhoron
        ) {
            self.advance();
        }
    }

    fn parse_link(&mut self) -> Option<Item> {
        let start = self.advance().span; // 'joro'
        let (lib, end) = match self.kind().clone() {
            TokenKind::StringLit(s) => {
                let sp = self.advance().span;
                (s, sp)
            }
            _ => {
                let span = self.peek().span;
                self.errors.push(Diagnostic::error(
                    "E0108",
                    Some(span),
                    "'joro' er por library nam string e dao, jemon: joro \"sqlite3\"!",
                    "expected string library name after 'joro'",
                ));
                return None;
            }
        };
        self.expect_stmt_end();
        Some(Item::Link {
            lib,
            span: start.merge(end),
        })
    }

    fn parse_import(&mut self) -> Option<Item> {
        let start = self.advance().span; // 'ano'
        let (path, end) = match self.kind().clone() {
            TokenKind::StringLit(s) => {
                let sp = self.advance().span;
                (s, sp)
            }
            _ => {
                let span = self.peek().span;
                self.errors.push(Diagnostic::error(
                    "E0105",
                    Some(span),
                    "'ano' er por string path dao, jemon: ano \"std/io\"!",
                    "expected string module path after 'ano'",
                ));
                return None;
            }
        };
        self.expect_stmt_end();
        Some(Item::Import {
            path,
            span: start.merge(end),
        })
    }

    fn parse_struct(&mut self) -> Option<Item> {
        let start = self.advance().span; // 'rup'
        let (name, name_span) = self.expect_ident("struct", "struct")?;
        self.expect(
            &TokenKind::LBrace,
            "Struct er nam er por '{' lagbe!",
            "expected '{' after struct name",
        )?;

        let mut fields = Vec::new();
        self.skip_semis();
        while !matches!(self.kind(), TokenKind::RBrace | TokenKind::Eof) {
            let (fname, fspan) = self.expect_ident("field", "field")?;
            self.expect(
                &TokenKind::Colon,
                "Field er por ':' diye type bolo!",
                "expected ':' after field name",
            )?;
            let ty = self.parse_type()?;
            let span = fspan.merge(ty.span);
            fields.push(FieldDef {
                name: fname,
                ty,
                span,
            });
            if matches!(self.kind(), TokenKind::Comma) {
                self.advance();
            }
            self.skip_semis();
        }

        let end = self.expect(
            &TokenKind::RBrace,
            "Struct er sheshe '}' bondho koro!",
            "expected '}' to close struct definition",
        )?;

        Some(Item::Struct(StructDef {
            name,
            name_span,
            fields,
            span: start.merge(end),
        }))
    }

    fn parse_enum(&mut self) -> Option<Item> {
        let start = self.advance().span; // 'jat'
        let (name, name_span) = self.expect_ident("enum", "enum")?;
        self.expect(
            &TokenKind::LBrace,
            "Enum er nam er por '{' lagbe!",
            "expected '{' after enum name",
        )?;

        let mut variants = Vec::new();
        self.skip_semis();
        while !matches!(self.kind(), TokenKind::RBrace | TokenKind::Eof) {
            let (vname, vspan) = self.expect_ident("variant", "enum variant")?;
            let mut value = None;
            let mut end = vspan;
            if matches!(self.kind(), TokenKind::Eq) {
                self.advance();
                let neg = if matches!(self.kind(), TokenKind::Minus) {
                    self.advance();
                    true
                } else {
                    false
                };
                match self.kind().clone() {
                    TokenKind::IntLit(v) => {
                        end = self.advance().span;
                        value = Some(if neg { -v } else { v });
                    }
                    _ => {
                        let span = self.peek().span;
                        self.errors.push(Diagnostic::error(
                            "E0106",
                            Some(span),
                            "Enum variant er man integer hote hobe!",
                            "expected integer value for enum variant",
                        ));
                        return None;
                    }
                }
            }
            variants.push(EnumVariant {
                name: vname,
                value,
                span: vspan.merge(end),
            });
            if matches!(self.kind(), TokenKind::Comma) {
                self.advance();
            }
            self.skip_semis();
        }

        let end = self.expect(
            &TokenKind::RBrace,
            "Enum er sheshe '}' bondho koro!",
            "expected '}' to close enum definition",
        )?;

        Some(Item::Enum(EnumDef {
            name,
            name_span,
            variants,
            span: start.merge(end),
        }))
    }

    fn parse_extern_function(&mut self) -> Option<ExternFunction> {
        let start = self.advance().span; // 'baire'
        let explicit_link = match self.kind().clone() {
            TokenKind::StringLit(sym) => {
                self.advance();
                Some(sym)
            }
            _ => None,
        };
        self.expect(
            &TokenKind::Kaj,
            "'baire' er por 'kaj' likhe extern function declare koro!",
            "expected 'kaj' after 'baire'",
        )?;
        let (name, name_span) = self.expect_ident("extern function", "extern function")?;
        let link_name = explicit_link.unwrap_or_else(|| name.clone());

        self.expect(
            &TokenKind::LParen,
            "Extern function er nam er por '(' dite bhule geso!",
            "expected '(' after extern function name",
        )?;

        let mut params = Vec::new();
        let mut variadic = false;
        if !matches!(self.kind(), TokenKind::RParen) {
            loop {
                if matches!(self.kind(), TokenKind::DotDotDot) {
                    self.advance();
                    variadic = true;
                    break;
                }
                let (pname, pspan) = self.expect_ident("parameter", "parameter")?;
                self.expect(
                    &TokenKind::Colon,
                    "Parameter er por ':' diye type bolo!",
                    "expected ':' after parameter name",
                )?;
                let ty = self.parse_type()?;
                let span = pspan.merge(ty.span);
                params.push(Param {
                    name: pname,
                    ty: Some(ty),
                    span,
                });

                if matches!(self.kind(), TokenKind::Comma) {
                    self.advance();
                    if matches!(self.kind(), TokenKind::RParen) {
                        break;
                    }
                } else {
                    break;
                }
            }
        }

        let rparen_span = self.expect(
            &TokenKind::RParen,
            "Parameter list er sheshe ')' lagbe!",
            "expected ')' after parameter list",
        )?;

        let ret_type = if matches!(self.kind(), TokenKind::Arrow) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };

        let end = ret_type.as_ref().map(|t| t.span).unwrap_or(rparen_span);
        self.expect_stmt_end();

        Some(ExternFunction {
            name,
            link_name,
            name_span,
            params,
            variadic,
            ret_type,
            span: start.merge(end),
        })
    }

    fn parse_function(&mut self) -> Option<Function> {
        let start = self.advance().span; // 'kaj'
        let (name, name_span) = self.expect_ident("function", "function")?;

        self.expect(
            &TokenKind::LParen,
            "Function er nam er por '(' dite bhule geso!",
            "expected '(' after function name",
        )?;

        let mut params = Vec::new();
        if !matches!(self.kind(), TokenKind::RParen) {
            loop {
                let (pname, pspan) = self.expect_ident("parameter", "parameter")?;
                let (ty, span) = if matches!(self.kind(), TokenKind::Colon) {
                    self.advance();
                    let t = self.parse_type()?;
                    let sp = pspan.merge(t.span);
                    (Some(t), sp)
                } else {
                    (None, pspan)
                };
                params.push(Param {
                    name: pname,
                    ty,
                    span,
                });

                if matches!(self.kind(), TokenKind::Comma) {
                    self.advance();
                    if matches!(self.kind(), TokenKind::RParen) {
                        break;
                    }
                } else {
                    break;
                }
            }
        }

        self.expect(
            &TokenKind::RParen,
            "Parameter list er sheshe ')' lagbe!",
            "expected ')' after parameter list",
        )?;

        let ret_type = if matches!(self.kind(), TokenKind::Arrow) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };

        let body = self.parse_block()?;
        let span = start.merge(body.span);

        Some(Function {
            name,
            name_span,
            params,
            ret_type,
            body,
            span,
        })
    }

    fn parse_type(&mut self) -> Option<TypeExpr> {
        if matches!(self.kind(), TokenKind::Star) {
            let star_span = self.advance().span;
            let inner = self.parse_type()?;
            let span = star_span.merge(inner.span);
            return Some(TypeExpr {
                kind: TypeExprKind::Pointer(Box::new(inner)),
                span,
            });
        }

        if matches!(self.kind(), TokenKind::LBracket) {
            let start = self.advance().span;
            let elem = self.parse_type()?;
            self.expect(
                &TokenKind::Semi,
                "Array type e ';' diye size dao, jemon [u8; 64]!",
                "expected ';' between array element type and length",
            )?;
            let len = match self.kind().clone() {
                TokenKind::IntLit(n) if n > 0 => {
                    self.advance();
                    n as usize
                }
                _ => {
                    let span = self.peek().span;
                    self.errors.push(Diagnostic::error(
                        "E0107",
                        Some(span),
                        "Array er size positive integer hote hobe!",
                        "expected positive integer array length",
                    ));
                    return None;
                }
            };
            let end = self.expect(
                &TokenKind::RBracket,
                "Array type er sheshe ']' lagbe!",
                "expected ']' after array length",
            )?;
            return Some(TypeExpr {
                kind: TypeExprKind::Array {
                    elem: Box::new(elem),
                    len,
                },
                span: start.merge(end),
            });
        }

        if matches!(self.kind(), TokenKind::Khali) {
            let span = self.advance().span;
            return Some(TypeExpr {
                kind: TypeExprKind::Named("nai".to_string()),
                span,
            });
        }

        let (name, span) = self.expect_ident("type", "type")?;
        Some(TypeExpr {
            kind: TypeExprKind::Named(name),
            span,
        })
    }

    fn parse_block(&mut self) -> Option<Block> {
        let start = self.expect(
            &TokenKind::LBrace,
            "Block shuru korte '{' lagbe!",
            "expected '{' to start block",
        )?;

        let mut stmts = Vec::new();
        self.skip_semis();

        while !matches!(self.kind(), TokenKind::RBrace | TokenKind::Eof) {
            if let Some(stmt) = self.parse_stmt() {
                stmts.push(stmt);
            } else {
                while !matches!(
                    self.kind(),
                    TokenKind::Semi | TokenKind::RBrace | TokenKind::Eof
                ) {
                    self.advance();
                }
            }
            self.skip_semis();
        }

        let end = self.expect(
            &TokenKind::RBrace,
            "Block er sheshe '}' lagbe!",
            "expected '}' to close block",
        )?;

        Some(Block {
            stmts,
            span: start.merge(end),
        })
    }

    fn parse_stmt(&mut self) -> Option<Stmt> {
        match self.kind().clone() {
            TokenKind::Dhoro | TokenKind::Sthir => self.parse_var_decl(),
            TokenKind::Sheshe => {
                let start = self.advance().span;
                let inner = if matches!(self.kind(), TokenKind::LBrace) {
                    Stmt::Block(self.parse_block()?)
                } else {
                    self.parse_stmt()?
                };
                Some(Stmt::Defer(Box::new(inner), start))
            }
            TokenKind::Jodi => self.parse_if(),
            TokenKind::Jotokkhon => self.parse_while(),
            TokenKind::Ghuro => self.parse_loop(),
            TokenKind::Thamo => {
                let span = self.advance().span;
                self.expect_stmt_end();
                Some(Stmt::Break(span))
            }
            TokenKind::CholteThak => {
                let span = self.advance().span;
                self.expect_stmt_end();
                Some(Stmt::Continue(span))
            }
            TokenKind::LBrace => {
                let block = self.parse_block()?;
                Some(Stmt::Block(block))
            }
            TokenKind::Ferot => {
                let start = self.advance().span;
                let value = if matches!(
                    self.kind(),
                    TokenKind::Semi | TokenKind::RBrace | TokenKind::Eof
                ) {
                    None
                } else {
                    Some(self.parse_expr(0)?)
                };
                let span = value
                    .as_ref()
                    .map(|e| start.merge(e.span))
                    .unwrap_or(start);
                self.expect_stmt_end();
                Some(Stmt::Return { value, span })
            }
            TokenKind::Ident(_)
                if matches!(
                    self.peek_next().kind,
                    TokenKind::Eq
                        | TokenKind::PlusEq
                        | TokenKind::MinusEq
                        | TokenKind::StarEq
                        | TokenKind::SlashEq
                ) =>
            {
                self.parse_assign()
            }
            _ => {
                let expr = self.parse_expr(0)?;
                let assign_op = match self.kind() {
                    TokenKind::Eq => Some(None),
                    TokenKind::PlusEq => Some(Some(BinaryOp::Add)),
                    TokenKind::MinusEq => Some(Some(BinaryOp::Sub)),
                    TokenKind::StarEq => Some(Some(BinaryOp::Mul)),
                    TokenKind::SlashEq => Some(Some(BinaryOp::Div)),
                    _ => None,
                };
                if let Some(op) = assign_op {
                    if matches!(
                        expr.kind,
                        ExprKind::Unary {
                            op: UnaryOp::Deref,
                            ..
                        } | ExprKind::Index { .. }
                            | ExprKind::FieldAccess { .. }
                    ) {
                        self.advance();
                        let value = self.parse_expr(0)?;
                        let span = expr.span.merge(value.span);
                        self.expect_stmt_end();
                        return Some(Stmt::DerefAssign {
                            target: expr,
                            op,
                            value,
                            span,
                        });
                    }
                }
                let span = expr.span;
                self.expect_stmt_end();
                Some(Stmt::Expr { expr, span })
            }
        }
    }

    fn parse_var_decl(&mut self) -> Option<Stmt> {
        let kw = self.advance().clone();
        let mutable = kw.kind == TokenKind::Dhoro;
        let (name, name_span) = self.expect_ident("variable", "variable")?;

        let ty = if matches!(self.kind(), TokenKind::Colon) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };

        let (value, end_span) = if matches!(self.kind(), TokenKind::Eq) {
            self.advance();
            let v = self.parse_expr(0)?;
            let sp = v.span;
            (Some(v), sp)
        } else if let Some(ref t) = ty {
            (None, t.span)
        } else {
            let span = self.peek().span;
            self.errors.push(Diagnostic::error(
                "E0101",
                Some(span),
                "Variable declare korle '=' diye man dao ba ':' diye type bolo!",
                "expected '=' or ': Type' in variable declaration",
            ));
            return None;
        };

        let span = kw.span.merge(end_span);
        self.expect_stmt_end();

        Some(Stmt::VarDecl {
            mutable,
            name,
            name_span,
            ty,
            value,
            span,
        })
    }

    fn parse_assign(&mut self) -> Option<Stmt> {
        let (name, name_span) = self.expect_ident("variable", "variable")?;
        let op = match self.advance().kind {
            TokenKind::Eq => None,
            TokenKind::PlusEq => Some(BinaryOp::Add),
            TokenKind::MinusEq => Some(BinaryOp::Sub),
            TokenKind::StarEq => Some(BinaryOp::Mul),
            TokenKind::SlashEq => Some(BinaryOp::Div),
            _ => unreachable!("guarded by parse_stmt"),
        };
        let value = self.parse_expr(0)?;
        let span = name_span.merge(value.span);
        self.expect_stmt_end();
        Some(Stmt::Assign {
            name,
            name_span,
            op,
            value,
            span,
        })
    }

    fn parse_if(&mut self) -> Option<Stmt> {
        let start = self.advance().span; // 'jodi'
        let prev = self.no_struct_lit;
        self.no_struct_lit = true;
        let cond = self.parse_expr(0)?;
        self.no_struct_lit = prev;
        let then_block = self.parse_block()?;
        let mut end = then_block.span;

        let has_else = match self.kind() {
            TokenKind::Nahole => true,
            TokenKind::Semi if matches!(self.peek_next().kind, TokenKind::Nahole) => true,
            _ => false,
        };

        let else_branch = if has_else {
            if matches!(self.kind(), TokenKind::Semi) {
                self.advance();
            }
            self.advance(); // 'na'
            if matches!(self.kind(), TokenKind::Jodi) {
                let else_if = self.parse_if()?;
                if let Stmt::If { span, .. } = &else_if {
                    end = *span;
                }
                Some(ElseBranch::If(Box::new(else_if)))
            } else {
                let block = self.parse_block()?;
                end = block.span;
                Some(ElseBranch::Block(block))
            }
        } else {
            None
        };

        Some(Stmt::If {
            cond,
            then_block,
            else_branch,
            span: start.merge(end),
        })
    }

    fn parse_while(&mut self) -> Option<Stmt> {
        let start = self.advance().span; // 'joto'
        let prev = self.no_struct_lit;
        self.no_struct_lit = true;
        let cond = self.parse_expr(0)?;
        self.no_struct_lit = prev;
        let body = self.parse_block()?;
        let span = start.merge(body.span);
        Some(Stmt::While { cond, body, span })
    }

    fn parse_loop(&mut self) -> Option<Stmt> {
        let start = self.advance().span; // 'ghur'
        let body = self.parse_block()?;
        let span = start.merge(body.span);
        Some(Stmt::Loop { body, span })
    }

    fn expect_stmt_end(&mut self) {
        if matches!(
            self.kind(),
            TokenKind::Semi | TokenKind::RBrace | TokenKind::Eof
        ) {
            if matches!(self.kind(), TokenKind::Semi) {
                self.advance();
            }
        } else {
            let span = self.peek().span;
            self.errors.push(Diagnostic::error(
                "E0103",
                Some(span),
                "Statement er sheshe notun line ba ';' lagbe!",
                "expected newline or ';' after statement",
            ));
        }
    }

    fn parse_expr(&mut self, min_bp: u8) -> Option<Expr> {
        let mut lhs = self.parse_prefix()?;

        loop {
            // Postfix indexing: base[index] (bp 80)
            if matches!(self.kind(), TokenKind::LBracket) && 80 >= min_bp {
                self.advance(); // '['
                let prev = self.no_struct_lit;
                self.no_struct_lit = false;
                let index = self.parse_expr(0)?;
                self.no_struct_lit = prev;
                let end = self.expect(
                    &TokenKind::RBracket,
                    "'[' khulso kintu ']' bondho koro nai!",
                    "expected ']' after index expression",
                )?;
                let span = lhs.span.merge(end);
                lhs = Expr {
                    kind: ExprKind::Index {
                        base: Box::new(lhs),
                        index: Box::new(index),
                    },
                    span,
                };
                continue;
            }

            // Postfix field access: base.field (bp 80)
            if matches!(self.kind(), TokenKind::Dot) && 80 >= min_bp {
                self.advance(); // '.'
                let (field, field_span) = self.expect_ident("field", "field")?;
                let span = lhs.span.merge(field_span);
                lhs = Expr {
                    kind: ExprKind::FieldAccess {
                        base: Box::new(lhs),
                        field,
                        field_span,
                    },
                    span,
                };
                continue;
            }

            // Postfix cast: expr as Type (bp 65)
            if matches!(self.kind(), TokenKind::As) && 65 >= min_bp {
                self.advance(); // 'as'
                let ty = self.parse_type()?;
                let span = lhs.span.merge(ty.span);
                lhs = Expr {
                    kind: ExprKind::Cast {
                        expr: Box::new(lhs),
                        ty,
                    },
                    span,
                };
                continue;
            }

            let Some((op, l_bp, r_bp)) = infix_binding_power(self.kind()) else {
                break;
            };
            if l_bp < min_bp {
                break;
            }
            self.advance();
            let rhs = self.parse_expr(r_bp)?;
            let span = lhs.span.merge(rhs.span);
            lhs = Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                span,
            };
        }

        Some(lhs)
    }

    fn parse_prefix(&mut self) -> Option<Expr> {
        match self.kind().clone() {
            TokenKind::Ident(name) if (name == "sizeof" || name == "map") && matches!(self.peek_next().kind, TokenKind::LParen) => {
                let start = self.advance().span;
                self.advance(); // '('
                let ty = self.parse_type()?;
                let end = self.expect(
                    &TokenKind::RParen,
                    "sizeof er sheshe ')' lagbe!",
                    "expected ')' after type in sizeof",
                )?;
                Some(Expr {
                    kind: ExprKind::SizeOf(ty),
                    span: start.merge(end),
                })
            }
            TokenKind::Ident(name) => {
                let name_span = self.advance().span;
                if matches!(self.kind(), TokenKind::LParen) {
                    self.advance(); // '('
                    let mut args = Vec::new();
                    let prev = self.no_struct_lit;
                    self.no_struct_lit = false;
                    self.skip_semis();
                    if !matches!(self.kind(), TokenKind::RParen) {
                        loop {
                            let arg = self.parse_expr(0)?;
                            args.push(arg);
                            self.skip_semis();
                            if matches!(self.kind(), TokenKind::Comma) {
                                self.advance();
                                self.skip_semis();
                                if matches!(self.kind(), TokenKind::RParen) {
                                    break;
                                }
                            } else {
                                break;
                            }
                        }
                    }
                    self.no_struct_lit = prev;
                    let end = self.expect(
                        &TokenKind::RParen,
                        "Function call er sheshe ')' lagbe!",
                        "expected ')' after function arguments",
                    )?;
                    Some(Expr {
                        kind: ExprKind::Call {
                            callee: name,
                            callee_span: name_span,
                            args,
                        },
                        span: name_span.merge(end),
                    })
                } else if !self.no_struct_lit && matches!(self.kind(), TokenKind::LBrace) {
                    self.advance(); // '{'
                    let mut fields = Vec::new();
                    self.skip_semis();
                    while !matches!(self.kind(), TokenKind::RBrace | TokenKind::Eof) {
                        let (fname, fspan) = self.expect_ident("field", "field")?;
                        self.expect(
                            &TokenKind::Colon,
                            "Struct literal e field er por ':' lagbe!",
                            "expected ':' after field name in struct literal",
                        )?;
                        let fval = self.parse_expr(0)?;
                        fields.push((fname, fspan, fval));
                        if matches!(self.kind(), TokenKind::Comma) {
                            self.advance();
                        }
                        self.skip_semis();
                    }
                    let end = self.expect(
                        &TokenKind::RBrace,
                        "Struct literal er sheshe '}' lagbe!",
                        "expected '}' to close struct literal",
                    )?;
                    Some(Expr {
                        kind: ExprKind::StructLit {
                            name,
                            name_span,
                            fields,
                        },
                        span: name_span.merge(end),
                    })
                } else {
                    Some(Expr {
                        kind: ExprKind::Ident(name),
                        span: name_span,
                    })
                }
            }
            TokenKind::IntLit(val) => {
                let span = self.advance().span;
                Some(Expr {
                    kind: ExprKind::IntLit(val),
                    span,
                })
            }
            TokenKind::StringLit(s) => {
                let span = self.advance().span;
                Some(Expr {
                    kind: ExprKind::StringLit(s),
                    span,
                })
            }
            TokenKind::Khali => {
                let span = self.advance().span;
                Some(Expr {
                    kind: ExprKind::NullLit,
                    span,
                })
            }
            TokenKind::Shotti => {
                let span = self.advance().span;
                Some(Expr {
                    kind: ExprKind::BoolLit(true),
                    span,
                })
            }
            TokenKind::Mithha => {
                let span = self.advance().span;
                Some(Expr {
                    kind: ExprKind::BoolLit(false),
                    span,
                })
            }
            TokenKind::Amp => {
                let start = self.advance().span;
                let expr = self.parse_expr(70)?;
                let span = start.merge(expr.span);
                Some(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::AddrOf,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::Star => {
                let start = self.advance().span;
                let expr = self.parse_expr(70)?;
                let span = start.merge(expr.span);
                Some(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Deref,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::Minus => {
                let start = self.advance().span;
                let expr = self.parse_expr(70)?;
                let span = start.merge(expr.span);
                Some(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::Bang => {
                let start = self.advance().span;
                let expr = self.parse_expr(70)?;
                let span = start.merge(expr.span);
                Some(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::Tilde => {
                let start = self.advance().span;
                let expr = self.parse_expr(70)?;
                let span = start.merge(expr.span);
                Some(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::BitNot,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::LParen => {
                let start = self.advance().span;
                let prev = self.no_struct_lit;
                self.no_struct_lit = false;
                let mut expr = self.parse_expr(0)?;
                self.no_struct_lit = prev;
                let end = self.expect(
                    &TokenKind::RParen,
                    "'(' khulso kintu ')' bondho koro nai!",
                    "expected ')' after expression",
                )?;
                expr.span = start.merge(end);
                Some(expr)
            }
            TokenKind::LBracket => {
                let start = self.advance().span;
                let prev = self.no_struct_lit;
                self.no_struct_lit = false;
                self.skip_semis();
                if matches!(self.kind(), TokenKind::RBracket) {
                    let end = self.advance().span;
                    self.no_struct_lit = prev;
                    self.errors.push(Diagnostic::error(
                        "E0109",
                        Some(start.merge(end)),
                        "Faka array '[]' banano jabe na! Kompokkhe ekta man dao, ba '[0; size]' lekho.",
                        "empty array literal is not allowed; provide at least one element or use '[val; count]'",
                    ));
                    return None;
                }
                let first = self.parse_expr(0)?;
                if matches!(self.kind(), TokenKind::Semi) {
                    self.advance();
                    self.skip_semis();
                    let count_tok = self.peek().clone();
                    let count = match count_tok.kind {
                        TokenKind::IntLit(n) if n > 0 => {
                            self.advance();
                            n as usize
                        }
                        _ => {
                            self.no_struct_lit = prev;
                            self.errors.push(Diagnostic::error(
                                "E0110",
                                Some(count_tok.span),
                                "Array er size ekta positive number hote hobe!",
                                "array repeat count must be a positive integer literal",
                            ));
                            return None;
                        }
                    };
                    self.skip_semis();
                    let end = self.expect(
                        &TokenKind::RBracket,
                        "'[' khulso kintu ']' bondho koro nai!",
                        "expected ']' after array repeat expression",
                    )?;
                    self.no_struct_lit = prev;
                    Some(Expr {
                        kind: ExprKind::ArrayRepeat {
                            value: Box::new(first),
                            count,
                        },
                        span: start.merge(end),
                    })
                } else {
                    let mut elements = vec![first];
                    while matches!(self.kind(), TokenKind::Comma) {
                        self.advance();
                        self.skip_semis();
                        if matches!(self.kind(), TokenKind::RBracket) {
                            break;
                        }
                        elements.push(self.parse_expr(0)?);
                        self.skip_semis();
                    }
                    let end = self.expect(
                        &TokenKind::RBracket,
                        "'[' khulso kintu ']' bondho koro nai!",
                        "expected ']' after array literal",
                    )?;
                    self.no_struct_lit = prev;
                    Some(Expr {
                        kind: ExprKind::ArrayLit { elements },
                        span: start.merge(end),
                    })
                }
            }
            _ => {
                let span = self.peek().span;
                self.errors.push(Diagnostic::error(
                    "E0104",
                    Some(span),
                    "Ekhane ekta expression (number ba value) lagbe!",
                    "expected expression",
                ));
                None
            }
        }
    }
}

fn infix_binding_power(kind: &TokenKind) -> Option<(BinaryOp, u8, u8)> {
    let bp = match kind {
        TokenKind::PipePipe => (BinaryOp::Or, 10, 11),
        TokenKind::AmpAmp => (BinaryOp::And, 20, 21),
        TokenKind::Pipe => (BinaryOp::BitOr, 22, 23),
        TokenKind::Caret => (BinaryOp::BitXor, 24, 25),
        TokenKind::Amp => (BinaryOp::BitAnd, 26, 27),
        TokenKind::EqEq => (BinaryOp::Eq, 30, 31),
        TokenKind::BangEq => (BinaryOp::Neq, 30, 31),
        TokenKind::Lt => (BinaryOp::Lt, 40, 41),
        TokenKind::LtEq => (BinaryOp::Lte, 40, 41),
        TokenKind::Gt => (BinaryOp::Gt, 40, 41),
        TokenKind::GtEq => (BinaryOp::Gte, 40, 41),
        TokenKind::Shl => (BinaryOp::Shl, 45, 46),
        TokenKind::Shr => (BinaryOp::Shr, 45, 46),
        TokenKind::Plus => (BinaryOp::Add, 50, 51),
        TokenKind::Minus => (BinaryOp::Sub, 50, 51),
        TokenKind::Star => (BinaryOp::Mul, 60, 61),
        TokenKind::Slash => (BinaryOp::Div, 60, 61),
        TokenKind::Percent => (BinaryOp::Mod, 60, 61),
        _ => return None,
    };
    Some(bp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;

    #[test]
    fn parses_arithmetic_precedence() {
        let src = "kaj shuru() -> i32 {\n    dao 2 + 3 * 4\n}\n";
        let tokens = tokenize(src).unwrap();
        let prog = parse(&tokens).unwrap();
        assert_eq!(prog.items.len(), 1);
        let Item::Function(f) = &prog.items[0] else {
            panic!("expected function item");
        };
        assert_eq!(f.name, "shuru");
        assert_eq!(f.body.stmts.len(), 1);
        match &f.body.stmts[0] {
            Stmt::Return {
                value:
                    Some(Expr {
                        kind:
                            ExprKind::Binary {
                                op: BinaryOp::Add,
                                lhs,
                                rhs,
                            },
                        ..
                    }),
                ..
            } => {
                assert!(matches!(lhs.kind, ExprKind::IntLit(2)));
                assert!(matches!(
                    rhs.kind,
                    ExprKind::Binary {
                        op: BinaryOp::Mul,
                        ..
                    }
                ));
            }
            other => panic!("unexpected stmt: {:?}", other),
        }
    }
}
