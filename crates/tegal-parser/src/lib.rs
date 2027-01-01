//! Recursive-descent parser for the initial Tegal grammar subset.
//!
//! Parsing runs on the token stream from `tegal-lexer`. The parser keeps the
//! compilation unit as useful as possible after errors and records syntax
//! diagnostics with the shared [`tegal_diagnostics::Diagnostic`] type.
//! Lexical and parser diagnostics are returned together in [`ParseResult`];
//! lexical diagnostics always appear first.
//!
//! Parser syntax errors currently use the code `TGL-E1000`.

use tegal_ast::{
    Annotation, AssignmentOperator, BinaryOperator, Block, BorrowDecl, CompilationUnit,
    ConstructorDecl, EnumVariant, Expression, ExpressionKind, FieldDecl, Ident, ImportDecl,
    Literal, LocalVarDecl, Member, MethodDecl, Modifier, NamedType, OwnershipKind, PackageDecl,
    Parameter, PrimitiveType, QualifiedName, Statement, StorageClass, TypeDecl, TypeDeclKind,
    TypeParameter, TypeRef, TypeRefKind, UnaryOperator,
};
use tegal_diagnostics::{Diagnostic, DiagnosticCode, Severity};
use tegal_lexer::{Token, TokenKind, lex};
use tegal_source::{FileId, SourceSpan};

/// The result of parsing one source file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParseResult {
    unit: CompilationUnit,
    diagnostics: Vec<Diagnostic>,
}

impl ParseResult {
    /// Returns the parsed compilation unit.
    #[must_use]
    pub const fn unit(&self) -> &CompilationUnit {
        &self.unit
    }

    /// Consumes the result and returns the compilation unit.
    #[must_use]
    pub fn into_unit(self) -> CompilationUnit {
        self.unit
    }

    /// Returns lexical and parser diagnostics.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Consumes the result and returns its diagnostics.
    #[must_use]
    pub fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }

    /// Consumes the result and returns the unit and diagnostics separately.
    #[must_use]
    pub fn into_parts(self) -> (CompilationUnit, Vec<Diagnostic>) {
        (self.unit, self.diagnostics)
    }
}

/// Lexes and parses UTF-8 Tegal source text associated with `file`.
#[must_use]
pub fn parse(file: FileId, text: &str) -> ParseResult {
    let lexed = lex(file, text);
    let (tokens, mut diagnostics) = lexed.into_parts();
    let mut parser = Parser::new(file, text, &tokens);
    let unit = parser.parse_compilation_unit();
    diagnostics.extend(parser.diagnostics);
    ParseResult { unit, diagnostics }
}

