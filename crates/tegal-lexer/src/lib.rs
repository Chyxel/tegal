//! Lexer for Tegal source files.
//!
//! The lexer converts UTF-8 `.tgl` source text into a flat token stream where
//! every token carries its [`SourceSpan`]. Trivia (whitespace and comments) is
//! skipped. Lexical errors are reported as [`Diagnostic`] values and the
//! lexer recovers so a single bad character does not hide later tokens.
//!
//! The initial lexical subset is documented in
//! `docs/adr/0002-initial-grammar-subset.md`.
//!
//! ## Lexical diagnostic codes
//!
//! | Code | Meaning |
//! |---|---|
//! | `TGL-E0001` | Invalid character outside comments and literals |
//! | `TGL-E0002` | Unterminated block comment |
//! | `TGL-E0003` | Unterminated string literal |
//! | `TGL-E0004` | Unterminated character literal |
//! | `TGL-E0005` | Invalid escape sequence |
//! | `TGL-E0006` | Malformed numeric literal |
//! | `TGL-E0007` | Invalid character literal |

use tegal_diagnostics::{Diagnostic, DiagnosticCode, Severity};
use tegal_source::{FileId, SourceSpan};

/// A lexical token kind.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TokenKind {
    /// An identifier such as `User` or `count`.
    Identifier,
    /// An integer literal such as `42` or `0xFF`.
    IntegerLiteral,
    /// A floating-point literal such as `1.5` or `2e10`.
    FloatLiteral,
    /// A string literal including quotes.
    StringLiteral,
    /// A character literal including quotes.
    CharLiteral,

    // Keywords
    /// `package`
    Package,
    /// `import`
    Import,
    /// `class`
    Class,
    /// `interface`
    Interface,
    /// `struct`
    Struct,
    /// `enum`
    Enum,
    /// `extends`
    Extends,
    /// `implements`
    Implements,
    /// `public`
    Public,
    /// `private`
    Private,
    /// `protected`
    Protected,
    /// `static`
    Static,
    /// `final`
    Final,
    /// `abstract`
    Abstract,
    /// `void`
    Void,
    /// `boolean`
    Boolean,
    /// `byte`
    Byte,
    /// `short`
    Short,
    /// `int`
    Int,
    /// `long`
    Long,
    /// `u8`
    U8,
    /// `u16`
    U16,
    /// `u32`
    U32,
    /// `u64`
    U64,
    /// `isize`
    Isize,
    /// `usize`
    Usize,
    /// `float`
    Float,
    /// `double`
    Double,
    /// `char`
    Char,
    /// `var`
    Var,
    /// `return`
    Return,
    /// `if`
    If,
    /// `else`
    Else,
    /// `while`
    While,
    /// `for`
    For,
    /// `do`
    Do,
    /// `break`
    Break,
    /// `continue`
    Continue,
    /// `true`
    True,
    /// `false`
    False,
    /// `null`
    Null,
    /// `new`
    New,
    /// `this`
    This,
    /// `super`
    Super,
    /// `move`
    Move,
    /// `as`
    As,
    /// `borrow`
    Borrow,
    /// `mut`
    Mut,
    /// `shared`
    Shared,
    /// `weak`
    Weak,
    /// `stack`
    Stack,
    /// `heap`
    Heap,
    /// `inline`
    Inline,
    /// `unsafe`
    Unsafe,

    // Punctuation and operators
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `;`
    Semicolon,
    /// `,`
    Comma,
    /// `.`
    Dot,
    /// `:`
    Colon,
    /// `?`
    Question,
    /// `@`
    At,
    /// `=`
    Assign,
    /// `==`
    EqEq,
    /// `!=`
    NotEq,
    /// `<`
    Less,
    /// `<=`
    LessEq,
    /// `>`
    Greater,
    /// `>=`
    GreaterEq,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `%`
    Percent,
    /// `++`
    PlusPlus,
    /// `--`
    MinusMinus,
    /// `!`
    Bang,
    /// `&&`
    AmpAmp,
    /// `||`
    PipePipe,
    /// `&`
    Amp,
    /// `|`
    Pipe,
    /// `^`
    Caret,
    /// `~`
    Tilde,
    /// `+=`
    PlusAssign,
    /// `-=`
    MinusAssign,
    /// `*=`
    StarAssign,
    /// `/=`
    SlashAssign,
    /// `%=`
    PercentAssign,
    /// `&=`
    AmpAssign,
    /// `|=`
    PipeAssign,
    /// `^=`
    CaretAssign,
    /// `->`
    Arrow,
    /// End of input.
    Eof,
}