struct Parser<'a> {
    file: FileId,
    text: &'a str,
    tokens: &'a [Token],
    pos: usize,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Parser<'a> {
    fn new(file: FileId, text: &'a str, tokens: &'a [Token]) -> Self {
        Self {
            file,
            text,
            tokens,
            pos: 0,
            diagnostics: Vec::new(),
        }
    }

    fn peek(&self) -> Token {
        self.peek_nth(0)
    }

    fn peek_nth(&self, offset: usize) -> Token {
        self.tokens
            .get(self.pos + offset)
            .copied()
            .unwrap_or_else(|| {
                let end = u32::try_from(self.text.len()).unwrap_or(u32::MAX);
                let span = SourceSpan::new(self.file, end, end).unwrap_or_else(|| {
                    SourceSpan::new(self.file, 0, 0).expect("empty span is always valid")
                });
                Token::new(TokenKind::Eof, span)
            })
    }

    fn advance(&mut self) -> Token {
        let token = self.peek();
        if token.kind() != TokenKind::Eof {
            self.pos += 1;
        }
        token
    }

    fn check(&self, kind: TokenKind) -> bool {
        self.peek().kind() == kind
    }

    fn eat(&mut self, kind: TokenKind) -> Option<Token> {
        if self.check(kind) {
            Some(self.advance())
        } else {
            None
        }
    }

    fn at_eof(&self) -> bool {
        self.peek().kind() == TokenKind::Eof
    }

    fn expect_kind(&mut self, kind: TokenKind, expectation: &str) -> Option<Token> {
        if self.check(kind) {
            Some(self.advance())
        } else {
            let found = self.peek();
            self.error(
                found.span(),
                format!("expected {expectation}, found {}", found.kind().describe()),
            );
            None
        }
    }

    fn expect_identifier(&mut self, expectation: &str) -> Option<Ident> {
        if self.peek().kind() == TokenKind::Identifier {
            let token = self.advance();
            Some(Ident {
                name: self.token_text(token).to_owned(),
                span: token.span(),
            })
        } else {
            let found = self.peek();
            self.error(
                found.span(),
                format!("expected {expectation}, found {}", found.kind().describe()),
            );
            None
        }
    }

    fn token_text(&self, token: Token) -> &'a str {
        let span = token.span();
        let start = span.start() as usize;
        let end = span.end() as usize;
        self.text.get(start..end).unwrap_or("")
    }

    fn last_span(&self) -> SourceSpan {
        if self.pos > 0 {
            self.tokens
                .get(self.pos - 1)
                .map(|token| token.span())
                .unwrap_or_else(|| self.peek().span())
        } else {
            self.peek().span()
        }
    }

    fn join(&self, start: SourceSpan, end: SourceSpan) -> SourceSpan {
        let start_offset = start.start();
        let end_offset = end.end().max(start_offset);
        SourceSpan::new(self.file, start_offset, end_offset).unwrap_or(start)
    }

    fn error(&mut self, span: SourceSpan, message: impl Into<String>) {
        let code =
            DiagnosticCode::parse("TGL-E1000").expect("static diagnostic code TGL-E1000 is valid");
        self.diagnostics
            .push(Diagnostic::new(code, Severity::Error, message).with_primary_span(span));
    }

    fn parse_compilation_unit(&mut self) -> CompilationUnit {
        let package = if self.check(TokenKind::Package) {
            self.parse_package_decl()
        } else {
            None
        };

        let mut imports = Vec::new();
        while self.check(TokenKind::Import) {
            let before = self.pos;
            if let Some(import) = self.parse_import_decl() {
                imports.push(import);
            }
            if self.pos == before {
                self.advance();
            }
        }

        let mut declarations = Vec::new();
        while !self.at_eof() {
            let before = self.pos;
            if is_type_decl_starter(self.peek().kind()) {
                if let Some(declaration) = self.parse_type_decl() {
                    declarations.push(declaration);
                } else {
                    self.sync_top_level();
                }
            } else {
                let found = self.peek();
                self.error(
                    found.span(),
                    format!(
                        "expected type declaration, found {}",
                        found.kind().describe()
                    ),
                );
                self.advance();
                self.sync_top_level();
            }
            if self.pos == before && !self.at_eof() {
                self.advance();
            }
        }

        let end = u32::try_from(self.text.len())
            .ok()
            .and_then(|end| SourceSpan::new(self.file, 0, end))
            .unwrap_or_else(|| self.peek().span());
        CompilationUnit {
            package,
            imports,
            declarations,
            span: end,
        }
    }

    fn parse_package_decl(&mut self) -> Option<PackageDecl> {
        let start = self.expect_kind(TokenKind::Package, "keyword 'package'")?;
        let Some(name) = self.parse_qualified_name("package name") else {
            self.sync_after_header();
            return None;
        };
        if self.expect_kind(TokenKind::Semicolon, "';'").is_none() {
            self.sync_after_header();
        }
        let end = self.last_span();
        Some(PackageDecl {
            span: self.join(start.span(), end),
            name,
        })
    }

    fn parse_import_decl(&mut self) -> Option<ImportDecl> {
        let start = self.expect_kind(TokenKind::Import, "keyword 'import'")?;
        let Some(name) = self.parse_qualified_name("import name") else {
            self.sync_after_header();
            return None;
        };
        if self.expect_kind(TokenKind::Semicolon, "';'").is_none() {
            self.sync_after_header();
        }
        let end = self.last_span();
        Some(ImportDecl {
            span: self.join(start.span(), end),
            name,
        })
    }

    fn sync_after_header(&mut self) {
        while !self.at_eof() {
            if self.check(TokenKind::Semicolon) {
                self.advance();
                return;
            }
            if is_type_decl_starter(self.peek().kind()) || self.check(TokenKind::Import) {
                return;
            }
            self.advance();
        }
    }

    fn parse_qualified_name(&mut self, expectation: &str) -> Option<QualifiedName> {
        let first = self.expect_identifier(expectation)?;
        let mut segments = vec![first.clone()];
        while self.check(TokenKind::Dot) {
            if self.peek_nth(1).kind() != TokenKind::Identifier {
                let dot = self.peek();
                self.error(
                    dot.span(),
                    format!(
                        "expected identifier after '.', found {}",
                        self.peek_nth(1).kind().describe()
                    ),
                );
                break;
            }
            self.advance(); // dot
            let segment = self.expect_identifier("name segment")?;
            segments.push(segment);
        }
        let start = segments[0].span;
        let end = segments[segments.len() - 1].span;
        Some(QualifiedName {
            segments,
            span: self.join(start, end),
        })
    }

    fn parse_annotations_and_modifiers(&mut self) -> (Vec<Annotation>, Vec<Modifier>) {
        let mut annotations = Vec::new();
        let mut modifiers = Vec::new();

        loop {
            if self.check(TokenKind::At) {
                let at = self.advance();
                let Some(name) = self.parse_qualified_name("annotation name") else {
                    continue;
                };
                let mut value = None;
                let mut end = name.span;
                if self.eat(TokenKind::LParen).is_some() {
                    if self.check(TokenKind::StringLiteral) {
                        let token = self.advance();
                        value = Some(decode_string_token(self.token_text(token)));
                    } else {
                        let found = self.peek();
                        self.error(
                            found.span(),
                            format!(
                                "expected string literal annotation argument, found {}",
                                found.kind().describe()
                            ),
                        );
                    }
                    if let Some(closing) =
                        self.expect_kind(TokenKind::RParen, "')' to close annotation argument")
                    {
                        end = closing.span();
                    }
                }
                let span = self.join(at.span(), end);
                annotations.push(Annotation { name, value, span });
                continue;
            }

            if let Some(modifier) = modifier_from(self.peek().kind()) {
                let token = self.advance();
                if modifiers.contains(&modifier) {
                    self.error(
                        token.span(),
                        format!("duplicate modifier '{}'", modifier.keyword()),
                    );
                } else {
                    modifiers.push(modifier);
                }
                continue;
            }

            break;
        }

        (annotations, modifiers)
    }

    fn parse_type_decl(&mut self) -> Option<TypeDecl> {
        let start = self.peek();
        let (annotations, modifiers) = self.parse_annotations_and_modifiers();

        let kind = match self.peek().kind() {
            TokenKind::Class => {
                self.advance();
                TypeDeclKind::Class
            }
            TokenKind::Interface => {
                self.advance();
                TypeDeclKind::Interface
            }
            TokenKind::Struct => {
                self.advance();
                TypeDeclKind::Struct
            }
            TokenKind::Enum => {
                self.advance();
                TypeDeclKind::Enum
            }
            _ => {
                let found = self.peek();
                self.error(
                    found.span(),
                    format!(
                        "expected 'class', 'interface', 'struct', or 'enum', found {}",
                        found.kind().describe()
                    ),
                );
                return None;
            }
        };

        let name = self.expect_identifier("type name")?;
        let type_parameters = if self.check(TokenKind::Less) {
            self.parse_type_parameters()
        } else {
            Vec::new()
        };

        let mut extends = Vec::new();
        if self.eat(TokenKind::Extends).is_some() {
            self.parse_type_list(&mut extends);
        }
        let mut implements = Vec::new();
        if self.eat(TokenKind::Implements).is_some() {
            self.parse_type_list(&mut implements);
        }

        if kind == TypeDeclKind::Enum {
            let (variants, body_end) = self.parse_enum_body();
            let end = body_end.map_or_else(|| self.last_span(), |token| token.span());
            return Some(TypeDecl {
                annotations,
                modifiers,
                kind,
                name,
                type_parameters,
                extends,
                implements,
                members: Vec::new(),
                variants,
                span: self.join(start.span(), end),
            });
        }

        let _open_brace = self.expect_kind(TokenKind::LBrace, "'{' to start type body")?;

        let mut members = Vec::new();
        while !self.at_eof() && !self.check(TokenKind::RBrace) {
            let before = self.pos;
            if let Some(member) = self.parse_member() {
                if kind == TypeDeclKind::Struct && !matches!(member, Member::Field(_)) {
                    let span = member.span();
                    self.error(span, "struct members must be field declarations");
                } else {
                    members.push(member);
                }
            } else {
                self.recover_member(before);
            }
        }

        let closing = self.expect_kind(TokenKind::RBrace, "'}' to close type body");
        let end = closing.map_or_else(|| self.last_span(), |token| token.span());

        Some(TypeDecl {
            annotations,
            modifiers,
            kind,
            name,
            type_parameters,
            extends,
            implements,
            members,
            variants: Vec::new(),
            span: self.join(start.span(), end),
        })
    }

    fn parse_enum_body(&mut self) -> (Vec<EnumVariant>, Option<Token>) {
        let mut variants = Vec::new();
        if self
            .expect_kind(TokenKind::LBrace, "'{' to start enum body")
            .is_none()
        {
            return (variants, None);
        }
        while !self.at_eof() && !self.check(TokenKind::RBrace) {
            let Some(name) = self.expect_identifier("enum constant name") else {
                while !self.at_eof()
                    && !self.check(TokenKind::RBrace)
                    && !self.check(TokenKind::Comma)
                {
                    self.advance();
                }
                if self.eat(TokenKind::Comma).is_none() && !self.check(TokenKind::RBrace) {
                    break;
                }
                continue;
            };
            let span = name.span;
            if variants
                .iter()
                .any(|variant: &EnumVariant| variant.name.name == name.name)
            {
                self.error(span, format!("duplicate enum constant '{}'", name.name));
            } else {
                variants.push(EnumVariant { name, span });
            }
            if self.eat(TokenKind::Comma).is_some() {
                continue;
            }
            if self.check(TokenKind::Semicolon) {
                self.advance();
            }
            break;
        }
        let closing = self.expect_kind(TokenKind::RBrace, "'}' to close enum body");
        if closing.is_some() {
            let _ = self.eat(TokenKind::Semicolon);
        }
        (variants, closing)
    }

    fn parse_type_parameters(&mut self) -> Vec<TypeParameter> {
        let Some(_open) = self.expect_kind(TokenKind::Less, "'<'") else {
            return Vec::new();
        };
        let mut parameters = Vec::new();
        if self.check(TokenKind::Greater) {
            self.error(
                self.peek().span(),
                "expected type parameter name, found '>'",
            );
            self.advance();
            return parameters;
        }

        loop {
            match self.expect_identifier("type parameter name") {
                Some(name) => {
                    let span = name.span;
                    parameters.push(TypeParameter { name, span });
                }
                None => {
                    while !self.at_eof()
                        && !self.check(TokenKind::Greater)
                        && !self.check(TokenKind::Comma)
                        && !self.check(TokenKind::LBrace)
                    {
                        self.advance();
                    }
                }
            }

            if self.eat(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }

        let _ = self.expect_kind(TokenKind::Greater, "'>' to close type parameters");
        parameters
    }

    fn parse_type_list(&mut self, output: &mut Vec<TypeRef>) {
        while let Some(ty) = self.parse_type_ref() {
            output.push(ty);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
    }

    fn parse_type_ref(&mut self) -> Option<TypeRef> {
        let start = self.peek();
        let kind = if let Some(primitive) = primitive_from(start.kind()) {
            self.advance();
            TypeRefKind::Primitive(primitive)
        } else if start.kind() == TokenKind::Identifier {
            if self.token_text(start) == "ptr" && self.peek_nth(1).kind() == TokenKind::Less {
                self.advance();
                self.advance();
                let is_const = if self.check(TokenKind::Identifier)
                    && self.token_text(self.peek()) == "const"
                {
                    self.advance();
                    true
                } else {
                    false
                };
                let target = self.parse_type_ref()?;
                let _ = self.expect_kind(TokenKind::Greater, "'>' to close pointer type");
                TypeRefKind::Pointer {
                    is_const,
                    target: Box::new(target),
                }
            } else {
                let name = self.parse_qualified_name("type name")?;
                let mut type_arguments = Vec::new();
                if self.check(TokenKind::Less) {
                    self.parse_type_arguments(&mut type_arguments);
                }
                TypeRefKind::Named(NamedType {
                    name,
                    type_arguments,
                })
            }
        } else {
            self.error(
                start.span(),
                format!("expected type, found {}", start.kind().describe()),
            );
            return None;
        };

        let nullable = self.eat(TokenKind::Question).is_some();
        let mut array_dimensions: u32 = 0;
        while self.check(TokenKind::LBracket) && self.peek_nth(1).kind() == TokenKind::RBracket {
            self.advance();
            self.advance();
            array_dimensions = array_dimensions.saturating_add(1);
        }

        let span = self.join(start.span(), self.last_span());
        Some(TypeRef {
            kind,
            nullable,
            array_dimensions,
            span,
        })
    }

    fn parse_type_arguments(&mut self, output: &mut Vec<TypeRef>) {
        let Some(_open) = self.expect_kind(TokenKind::Less, "'<'") else {
            return;
        };

        if self.check(TokenKind::Greater) {
            self.error(self.peek().span(), "expected type argument, found '>'");
            self.advance();
            return;
        }

        while let Some(ty) = self.parse_type_ref() {
            output.push(ty);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        let _ = self.expect_kind(TokenKind::Greater, "'>' to close type arguments");
    }

    fn parse_member(&mut self) -> Option<Member> {
        let start = self.peek();
        let (annotations, modifiers) = self.parse_annotations_and_modifiers();

        if self.at_eof() || self.check(TokenKind::RBrace) {
            let found = self.peek();
            self.error(
                found.span(),
                format!(
                    "expected member declaration, found {}",
                    found.kind().describe()
                ),
            );
            return None;
        }

        if self.peek().kind() == TokenKind::Identifier
            && self.peek_nth(1).kind() == TokenKind::LParen
        {
            let name = self.expect_identifier("constructor name")?;
            let parameters = self.parse_parameters();
            let body = if self.check(TokenKind::LBrace) {
                Some(self.parse_block())
            } else {
                let _ = self.expect_kind(TokenKind::Semicolon, "';' or constructor body");
                None
            };
            let span = self.join(start.span(), self.last_span());
            return Some(Member::Constructor(ConstructorDecl {
                annotations,
                modifiers,
                name,
                parameters,
                body,
                span,
            }));
        }

        let ty = self.parse_type_ref()?;
        let name = self.expect_identifier("member name")?;

        if self.check(TokenKind::LParen) {
            let parameters = self.parse_parameters();
            let body = if self.check(TokenKind::LBrace) {
                Some(self.parse_block())
            } else {
                let _ = self.expect_kind(TokenKind::Semicolon, "';' or method body");
                None
            };
            let span = self.join(start.span(), self.last_span());
            return Some(Member::Method(MethodDecl {
                annotations,
                modifiers,
                return_type: ty,
                name,
                parameters,
                body,
                span,
            }));
        }

        let initializer = if self.eat(TokenKind::Assign).is_some() {
            self.parse_expression()
        } else {
            None
        };
        let _ = self.expect_kind(TokenKind::Semicolon, "';' after field declaration");
        let span = self.join(start.span(), self.last_span());
        Some(Member::Field(FieldDecl {
            annotations,
            modifiers,
            ty,
            name,
            initializer,
            span,
        }))
    }

    fn recover_member(&mut self, before: usize) {
        if self.pos == before {
            self.advance();
        }
        while !self.at_eof() && !self.check(TokenKind::RBrace) && !self.check(TokenKind::Semicolon)
        {
            if self.check(TokenKind::LBrace) {
                self.skip_balanced_braces();
                continue;
            }
            self.advance();
        }
        if self.check(TokenKind::Semicolon) {
            self.advance();
        }
    }

    fn skip_balanced_braces(&mut self) {
        if !self.check(TokenKind::LBrace) {
            return;
        }
        let mut depth: usize = 0;
        while !self.at_eof() {
            match self.peek().kind() {
                TokenKind::LBrace => {
                    depth += 1;
                    self.advance();
                }
                TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                    self.advance();
                    if depth == 0 {
                        return;
                    }
                }
                _ => {
                    self.advance();
                }
            }
        }
    }

    fn parse_parameters(&mut self) -> Vec<Parameter> {
        if self.expect_kind(TokenKind::LParen, "'('").is_none() {
            return Vec::new();
        }
        let mut parameters = Vec::new();
        if self.eat(TokenKind::RParen).is_some() {
            return parameters;
        }

        loop {
            let start = self.peek();
            let ty = self.parse_type_ref();
            let name = self.expect_identifier("parameter name");
            if let (Some(ty), Some(name)) = (ty, name) {
                let span = self.join(start.span(), self.last_span());
                parameters.push(Parameter { ty, name, span });
            }

            if self.eat(TokenKind::Comma).is_some() {
                if self.check(TokenKind::RParen) {
                    let found = self.peek();
                    self.error(found.span(), "expected parameter after ',', found ')'");
                    break;
                }
                continue;
            }
            break;
        }

        let _ = self.expect_kind(TokenKind::RParen, "')'");
        parameters
    }

    fn parse_block(&mut self) -> Block {
        let start = self
            .expect_kind(TokenKind::LBrace, "'{'")
            .unwrap_or_else(|| self.peek());
        let mut statements = Vec::new();

        while !self.at_eof() && !self.check(TokenKind::RBrace) {
            let before = self.pos;
            if let Some(statement) = self.parse_statement() {
                statements.push(statement);
            } else {
                if self.pos == before {
                    self.advance();
                }
                self.recover_statement();
            }
        }

        let _ = self.expect_kind(TokenKind::RBrace, "'}' to close block");
        Block {
            statements,
            span: self.join(start.span(), self.last_span()),
        }
    }

    fn recover_statement(&mut self) {
        while !self.at_eof() && !self.check(TokenKind::RBrace) && !self.check(TokenKind::Semicolon)
        {
            self.advance();
        }
        if self.check(TokenKind::Semicolon) {
            self.advance();
        }
    }

    fn parse_statement(&mut self) -> Option<Statement> {
        match self.peek().kind() {
            TokenKind::LBrace => Some(Statement::Block(self.parse_block())),
            TokenKind::Semicolon => {
                let token = self.advance();
                Some(Statement::Empty { span: token.span() })
            }
            TokenKind::Return => self.parse_return_statement(),
            TokenKind::If => self.parse_if_statement(),
            TokenKind::While => self.parse_while_statement(),
            TokenKind::Break => {
                let start = self.advance();
                let _ = self.expect_kind(TokenKind::Semicolon, "';'");
                Some(Statement::Break {
                    span: self.join(start.span(), self.last_span()),
                })
            }
            TokenKind::Continue => {
                let start = self.advance();
                let _ = self.expect_kind(TokenKind::Semicolon, "';'");
                Some(Statement::Continue {
                    span: self.join(start.span(), self.last_span()),
                })
            }
            TokenKind::Borrow => self.parse_borrow_decl(),
            TokenKind::Unsafe => self.parse_unsafe_statement(),
            TokenKind::Stack
            | TokenKind::Heap
            | TokenKind::Inline
            | TokenKind::Shared
            | TokenKind::Weak
            | TokenKind::Final
            | TokenKind::Var => self.parse_local_var_decl(),
            _ if self.is_local_var_start() => self.parse_local_var_decl(),
            _ => self.parse_expression_statement(),
        }
    }

    fn parse_return_statement(&mut self) -> Option<Statement> {
        let start = self.advance();
        let value = if self.check(TokenKind::Semicolon) {
            None
        } else {
            let expression = self.parse_expression()?;
            Some(expression)
        };
        let _ = self.expect_kind(TokenKind::Semicolon, "';' after return statement");
        Some(Statement::Return {
            value,
            span: self.join(start.span(), self.last_span()),
        })
    }

    fn parse_if_statement(&mut self) -> Option<Statement> {
        let start = self.advance();
        let _ = self.expect_kind(TokenKind::LParen, "'(' after 'if'");
        let condition = self.parse_expression()?;
        let _ = self.expect_kind(TokenKind::RParen, "')' after if condition");
        let then_branch = Box::new(self.parse_statement()?);
        let else_branch = if self.eat(TokenKind::Else).is_some() {
            Some(Box::new(self.parse_statement()?))
        } else {
            None
        };
        Some(Statement::If {
            condition,
            then_branch,
            else_branch,
            span: self.join(start.span(), self.last_span()),
        })
    }

    fn parse_while_statement(&mut self) -> Option<Statement> {
        let start = self.advance();
        let _ = self.expect_kind(TokenKind::LParen, "'(' after 'while'");
        let condition = self.parse_expression()?;
        let _ = self.expect_kind(TokenKind::RParen, "')' after while condition");
        let body = Box::new(self.parse_statement()?);
        Some(Statement::While {
            condition,
            body,
            span: self.join(start.span(), self.last_span()),
        })
    }

    fn parse_local_var_decl(&mut self) -> Option<Statement> {
        let start = self.peek();
        let mut storage = None;
        let mut ownership = None;
        let mut is_final = false;
        loop {
            let kind = self.peek().kind();
            if let Some(parsed) = storage_class_from(kind) {
                if storage.is_some() {
                    break;
                }
                storage = Some(parsed);
                self.advance();
            } else if let Some(parsed) = ownership_kind_from(kind) {
                if ownership.is_some() {
                    break;
                }
                ownership = Some(parsed);
                self.advance();
            } else if kind == TokenKind::Final {
                if is_final {
                    break;
                }
                is_final = true;
                self.advance();
            } else {
                break;
            }
        }
        let ty = if self.eat(TokenKind::Var).is_some() {
            None
        } else {
            Some(self.parse_type_ref()?)
        };
        let name = self.expect_identifier("variable name")?;
        let initializer = if self.eat(TokenKind::Assign).is_some() {
            Some(self.parse_expression()?)
        } else {
            None
        };
        let _ = self.expect_kind(TokenKind::Semicolon, "';' after variable declaration");
        Some(Statement::LocalVar(LocalVarDecl {
            storage,
            ownership,
            is_final,
            ty,
            name,
            initializer,
            span: self.join(start.span(), self.last_span()),
        }))
    }

    fn parse_borrow_decl(&mut self) -> Option<Statement> {
        let start = self.advance();
        let is_mutable = self.eat(TokenKind::Mut).is_some();
        let ty = if self.eat(TokenKind::Var).is_some() {
            None
        } else {
            Some(self.parse_type_ref()?)
        };
        let name = self.expect_identifier("borrow binding name")?;
        let _ = self.expect_kind(TokenKind::Assign, "'=' in borrow declaration");
        let initializer = self.parse_expression()?;
        let _ = self.expect_kind(TokenKind::Semicolon, "';' after borrow declaration");
        Some(Statement::Borrow(BorrowDecl {
            is_mutable,
            ty,
            name,
            initializer,
            span: self.join(start.span(), self.last_span()),
        }))
    }

    fn parse_unsafe_statement(&mut self) -> Option<Statement> {
        let start = self.advance();
        if !self.check(TokenKind::LBrace) {
            let found = self.peek();
            self.error(
                found.span(),
                format!(
                    "expected '{{' after 'unsafe', found {}",
                    found.kind().describe()
                ),
            );
            return None;
        }
        let block = self.parse_block();
        Some(Statement::Unsafe {
            block,
            span: self.join(start.span(), self.last_span()),
        })
    }

    fn is_local_var_start(&self) -> bool {
        let tokens = self.tokens;
        let mut index = self.pos;

        while tokens.get(index).is_some_and(|token| {
            matches!(
                token.kind(),
                TokenKind::Final
                    | TokenKind::Stack
                    | TokenKind::Heap
                    | TokenKind::Inline
                    | TokenKind::Shared
                    | TokenKind::Weak
            )
        }) {
            index += 1;
        }

        let Some(token) = tokens.get(index) else {
            return false;
        };

        if token.kind() == TokenKind::Var {
            return tokens
                .get(index + 1)
                .is_some_and(|next| next.kind() == TokenKind::Identifier);
        }

        if primitive_from(token.kind()).is_some() {
            index += 1;
        } else if token.kind() == TokenKind::Identifier {
            index += 1;
            while tokens
                .get(index)
                .is_some_and(|current| current.kind() == TokenKind::Dot)
                && tokens
                    .get(index + 1)
                    .is_some_and(|next| next.kind() == TokenKind::Identifier)
            {
                index += 2;
            }
        } else {
            return false;
        }

        if tokens
            .get(index)
            .is_some_and(|token| token.kind() == TokenKind::Less)
        {
            let mut depth: usize = 0;
            loop {
                let Some(kind) = tokens.get(index).map(|token| token.kind()) else {
                    return false;
                };
                match kind {
                    TokenKind::Less => {
                        depth += 1;
                        index += 1;
                    }
                    TokenKind::Greater => {
                        depth = depth.saturating_sub(1);
                        index += 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    TokenKind::Identifier
                    | TokenKind::Comma
                    | TokenKind::Dot
                    | TokenKind::Question
                    | TokenKind::LBracket
                    | TokenKind::RBracket => {
                        index += 1;
                    }
                    TokenKind::Boolean
                    | TokenKind::Byte
                    | TokenKind::Short
                    | TokenKind::Int
                    | TokenKind::Long
                    | TokenKind::U8
                    | TokenKind::U16
                    | TokenKind::U32
                    | TokenKind::U64
                    | TokenKind::Isize
                    | TokenKind::Usize
                    | TokenKind::Float
                    | TokenKind::Double
                    | TokenKind::Char
                    | TokenKind::Void => {
                        index += 1;
                    }
                    _ => return false,
                }
            }
        }

        if tokens
            .get(index)
            .is_some_and(|token| token.kind() == TokenKind::Question)
        {
            index += 1;
        }

        while tokens
            .get(index)
            .is_some_and(|token| token.kind() == TokenKind::LBracket)
            && tokens
                .get(index + 1)
                .is_some_and(|token| token.kind() == TokenKind::RBracket)
        {
            index += 2;
        }

        tokens
            .get(index)
            .is_some_and(|token| token.kind() == TokenKind::Identifier)
    }

    fn parse_expression_statement(&mut self) -> Option<Statement> {
        let expression = self.parse_expression()?;
        let start = expression.span();
        let _ = self.expect_kind(TokenKind::Semicolon, "';' after expression");
        Some(Statement::Expression {
            expression,
            span: self.join(start, self.last_span()),
        })
    }

    fn parse_expression(&mut self) -> Option<Expression> {
        self.parse_assignment()
    }

    fn parse_assignment(&mut self) -> Option<Expression> {
        let left = self.parse_logical_or()?;
        let Some(operator) = assignment_operator_from(self.peek().kind()) else {
            return Some(left);
        };
        self.advance();
        let right = self.parse_assignment()?;
        let span = self.join(left.span(), right.span());
        Some(Expression {
            kind: ExpressionKind::Assignment {
                target: Box::new(left),
                operator,
                value: Box::new(right),
            },
            span,
        })
    }

    fn parse_logical_or(&mut self) -> Option<Expression> {
        let mut left = self.parse_logical_and()?;
        while self.peek().kind() == TokenKind::PipePipe {
            self.advance();
            let right = self.parse_logical_and()?;
            left = binary_expression(left, BinaryOperator::LogicalOr, right);
        }
        Some(left)
    }

    fn parse_logical_and(&mut self) -> Option<Expression> {
        let mut left = self.parse_bitwise_or()?;
        while self.peek().kind() == TokenKind::AmpAmp {
            self.advance();
            let right = self.parse_bitwise_or()?;
            left = binary_expression(left, BinaryOperator::LogicalAnd, right);
        }
        Some(left)
    }

    fn parse_bitwise_or(&mut self) -> Option<Expression> {
        let mut left = self.parse_bitwise_xor()?;
        while self.peek().kind() == TokenKind::Pipe {
            self.advance();
            let right = self.parse_bitwise_xor()?;
            left = binary_expression(left, BinaryOperator::BitOr, right);
        }
        Some(left)
    }

    fn parse_bitwise_xor(&mut self) -> Option<Expression> {
        let mut left = self.parse_bitwise_and()?;
        while self.peek().kind() == TokenKind::Caret {
            self.advance();
            let right = self.parse_bitwise_and()?;
            left = binary_expression(left, BinaryOperator::BitXor, right);
        }
        Some(left)
    }

    fn parse_bitwise_and(&mut self) -> Option<Expression> {
        let mut left = self.parse_equality()?;
        while self.peek().kind() == TokenKind::Amp {
            self.advance();
            let right = self.parse_equality()?;
            left = binary_expression(left, BinaryOperator::BitAnd, right);
        }
        Some(left)
    }

    fn parse_equality(&mut self) -> Option<Expression> {
        let mut left = self.parse_relational()?;
        loop {
            let operator = match self.peek().kind() {
                TokenKind::EqEq => BinaryOperator::Equal,
                TokenKind::NotEq => BinaryOperator::NotEqual,
                _ => break,
            };
            self.advance();
            let right = self.parse_relational()?;
            left = binary_expression(left, operator, right);
        }
        Some(left)
    }

    fn parse_relational(&mut self) -> Option<Expression> {
        let mut left = self.parse_additive()?;
        loop {
            let operator = match self.peek().kind() {
                TokenKind::Less => BinaryOperator::Less,
                TokenKind::LessEq => BinaryOperator::LessOrEqual,
                TokenKind::Greater => BinaryOperator::Greater,
                TokenKind::GreaterEq => BinaryOperator::GreaterOrEqual,
                _ => break,
            };
            self.advance();
            let right = self.parse_additive()?;
            left = binary_expression(left, operator, right);
        }
        Some(left)
    }

    fn parse_additive(&mut self) -> Option<Expression> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let operator = match self.peek().kind() {
                TokenKind::Plus => BinaryOperator::Add,
                TokenKind::Minus => BinaryOperator::Subtract,
                _ => break,
            };
            self.advance();
            let right = self.parse_multiplicative()?;
            left = binary_expression(left, operator, right);
        }
        Some(left)
    }

    fn parse_multiplicative(&mut self) -> Option<Expression> {
        let mut left = self.parse_cast()?;
        loop {
            let operator = match self.peek().kind() {
                TokenKind::Star => BinaryOperator::Multiply,
                TokenKind::Slash => BinaryOperator::Divide,
                TokenKind::Percent => BinaryOperator::Remainder,
                _ => break,
            };
            self.advance();
            let right = self.parse_cast()?;
            left = binary_expression(left, operator, right);
        }
        Some(left)
    }

    fn parse_cast(&mut self) -> Option<Expression> {
        let mut expression = self.parse_unary()?;
        while self.eat(TokenKind::As).is_some() {
            let ty = self.parse_type_ref()?;
            let span = self.join(expression.span(), ty.span);
            expression = Expression {
                kind: ExpressionKind::Cast {
                    expression: Box::new(expression),
                    ty,
                },
                span,
            };
        }
        Some(expression)
    }

    fn parse_unary(&mut self) -> Option<Expression> {
        let start = self.peek();
        if start.kind() == TokenKind::Amp {
            self.advance();
            let operator = if self.eat(TokenKind::Mut).is_some() {
                UnaryOperator::AddressOfMut
            } else {
                UnaryOperator::AddressOf
            };
            let operand = self.parse_unary()?;
            let span = self.join(start.span(), operand.span());
            return Some(Expression {
                kind: ExpressionKind::Unary {
                    operator,
                    operand: Box::new(operand),
                },
                span,
            });
        }
        if start.kind() == TokenKind::Star {
            self.advance();
            let operand = self.parse_unary()?;
            let span = self.join(start.span(), operand.span());
            return Some(Expression {
                kind: ExpressionKind::Unary {
                    operator: UnaryOperator::Dereference,
                    operand: Box::new(operand),
                },
                span,
            });
        }
        let unary = match start.kind() {
            TokenKind::Bang => Some(UnaryOperator::Not),
            TokenKind::Minus => Some(UnaryOperator::Negate),
            TokenKind::Plus => Some(UnaryOperator::Plus),
            TokenKind::Tilde => Some(UnaryOperator::BitNot),
            _ => None,
        };

        if let Some(operator) = unary {
            self.advance();
            let operand = self.parse_unary()?;
            let span = self.join(start.span(), operand.span());
            return Some(Expression {
                kind: ExpressionKind::Unary {
                    operator,
                    operand: Box::new(operand),
                },
                span,
            });
        }

        if start.kind() == TokenKind::Move {
            self.advance();
            let operand = self.parse_unary()?;
            let span = self.join(start.span(), operand.span());
            return Some(Expression {
                kind: ExpressionKind::Move(Box::new(operand)),
                span,
            });
        }

        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Option<Expression> {
        let mut expression = self.parse_primary()?;
        loop {
            if self.check(TokenKind::Dot) {
                self.advance();
                let name = self.expect_identifier("member name")?;
                let span = self.join(expression.span(), name.span);
                expression = Expression {
                    kind: ExpressionKind::FieldAccess {
                        receiver: Box::new(expression),
                        name,
                    },
                    span,
                };
            } else if self.check(TokenKind::LParen) {
                let (arguments, end) = self.parse_arguments();
                let span = self.join(expression.span(), end);
                expression = Expression {
                    kind: ExpressionKind::Call {
                        callee: Box::new(expression),
                        arguments,
                    },
                    span,
                };
            } else if self.check(TokenKind::LBracket) {
                self.advance();
                let index = self.parse_expression()?;
                let _ = self.expect_kind(TokenKind::RBracket, "']' to close pointer index");
                let span = self.join(expression.span(), self.last_span());
                expression = Expression {
                    kind: ExpressionKind::Index {
                        target: Box::new(expression),
                        index: Box::new(index),
                    },
                    span,
                };
            } else {
                break;
            }
        }
        Some(expression)
    }

    fn parse_arguments(&mut self) -> (Vec<Expression>, SourceSpan) {
        let _ = self.expect_kind(TokenKind::LParen, "'('");
        let mut arguments = Vec::new();
        if self.eat(TokenKind::RParen).is_some() {
            return (arguments, self.last_span());
        }

        loop {
            if let Some(argument) = self.parse_expression() {
                arguments.push(argument);
            }
            if self.eat(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }

        let _ = self.expect_kind(TokenKind::RParen, "')' to close argument list");
        (arguments, self.last_span())
    }

    fn parse_primary(&mut self) -> Option<Expression> {
        let token = self.peek();
        match token.kind() {
            TokenKind::IntegerLiteral => {
                self.advance();
                let text = self.token_text(token).replace('_', "");
                Some(Expression {
                    kind: ExpressionKind::Literal(Literal::Integer(text)),
                    span: token.span(),
                })
            }
            TokenKind::FloatLiteral => {
                self.advance();
                let text = self.token_text(token).replace('_', "");
                Some(Expression {
                    kind: ExpressionKind::Literal(Literal::Float(text)),
                    span: token.span(),
                })
            }
            TokenKind::StringLiteral => {
                self.advance();
                let value = decode_string_token(self.token_text(token));
                Some(Expression {
                    kind: ExpressionKind::Literal(Literal::String(value)),
                    span: token.span(),
                })
            }
            TokenKind::CharLiteral => {
                self.advance();
                let value = decode_char_token(self.token_text(token));
                Some(Expression {
                    kind: ExpressionKind::Literal(Literal::Char(value)),
                    span: token.span(),
                })
            }
            TokenKind::True => {
                self.advance();
                Some(Expression {
                    kind: ExpressionKind::Literal(Literal::Boolean(true)),
                    span: token.span(),
                })
            }
            TokenKind::False => {
                self.advance();
                Some(Expression {
                    kind: ExpressionKind::Literal(Literal::Boolean(false)),
                    span: token.span(),
                })
            }
            TokenKind::Null => {
                self.advance();
                Some(Expression {
                    kind: ExpressionKind::Literal(Literal::Null),
                    span: token.span(),
                })
            }
            TokenKind::This => {
                self.advance();
                Some(Expression {
                    kind: ExpressionKind::This,
                    span: token.span(),
                })
            }
            TokenKind::Super => {
                self.advance();
                Some(Expression {
                    kind: ExpressionKind::Super,
                    span: token.span(),
                })
            }
            TokenKind::Identifier => {
                self.advance();
                Some(Expression {
                    kind: ExpressionKind::Identifier(Ident {
                        name: self.token_text(token).to_owned(),
                        span: token.span(),
                    }),
                    span: token.span(),
                })
            }
            TokenKind::New => self.parse_new_expression(),
            TokenKind::LParen => {
                let open = self.advance();
                let inner = self.parse_expression()?;
                let _ =
                    self.expect_kind(TokenKind::RParen, "')' to close parenthesized expression");
                let span = self.join(open.span(), self.last_span());
                Some(Expression {
                    kind: ExpressionKind::Parenthesized(Box::new(inner)),
                    span,
                })
            }
            _ => {
                self.error(
                    token.span(),
                    format!("expected expression, found {}", token.kind().describe()),
                );
                None
            }
        }
    }

    fn parse_new_expression(&mut self) -> Option<Expression> {
        let start = self.advance();
        let ty = self.parse_type_ref()?;
        if !self.check(TokenKind::LParen) {
            let found = self.peek();
            self.error(
                found.span(),
                format!(
                    "expected '(' after type in new expression, found {}",
                    found.kind().describe()
                ),
            );
            return None;
        }
        let (arguments, end) = self.parse_arguments();
        Some(Expression {
            kind: ExpressionKind::New { ty, arguments },
            span: self.join(start.span(), end),
        })
    }

    fn sync_top_level(&mut self) {
        while !self.at_eof() && !is_type_decl_starter(self.peek().kind()) {
            self.advance();
        }
    }
}

fn is_type_decl_starter(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Class
            | TokenKind::Interface
            | TokenKind::Struct
            | TokenKind::Enum
            | TokenKind::At
            | TokenKind::Public
            | TokenKind::Private
            | TokenKind::Protected
            | TokenKind::Static
            | TokenKind::Final
            | TokenKind::Abstract
    )
}

fn ownership_kind_from(kind: TokenKind) -> Option<OwnershipKind> {
    match kind {
        TokenKind::Shared => Some(OwnershipKind::Shared),
        TokenKind::Weak => Some(OwnershipKind::Weak),
        _ => None,
    }
}

fn storage_class_from(kind: TokenKind) -> Option<StorageClass> {
    Some(match kind {
        TokenKind::Stack => StorageClass::Stack,
        TokenKind::Heap => StorageClass::Heap,
        TokenKind::Inline => StorageClass::Inline,
        _ => return None,
    })
}

fn modifier_from(kind: TokenKind) -> Option<Modifier> {
    Some(match kind {
        TokenKind::Public => Modifier::Public,
        TokenKind::Private => Modifier::Private,
        TokenKind::Protected => Modifier::Protected,
        TokenKind::Static => Modifier::Static,
        TokenKind::Final => Modifier::Final,
        TokenKind::Abstract => Modifier::Abstract,
        _ => return None,
    })
}

fn primitive_from(kind: TokenKind) -> Option<PrimitiveType> {
    Some(match kind {
        TokenKind::Void => PrimitiveType::Void,
        TokenKind::Boolean => PrimitiveType::Boolean,
        TokenKind::Byte => PrimitiveType::Byte,
        TokenKind::Short => PrimitiveType::Short,
        TokenKind::Int => PrimitiveType::Int,
        TokenKind::Long => PrimitiveType::Long,
        TokenKind::U8 => PrimitiveType::U8,
        TokenKind::U16 => PrimitiveType::U16,
        TokenKind::U32 => PrimitiveType::U32,
        TokenKind::U64 => PrimitiveType::U64,
        TokenKind::Isize => PrimitiveType::Isize,
        TokenKind::Usize => PrimitiveType::Usize,
        TokenKind::Float => PrimitiveType::Float,
        TokenKind::Double => PrimitiveType::Double,
        TokenKind::Char => PrimitiveType::Char,
        _ => return None,
    })
}

fn assignment_operator_from(kind: TokenKind) -> Option<AssignmentOperator> {
    Some(match kind {
        TokenKind::Assign => AssignmentOperator::Assign,
        TokenKind::PlusAssign => AssignmentOperator::AddAssign,
        TokenKind::MinusAssign => AssignmentOperator::SubtractAssign,
        TokenKind::StarAssign => AssignmentOperator::MultiplyAssign,
        TokenKind::SlashAssign => AssignmentOperator::DivideAssign,
        TokenKind::PercentAssign => AssignmentOperator::RemainderAssign,
        TokenKind::AmpAssign => AssignmentOperator::BitAndAssign,
        TokenKind::PipeAssign => AssignmentOperator::BitOrAssign,
        TokenKind::CaretAssign => AssignmentOperator::BitXorAssign,
        _ => return None,
    })
}

fn binary_expression(left: Expression, operator: BinaryOperator, right: Expression) -> Expression {
    let start = left.span();
    let end = right.span();
    let span =
        SourceSpan::new(start.file(), start.start(), end.end().max(start.start())).unwrap_or(start);
    Expression {
        kind: ExpressionKind::Binary {
            left: Box::new(left),
            operator,
            right: Box::new(right),
        },
        span,
    }
}

fn decode_string_token(raw: &str) -> String {
    let inner = raw
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_else(|| raw.trim_matches('"'));
    decode_escapes(inner)
}

fn decode_char_token(raw: &str) -> char {
    let inner = raw
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or_else(|| raw.trim_matches('\''));
    decode_escapes(inner).chars().next().unwrap_or('\0')
}

fn decode_escapes(input: &str) -> String {
    let mut output = String::new();
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            output.push(ch);
            continue;
        }
        match chars.next() {
            Some('b') => output.push('\u{0008}'),
            Some('f') => output.push('\u{000C}'),
            Some('n') => output.push('\n'),
            Some('r') => output.push('\r'),
            Some('t') => output.push('\t'),
            Some('\\') => output.push('\\'),
            Some('\'') => output.push('\''),
            Some('"') => output.push('"'),
            Some('0') => output.push('\0'),
            Some('u') => {
                let mut value: u32 = 0;
                let mut valid = true;
                for _ in 0..4 {
                    match chars.next() {
                        Some(hex) if hex.is_ascii_hexdigit() => {
                            value = value * 16 + hex.to_digit(16).unwrap_or(0);
                        }
                        _ => {
                            valid = false;
                            break;
                        }
                    }
                }
                if valid {
                    if let Some(decoded) = char::from_u32(value) {
                        output.push(decoded);
                    }
                }
            }
            Some(other) => output.push(other),
            None => {}
        }
    }
    output
}