impl TokenKind {
    /// Returns a human-readable description used in parser diagnostics.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Identifier => "identifier",
            Self::IntegerLiteral => "integer literal",
            Self::FloatLiteral => "float literal",
            Self::StringLiteral => "string literal",
            Self::CharLiteral => "character literal",
            Self::Package => "keyword 'package'",
            Self::Import => "keyword 'import'",
            Self::Class => "keyword 'class'",
            Self::Interface => "keyword 'interface'",
            Self::Struct => "keyword 'struct'",
            Self::Enum => "keyword 'enum'",
            Self::Extends => "keyword 'extends'",
            Self::Implements => "keyword 'implements'",
            Self::Public => "keyword 'public'",
            Self::Private => "keyword 'private'",
            Self::Protected => "keyword 'protected'",
            Self::Static => "keyword 'static'",
            Self::Final => "keyword 'final'",
            Self::Abstract => "keyword 'abstract'",
            Self::Void => "keyword 'void'",
            Self::Boolean => "keyword 'boolean'",
            Self::Byte => "keyword 'byte'",
            Self::Short => "keyword 'short'",
            Self::Int => "keyword 'int'",
            Self::Long => "keyword 'long'",
            Self::U8 => "keyword 'u8'",
            Self::U16 => "keyword 'u16'",
            Self::U32 => "keyword 'u32'",
            Self::U64 => "keyword 'u64'",
            Self::Isize => "keyword 'isize'",
            Self::Usize => "keyword 'usize'",
            Self::Float => "keyword 'float'",
            Self::Double => "keyword 'double'",
            Self::Char => "keyword 'char'",
            Self::Var => "keyword 'var'",
            Self::Return => "keyword 'return'",
            Self::If => "keyword 'if'",
            Self::Else => "keyword 'else'",
            Self::While => "keyword 'while'",
            Self::For => "keyword 'for'",
            Self::Do => "keyword 'do'",
            Self::Break => "keyword 'break'",
            Self::Continue => "keyword 'continue'",
            Self::True => "keyword 'true'",
            Self::False => "keyword 'false'",
            Self::Null => "keyword 'null'",
            Self::New => "keyword 'new'",
            Self::This => "keyword 'this'",
            Self::Super => "keyword 'super'",
            Self::Move => "keyword 'move'",
            Self::As => "keyword 'as'",
            Self::Borrow => "keyword 'borrow'",
            Self::Mut => "keyword 'mut'",
            Self::Shared => "keyword 'shared'",
            Self::Weak => "keyword 'weak'",
            Self::Stack => "keyword 'stack'",
            Self::Heap => "keyword 'heap'",
            Self::Inline => "keyword 'inline'",
            Self::Unsafe => "keyword 'unsafe'",
            Self::LParen => "'('",
            Self::RParen => "')'",
            Self::LBrace => "'{'",
            Self::RBrace => "'}'",
            Self::LBracket => "'['",
            Self::RBracket => "']'",
            Self::Semicolon => "';'",
            Self::Comma => "','",
            Self::Dot => "'.'",
            Self::Colon => "':'",
            Self::Question => "'?'",
            Self::At => "'@'",
            Self::Assign => "'='",
            Self::EqEq => "'=='",
            Self::NotEq => "'!='",
            Self::Less => "'<'",
            Self::LessEq => "'<='",
            Self::Greater => "'>'",
            Self::GreaterEq => "'>='",
            Self::Plus => "'+'",
            Self::Minus => "'-'",
            Self::Star => "'*'",
            Self::Slash => "'/'",
            Self::Percent => "'%'",
            Self::PlusPlus => "'++'",
            Self::MinusMinus => "'--'",
            Self::Bang => "'!'",
            Self::AmpAmp => "'&&'",
            Self::PipePipe => "'||'",
            Self::Amp => "'&'",
            Self::Pipe => "'|'",
            Self::Caret => "'^'",
            Self::Tilde => "'~'",
            Self::PlusAssign => "'+='",
            Self::MinusAssign => "'-='",
            Self::StarAssign => "'*='",
            Self::SlashAssign => "'/='",
            Self::PercentAssign => "'%='",
            Self::AmpAssign => "'&='",
            Self::PipeAssign => "'|='",
            Self::CaretAssign => "'^='",
            Self::Arrow => "'->'",
            Self::Eof => "end of file",
        }
    }
}

/// A lexical token with its source span.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Token {
    kind: TokenKind,
    span: SourceSpan,
}

impl Token {
    /// Creates a token with its kind and source span.
    #[must_use]
    pub const fn new(kind: TokenKind, span: SourceSpan) -> Self {
        Self { kind, span }
    }

    /// Returns the token kind.
    #[must_use]
    pub const fn kind(self) -> TokenKind {
        self.kind
    }

    /// Returns the token source span.
    #[must_use]
    pub const fn span(self) -> SourceSpan {
        self.span
    }
}

/// The result of lexing one source file.
///
/// The token stream always ends with a [`TokenKind::Eof`] token whose span is
/// empty at the end of the source text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LexResult {
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
    comments: Vec<SourceSpan>,
}

impl LexResult {
    /// Returns the tokens including the final end-of-file token.
    #[must_use]
    pub fn tokens(&self) -> &[Token] {
        &self.tokens
    }

    /// Returns the source spans of comments discarded as trivia.
    ///
    /// Spans appear in source order and cover the full comment text,
    /// including the `//` or `/* ... */` delimiters. An unterminated block
    /// comment spans from its opening delimiter to the end of the file.
    #[must_use]
    pub fn comments(&self) -> &[SourceSpan] {
        &self.comments
    }

    /// Consumes the result and returns its tokens.
    #[must_use]
    pub fn into_tokens(self) -> Vec<Token> {
        self.tokens
    }

    /// Returns lexical diagnostics in source order.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Consumes the result and returns its diagnostics.
    #[must_use]
    pub fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }

    /// Consumes the result and returns tokens and diagnostics separately.
    #[must_use]
    pub fn into_parts(self) -> (Vec<Token>, Vec<Diagnostic>) {
        (self.tokens, self.diagnostics)
    }
}

/// Lexes UTF-8 Tegal source text associated with `file`.
///
/// The text should be at most `u32::MAX` bytes long so spans fit in
/// [`SourceSpan`]; `SourceMap::add_file` enforces the same limit for loaded
/// files.
#[must_use]
pub fn lex(file: FileId, text: &str) -> LexResult {
    let mut lexer = Lexer::new(file, text);
    lexer.run();
    LexResult {
        tokens: lexer.tokens,
        diagnostics: lexer.diagnostics,
        comments: lexer.comments,
    }
}

struct Lexer<'a> {
    file: FileId,
    text: &'a str,
    pos: usize,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
    comments: Vec<SourceSpan>,
}

impl<'a> Lexer<'a> {
    fn new(file: FileId, text: &'a str) -> Self {
        Self {
            file,
            text,
            pos: 0,
            tokens: Vec::new(),
            diagnostics: Vec::new(),
            comments: Vec::new(),
        }
    }

    fn run(&mut self) {
        let len = self.text.len();
        assert!(
            u32::try_from(len).is_ok(),
            "source text exceeds the 32-bit span limit"
        );

        loop {
            self.skip_trivia();
            let Some(ch) = self.peek() else {
                break;
            };

            let start = self.pos;
            match ch {
                '"' => self.lex_string_literal(start),
                '\'' => self.lex_char_literal(start),
                _ if is_ident_start(ch) => self.lex_identifier_or_keyword(start),
                _ if ch.is_ascii_digit() => self.lex_number(start),
                _ => self.lex_operator_or_punctuation(start),
            }
        }

        let end = self.len_u32();
        self.tokens
            .push(Token::new(TokenKind::Eof, self.span(end, end)));
    }

    fn skip_trivia(&mut self) {
        loop {
            let Some(ch) = self.peek() else {
                return;
            };

            if ch.is_whitespace() {
                self.advance();
                continue;
            }

            if self.starts_with("//") {
                // Consume up to, but not including, the newline; the next
                // trivia iteration consumes the newline as whitespace.
                let start = self.pos;
                while let Some(current) = self.peek() {
                    if current == '\n' {
                        break;
                    }
                    self.advance();
                }
                let end = self.pos;
                self.comments.push(self.span_u32(start, end));
                continue;
            }

            if self.starts_with("/*") {
                let start = self.pos;
                self.advance();
                self.advance();
                if let Some(end) = self.find_block_comment_end(start) {
                    self.pos = end;
                    self.comments.push(self.span_u32(start, end));
                } else {
                    self.pos = self.text.len();
                    self.comments.push(self.span_u32(start, self.text.len()));
                    self.diagnostic(
                        "TGL-E0002",
                        "unterminated block comment",
                        self.span_u32(start, self.text.len()),
                    );
                }
                continue;
            }

            return;
        }
    }

    fn find_block_comment_end(&self, start: usize) -> Option<usize> {
        let rest = &self.text[start + 2..];
        let offset = rest.find("*/")?;
        Some(start + 2 + offset + 2)
    }

    fn lex_identifier_or_keyword(&mut self, start: usize) {
        while let Some(ch) = self.peek() {
            if is_ident_continue(ch) {
                self.advance();
            } else {
                break;
            }
        }

        let text = &self.text[start..self.pos];
        let kind = keyword_kind(text).unwrap_or(TokenKind::Identifier);
        self.push_token(kind, start, self.pos);
    }

    fn lex_number(&mut self, start: usize) {
        let mut is_float = false;
        let mut malformed = false;
        let mut underline_error = false;

        if self.starts_with("0x") || self.starts_with("0X") {
            self.advance();
            self.advance();
            let digits_start = self.pos;
            let mut saw_digit = false;
            let mut previous_underscore = false;
            while let Some(ch) = self.peek() {
                let valid = ch.is_ascii_hexdigit() || ch == '_';
                if !valid {
                    break;
                }
                if ch == '_' {
                    underline_error |= previous_underscore || !saw_digit;
                    previous_underscore = true;
                } else {
                    saw_digit = true;
                    previous_underscore = false;
                }
                self.advance();
            }
            underline_error |= previous_underscore;
            if !saw_digit {
                malformed = true;
            }
            let end = self.pos;
            if malformed || underline_error {
                self.numeric_error(start, end, "malformed hexadecimal literal");
                if self.pos == digits_start {
                    // Consume the `0x` prefix so the parser localizes the
                    // problem to this literal instead of seeing `0` + `x`.
                }
                return;
            }
            self.push_token(TokenKind::IntegerLiteral, start, end);
            return;
        }

        if self.starts_with("0b") || self.starts_with("0B") {
            self.advance();
            self.advance();
            let mut saw_digit = false;
            let mut previous_underscore = false;
            while let Some(ch) = self.peek() {
                let valid = ch.is_ascii_digit() || ch == '_';
                if !valid {
                    break;
                }
                if ch == '_' {
                    underline_error |= previous_underscore || !saw_digit;
                    previous_underscore = true;
                } else if ch == '0' || ch == '1' {
                    saw_digit = true;
                    previous_underscore = false;
                } else {
                    // A decimal digit such as 2 is not a binary digit. Consume
                    // it and report the whole numeric literal as malformed.
                    malformed = true;
                    self.advance();
                    continue;
                }
                self.advance();
            }
            underline_error |= previous_underscore;
            if !saw_digit {
                malformed = true;
            }
            let end = self.pos;
            if malformed || underline_error {
                self.numeric_error(start, end, "malformed binary literal");
                return;
            }
            self.push_token(TokenKind::IntegerLiteral, start, end);
            return;
        }

        self.consume_decimal_digits(&mut underline_error);

        if self.peek() == Some('.') && self.peek_second().is_some_and(|ch| ch.is_ascii_digit()) {
            is_float = true;
            self.advance();
            self.consume_decimal_digits(&mut underline_error);
        }

        if matches!(self.peek(), Some('e' | 'E')) {
            let before_exponent = self.pos;
            self.advance();
            if matches!(self.peek(), Some('+' | '-')) {
                self.advance();
            }
            let exponent_start = self.pos;
            self.consume_decimal_digits(&mut underline_error);
            if self.pos == exponent_start || underline_error {
                malformed = true;
            }
            if self.pos == exponent_start {
                // Do not consume a dangling `e` as part of the numeric token;
                // it is far more useful to leave it as the next identifier.
                self.pos = before_exponent;
            }
            is_float = true;
        }

        let end = self.pos;
        if malformed || underline_error {
            self.numeric_error(start, end, "malformed numeric literal");
            return;
        }

        let kind = if is_float {
            TokenKind::FloatLiteral
        } else {
            TokenKind::IntegerLiteral
        };
        self.push_token(kind, start, end);
    }

    fn consume_decimal_digits(&mut self, underline_error: &mut bool) {
        let mut previous_underscore = false;
        let mut saw_digit = false;
        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() {
                saw_digit = true;
                previous_underscore = false;
                self.advance();
            } else if ch == '_' {
                *underline_error |= previous_underscore || !saw_digit;
                previous_underscore = true;
                self.advance();
            } else {
                break;
            }
        }
        *underline_error |= previous_underscore;
    }

    fn numeric_error(&mut self, start: usize, end: usize, message: &str) {
        self.diagnostic("TGL-E0006", message, self.span_u32(start, end));
    }

    fn lex_string_literal(&mut self, start: usize) {
        self.advance(); // opening quote
        let mut terminated = false;

        while let Some(ch) = self.peek() {
            match ch {
                '"' => {
                    self.advance();
                    terminated = true;
                    break;
                }
                '\n' | '\r' => {
                    break;
                }
                '\\' => {
                    self.advance();
                    self.lex_escape();
                }
                _ => {
                    self.advance();
                }
            }
        }

        let end = self.pos;
        if !terminated {
            self.diagnostic(
                "TGL-E0003",
                "unterminated string literal",
                self.span_u32(start, end),
            );
        }
        self.push_token(TokenKind::StringLiteral, start, end);
    }

    fn lex_char_literal(&mut self, start: usize) {
        self.advance(); // opening quote
        let mut terminated = false;
        let mut char_count = 0usize;

        while let Some(ch) = self.peek() {
            match ch {
                '\'' => {
                    self.advance();
                    terminated = true;
                    break;
                }
                '\n' | '\r' => {
                    break;
                }
                '\\' => {
                    self.advance();
                    self.lex_escape();
                    char_count += 1;
                }
                _ => {
                    self.advance();
                    char_count += 1;
                }
            }
        }

        let end = self.pos;
        if !terminated {
            self.diagnostic(
                "TGL-E0004",
                "unterminated character literal",
                self.span_u32(start, end),
            );
        } else if char_count != 1 {
            self.diagnostic(
                "TGL-E0007",
                "character literal must contain exactly one character",
                self.span_u32(start, end),
            );
        }
        self.push_token(TokenKind::CharLiteral, start, end);
    }

    fn lex_escape(&mut self) {
        let escape_start = self.pos.saturating_sub(1);
        let Some(ch) = self.peek() else {
            return;
        };

        match ch {
            'b' | 'f' | 'n' | 'r' | 't' | '\\' | '\'' | '"' | '0' => {
                self.advance();
            }
            'u' => {
                self.advance();
                let mut valid = true;
                let mut value: u32 = 0;
                for _ in 0..4 {
                    match self.peek() {
                        Some(hex) if hex.is_ascii_hexdigit() => {
                            value = value * 16 + hex.to_digit(16).unwrap_or(0);
                            self.advance();
                        }
                        _ => {
                            valid = false;
                            break;
                        }
                    }
                }
                if !valid || char::from_u32(value).is_none() {
                    let end = self.pos;
                    self.diagnostic(
                        "TGL-E0005",
                        "invalid unicode escape sequence; expected \\uXXXX",
                        self.span_u32(escape_start, end),
                    );
                }
            }
            _ => {
                self.advance();
                let end = self.pos;
                self.diagnostic(
                    "TGL-E0005",
                    format!("invalid escape sequence '\\{ch}'"),
                    self.span_u32(escape_start, end),
                );
            }
        }
    }

    fn lex_operator_or_punctuation(&mut self, start: usize) {
        let ch = self.peek().unwrap_or('\0');
        let two_char = self.peek_second().map(|second| (ch, second));

        let kind = match two_char {
            Some(('=', '=')) => Some(TokenKind::EqEq),
            Some(('!', '=')) => Some(TokenKind::NotEq),
            Some(('<', '=')) => Some(TokenKind::LessEq),
            Some(('>', '=')) => Some(TokenKind::GreaterEq),
            Some(('&', '&')) => Some(TokenKind::AmpAmp),
            Some(('|', '|')) => Some(TokenKind::PipePipe),
            Some(('+', '+')) => Some(TokenKind::PlusPlus),
            Some(('-', '-')) => Some(TokenKind::MinusMinus),
            Some(('+', '=')) => Some(TokenKind::PlusAssign),
            Some(('-', '=')) => Some(TokenKind::MinusAssign),
            Some(('*', '=')) => Some(TokenKind::StarAssign),
            Some(('/', '=')) => Some(TokenKind::SlashAssign),
            Some(('%', '=')) => Some(TokenKind::PercentAssign),
            Some(('&', '=')) => Some(TokenKind::AmpAssign),
            Some(('|', '=')) => Some(TokenKind::PipeAssign),
            Some(('^', '=')) => Some(TokenKind::CaretAssign),
            Some(('-', '>')) => Some(TokenKind::Arrow),
            _ => None,
        };

        if let Some(kind) = kind {
            self.advance();
            self.advance();
            let end = self.pos;
            self.push_token(kind, start, end);
            return;
        }

        let single = match ch {
            '(' => Some(TokenKind::LParen),
            ')' => Some(TokenKind::RParen),
            '{' => Some(TokenKind::LBrace),
            '}' => Some(TokenKind::RBrace),
            '[' => Some(TokenKind::LBracket),
            ']' => Some(TokenKind::RBracket),
            ';' => Some(TokenKind::Semicolon),
            ',' => Some(TokenKind::Comma),
            '.' => Some(TokenKind::Dot),
            ':' => Some(TokenKind::Colon),
            '?' => Some(TokenKind::Question),
            '@' => Some(TokenKind::At),
            '=' => Some(TokenKind::Assign),
            '<' => Some(TokenKind::Less),
            '>' => Some(TokenKind::Greater),
            '+' => Some(TokenKind::Plus),
            '-' => Some(TokenKind::Minus),
            '*' => Some(TokenKind::Star),
            '/' => Some(TokenKind::Slash),
            '%' => Some(TokenKind::Percent),
            '!' => Some(TokenKind::Bang),
            '&' => Some(TokenKind::Amp),
            '|' => Some(TokenKind::Pipe),
            '^' => Some(TokenKind::Caret),
            '~' => Some(TokenKind::Tilde),
            _ => None,
        };

        if let Some(kind) = single {
            self.advance();
            let end = self.pos;
            self.push_token(kind, start, end);
            return;
        }

        self.advance();
        let end = self.pos;
        self.diagnostic(
            "TGL-E0001",
            format!("unexpected character '{ch}'"),
            self.span_u32(start, end),
        );
    }

    fn diagnostic(&mut self, code: &str, message: impl Into<String>, span: SourceSpan) {
        let code = DiagnosticCode::parse(code).expect("static diagnostic codes are valid");
        self.diagnostics
            .push(Diagnostic::new(code, Severity::Error, message).with_primary_span(span));
    }

    fn push_token(&mut self, kind: TokenKind, start: usize, end: usize) {
        self.tokens
            .push(Token::new(kind, self.span_u32(start, end)));
    }

    fn span_u32(&self, start: usize, end: usize) -> SourceSpan {
        let start = u32::try_from(start).expect("lexer positions fit in u32");
        let end = u32::try_from(end).expect("lexer positions fit in u32");
        let start = start.min(end);
        SourceSpan::new(self.file, start, end).expect("lexer spans are ordered")
    }

    fn span(&self, start: u32, end: u32) -> SourceSpan {
        SourceSpan::new(self.file, start, end).expect("lexer spans are ordered")
    }

    fn len_u32(&self) -> u32 {
        u32::try_from(self.text.len()).expect("source text exceeds the 32-bit span limit")
    }

    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    fn peek_second(&self) -> Option<char> {
        let mut chars = self.text[self.pos..].chars();
        chars.next()?;
        chars.next()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.text[self.pos..].starts_with(prefix)
    }
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn keyword_kind(text: &str) -> Option<TokenKind> {
    Some(match text {
        "package" => TokenKind::Package,
        "import" => TokenKind::Import,
        "class" => TokenKind::Class,
        "interface" => TokenKind::Interface,
        "struct" => TokenKind::Struct,
        "enum" => TokenKind::Enum,
        "extends" => TokenKind::Extends,
        "implements" => TokenKind::Implements,
        "public" => TokenKind::Public,
        "private" => TokenKind::Private,
        "protected" => TokenKind::Protected,
        "static" => TokenKind::Static,
        "final" => TokenKind::Final,
        "abstract" => TokenKind::Abstract,
        "void" => TokenKind::Void,
        "boolean" => TokenKind::Boolean,
        "byte" => TokenKind::Byte,
        "short" => TokenKind::Short,
        "int" => TokenKind::Int,
        "long" => TokenKind::Long,
        "u8" => TokenKind::U8,
        "u16" => TokenKind::U16,
        "u32" => TokenKind::U32,
        "u64" => TokenKind::U64,
        "isize" => TokenKind::Isize,
        "usize" => TokenKind::Usize,
        "float" => TokenKind::Float,
        "double" => TokenKind::Double,
        "char" => TokenKind::Char,
        "var" => TokenKind::Var,
        "return" => TokenKind::Return,
        "if" => TokenKind::If,
        "else" => TokenKind::Else,
        "while" => TokenKind::While,
        "for" => TokenKind::For,
        "do" => TokenKind::Do,
        "break" => TokenKind::Break,
        "continue" => TokenKind::Continue,
        "true" => TokenKind::True,
        "false" => TokenKind::False,
        "null" => TokenKind::Null,
        "new" => TokenKind::New,
        "this" => TokenKind::This,
        "super" => TokenKind::Super,
        "move" => TokenKind::Move,
        "as" => TokenKind::As,
        "borrow" => TokenKind::Borrow,
        "mut" => TokenKind::Mut,
        "shared" => TokenKind::Shared,
        "weak" => TokenKind::Weak,
        "stack" => TokenKind::Stack,
        "heap" => TokenKind::Heap,
        "inline" => TokenKind::Inline,
        "unsafe" => TokenKind::Unsafe,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tegal_source::SourceMap;

    fn kinds(text: &str) -> Vec<TokenKind> {
        let file = FileId::new(0);
        lex(file, text)
            .into_tokens()
            .into_iter()
            .map(Token::kind)
            .collect()
    }

    fn kinds_without_eof(text: &str) -> Vec<TokenKind> {
        let mut kinds = kinds(text);
        assert_eq!(kinds.pop(), Some(TokenKind::Eof));
        kinds
    }

    fn token_texts(text: &str) -> Vec<String> {
        let mut map = SourceMap::new();
        let file = map.add_file("test.tgl", text).unwrap();
        let result = lex(file, text);
        let source = map.file(file).unwrap();
        result
            .tokens()
            .iter()
            .map(|token| {
                if token.kind() == TokenKind::Eof {
                    "<eof>".to_owned()
                } else {
                    source.span_text(token.span()).unwrap().to_owned()
                }
            })
            .collect()
    }

    #[test]
    fn empty_source_produces_only_eof() {
        let tokens = kinds("");
        assert_eq!(tokens, vec![TokenKind::Eof]);
    }

    #[test]
    fn whitespace_is_skipped_and_eof_is_empty() {
        let file = FileId::new(3);
        let result = lex(file, " \t\r\n ");

        assert_eq!(result.tokens().len(), 1);
        let eof = result.tokens()[0];
        assert_eq!(eof.kind(), TokenKind::Eof);
        assert_eq!(eof.span().file(), file);
        assert_eq!(eof.span().start(), 5);
        assert_eq!(eof.span().end(), 5);
        assert!(eof.span().is_empty());
        assert!(result.diagnostics().is_empty());
    }

    #[test]
    fn keywords_and_identifiers_are_distinguished() {
        let input = "package import class interface struct enum extends implements public private \
                     protected static final abstract void boolean byte short int long u8 u16 u32 u64 \
                     isize usize float double char var return if else while for do break continue \
                     true false null new this super move as borrow mut shared weak stack heap inline \
                     unsafe";
        let tokens = kinds_without_eof(input);
        assert_eq!(tokens.len(), 54);
        assert_eq!(tokens[0], TokenKind::Package);
        assert_eq!(tokens[5], TokenKind::Enum);
        assert_eq!(tokens[45], TokenKind::As);
        assert_eq!(tokens[53], TokenKind::Unsafe);

        assert_eq!(
            kinds_without_eof("package_name identifier2 _x"),
            vec![
                TokenKind::Identifier,
                TokenKind::Identifier,
                TokenKind::Identifier
            ]
        );
    }

    #[test]
    fn hello_world_snippets_lex_into_expected_tokens() {
        let input = "\"Hello, Tegal!\"";
        assert_eq!(kinds_without_eof(input), vec![TokenKind::StringLiteral]);
    }

    #[test]
    fn comments_are_skipped() {
        let input = "class // line\n A /* block */ {} /**/";
        assert_eq!(
            kinds_without_eof(input),
            vec![
                TokenKind::Class,
                TokenKind::Identifier,
                TokenKind::LBrace,
                TokenKind::RBrace
            ]
        );
    }

    #[test]
    fn unterminated_block_comment_is_reported() {
        let file = FileId::new(0);
        let result = lex(file, "class /* never ends");

        assert_eq!(result.tokens().len(), 2);
        assert_eq!(result.diagnostics().len(), 1);
        let diagnostic = &result.diagnostics()[0];
        assert_eq!(diagnostic.code().as_str(), "TGL-E0002");
        let span = diagnostic.primary_span().unwrap();
        assert_eq!(span.start(), 6);
        assert_eq!(span.end(), 19);
    }

    #[test]
    fn line_comment_at_eof_is_valid() {
        assert_eq!(
            kinds_without_eof("int x; // done"),
            vec![TokenKind::Int, TokenKind::Identifier, TokenKind::Semicolon]
        );
    }

    #[test]
    fn punctuation_and_operators_use_longest_match() {
        let input = "( ) { } [ ] ; , . : ? @ = == != < <= > >= + - * / % ++ -- ! && || & | ^ ~ \
                     += -= *= /= %= &= |= ^= ->";
        assert_eq!(
            kinds_without_eof(input),
            vec![
                TokenKind::LParen,
                TokenKind::RParen,
                TokenKind::LBrace,
                TokenKind::RBrace,
                TokenKind::LBracket,
                TokenKind::RBracket,
                TokenKind::Semicolon,
                TokenKind::Comma,
                TokenKind::Dot,
                TokenKind::Colon,
                TokenKind::Question,
                TokenKind::At,
                TokenKind::Assign,
                TokenKind::EqEq,
                TokenKind::NotEq,
                TokenKind::Less,
                TokenKind::LessEq,
                TokenKind::Greater,
                TokenKind::GreaterEq,
                TokenKind::Plus,
                TokenKind::Minus,
                TokenKind::Star,
                TokenKind::Slash,
                TokenKind::Percent,
                TokenKind::PlusPlus,
                TokenKind::MinusMinus,
                TokenKind::Bang,
                TokenKind::AmpAmp,
                TokenKind::PipePipe,
                TokenKind::Amp,
                TokenKind::Pipe,
                TokenKind::Caret,
                TokenKind::Tilde,
                TokenKind::PlusAssign,
                TokenKind::MinusAssign,
                TokenKind::StarAssign,
                TokenKind::SlashAssign,
                TokenKind::PercentAssign,
                TokenKind::AmpAssign,
                TokenKind::PipeAssign,
                TokenKind::CaretAssign,
                TokenKind::Arrow,
            ]
        );
    }

    #[test]
    fn numeric_literals_are_classified() {
        assert_eq!(
            kinds_without_eof("0 42 1_000 0xFF 0b1010 3.14 2e10 1_0.5e-2"),
            vec![
                TokenKind::IntegerLiteral,
                TokenKind::IntegerLiteral,
                TokenKind::IntegerLiteral,
                TokenKind::IntegerLiteral,
                TokenKind::IntegerLiteral,
                TokenKind::FloatLiteral,
                TokenKind::FloatLiteral,
                TokenKind::FloatLiteral,
            ]
        );
    }

    #[test]
    fn malformed_numeric_literals_are_reported_and_skipped() {
        let cases = [
            ("0x", "TGL-E0006"),
            ("0b", "TGL-E0006"),
            ("0b2", "TGL-E0006"),
            ("12_", "TGL-E0006"),
            ("1__2", "TGL-E0006"),
            ("1e+", "TGL-E0006"),
        ];

        for (input, code) in cases {
            let result = lex(FileId::new(0), input);
            assert_eq!(
                result
                    .diagnostics()
                    .iter()
                    .map(|diagnostic| diagnostic.code().as_str())
                    .collect::<Vec<_>>(),
                vec![code],
                "input {input:?}"
            );
        }
    }

    #[test]
    fn malformed_number_recovery_keeps_following_tokens() {
        let result = lex(FileId::new(0), "0x; int x;");
        assert_eq!(result.diagnostics().len(), 1);
        assert_eq!(
            result
                .tokens()
                .iter()
                .map(|token| token.kind())
                .collect::<Vec<_>>(),
            vec![
                TokenKind::Semicolon,
                TokenKind::Int,
                TokenKind::Identifier,
                TokenKind::Semicolon,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn string_escapes_are_validated() {
        let valid = lex(FileId::new(0), r#""a\n\t\\\"\u0041""#);
        assert!(valid.diagnostics().is_empty());

        let invalid = lex(FileId::new(0), r#""a\q\u12""#);
        assert_eq!(
            invalid
                .diagnostics()
                .iter()
                .map(|diagnostic| diagnostic.code().as_str())
                .collect::<Vec<_>>(),
            vec!["TGL-E0005", "TGL-E0005"]
        );
    }

    #[test]
    fn unterminated_string_reports_span_to_line_end_or_eof() {
        let file = FileId::new(0);
        let result = lex(file, "\"abc\nint x;");

        assert_eq!(result.diagnostics().len(), 1);
        let diagnostic = &result.diagnostics()[0];
        assert_eq!(diagnostic.code().as_str(), "TGL-E0003");
        assert_eq!(diagnostic.primary_span().unwrap().start(), 0);
        assert_eq!(diagnostic.primary_span().unwrap().end(), 4);
        assert_eq!(
            result
                .tokens()
                .iter()
                .map(|token| token.kind())
                .collect::<Vec<_>>(),
            vec![
                TokenKind::StringLiteral,
                TokenKind::Int,
                TokenKind::Identifier,
                TokenKind::Semicolon,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn character_literals_are_validated() {
        let valid = lex(FileId::new(0), "'a' '\\n' '\\u0041'");
        assert!(valid.diagnostics().is_empty());

        let empty = lex(FileId::new(0), "''");
        assert_eq!(empty.diagnostics()[0].code().as_str(), "TGL-E0007");

        let multiple = lex(FileId::new(0), "'ab'");
        assert_eq!(multiple.diagnostics()[0].code().as_str(), "TGL-E0007");

        let unterminated = lex(FileId::new(0), "'a");
        assert_eq!(unterminated.diagnostics()[0].code().as_str(), "TGL-E0004");
    }

    #[test]
    fn unexpected_characters_are_reported_and_skipped() {
        let result = lex(FileId::new(0), "int x = 1; ?");
        assert!(result.diagnostics().is_empty());

        let result = lex(FileId::new(0), "int x = 1; β;");
        assert_eq!(result.diagnostics().len(), 1);
        let diagnostic = &result.diagnostics()[0];
        assert_eq!(diagnostic.code().as_str(), "TGL-E0001");
        assert!(diagnostic.message().contains('β'));

        let tokens: Vec<_> = result.tokens().iter().map(|token| token.kind()).collect();
        assert_eq!(tokens.last(), Some(&TokenKind::Eof));
        assert!(tokens.contains(&TokenKind::Semicolon));
    }

    #[test]
    fn spans_cover_exact_source_text_and_utf8_widths() {
        // Non-ASCII identifiers are rejected in the initial subset, so test a
        // UTF-8 string literal with the surrounding span offsets instead.
        let source = "var s = \"β\";";
        assert_eq!(
            token_texts(source),
            vec![
                "var".to_owned(),
                "s".to_owned(),
                "=".to_owned(),
                "\"β\"".to_owned(),
                ";".to_owned(),
                "<eof>".to_owned()
            ]
        );

        let result = lex(FileId::new(0), source);
        let string_token = result
            .tokens()
            .iter()
            .find(|token| token.kind() == TokenKind::StringLiteral)
            .unwrap();
        assert_eq!(string_token.span().start(), 8);
        assert_eq!(string_token.span().end(), 12);
    }

    #[test]
    fn unicode_inside_strings_and_comments_is_allowed() {
        let source = "class Main { // β\n String s = \"αβ\"; }";
        let result = lex(FileId::new(0), source);
        assert!(result.diagnostics().is_empty());
        assert!(
            result
                .tokens()
                .iter()
                .any(|token| token.kind() == TokenKind::StringLiteral)
        );
    }

    #[test]
    fn diagnostic_spans_use_the_given_file_id() {
        let file = FileId::new(9);
        let result = lex(file, "/* missing");
        let span = result.diagnostics()[0].primary_span().unwrap();
        assert_eq!(span.file(), file);
        assert_eq!(span.start(), 0);
        assert_eq!(span.end(), 10);
    }

    #[test]
    fn comment_spans_cover_line_and_block_comments() {
        let source = "// first\nclass A { /* second */ }\n/** third */";
        let result = lex(FileId::new(0), source);
        assert!(result.diagnostics().is_empty());
        let comments: Vec<_> = result
            .comments()
            .iter()
            .map(|span| &source[span.start() as usize..span.end() as usize])
            .collect();
        assert_eq!(comments, ["// first", "/* second */", "/** third */"]);
    }

    #[test]
    fn unterminated_block_comment_records_its_span() {
        let source = "class A {} /* missing";
        let result = lex(FileId::new(0), source);
        assert_eq!(result.comments().len(), 1);
        let span = result.comments()[0];
        assert_eq!(span.start(), 11);
        assert_eq!(span.end(), source.len() as u32);
        assert_eq!(result.diagnostics().len(), 1);
        assert_eq!(result.diagnostics()[0].code().as_str(), "TGL-E0002");
    }
}
