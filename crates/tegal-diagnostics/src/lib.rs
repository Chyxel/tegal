//! Stable diagnostics for the Tegal compiler.
//!
//! Diagnostics carry a validated stable code, a severity, a message, an
//! optional primary span, related locations, notes, and machine-readable
//! suggestion edits. Human-readable rendering is derived from a
//! [`SourceMap`] so the diagnostic model itself stays location-agnostic.

use std::fmt;
use std::fmt::Write as _;
use tegal_source::{SourceMap, SourceSpan};

/// The severity of a diagnostic.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Severity {
    /// A program error that prevents compilation.
    Error,
    /// A warning that does not prevent compilation.
    Warning,
    /// Supplementary information attached to another diagnostic.
    Note,
    /// A suggested improvement or fix attached to another diagnostic.
    Help,
}

impl Severity {
    /// Returns the lowercase machine-friendly label for this severity.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
            Self::Help => "help",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.label())
    }
}

/// A validated stable diagnostic code such as `TGL-E1004`.
///
/// Codes use the shape `TGL-<severity letter><four digits>`. The severity
/// letter is one of `E` (error), `W` (warning), `N` (note), or `H` (help).
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct DiagnosticCode(String);

impl DiagnosticCode {
    /// Parses and validates a diagnostic code.
    pub fn parse(code: impl Into<String>) -> Result<Self, InvalidDiagnosticCode> {
        let code = code.into();
        if is_valid_diagnostic_code(&code) {
            Ok(Self(code))
        } else {
            Err(InvalidDiagnosticCode { code })
        }
    }

    /// Returns the code as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// An invalid diagnostic code supplied to [`DiagnosticCode::parse`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InvalidDiagnosticCode {
    code: String,
}

impl InvalidDiagnosticCode {
    /// Returns the rejected code.
    #[must_use]
    pub fn code(&self) -> &str {
        &self.code
    }
}

impl fmt::Display for InvalidDiagnosticCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid diagnostic code '{}'; expected TGL-<E|W|N|H><four digits>",
            self.code
        )
    }
}

impl std::error::Error for InvalidDiagnosticCode {}

fn is_valid_diagnostic_code(code: &str) -> bool {
    let bytes = code.as_bytes();
    bytes.len() == 9
        && code.starts_with("TGL-")
        && matches!(bytes[4], b'E' | b'W' | b'N' | b'H')
        && bytes[5..].iter().all(|byte| byte.is_ascii_digit())
}

/// A secondary source location attached to a diagnostic.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelatedDiagnostic {
    message: String,
    span: SourceSpan,
}

impl RelatedDiagnostic {
    /// Creates related diagnostic information.
    #[must_use]
    pub fn new(message: impl Into<String>, span: SourceSpan) -> Self {
        Self {
            message: message.into(),
            span,
        }
    }

    /// Returns the related message.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Returns the related source span.
    #[must_use]
    pub const fn span(&self) -> SourceSpan {
        self.span
    }
}

/// A replacement of a source span with new text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextEdit {
    span: SourceSpan,
    replacement: String,
}

impl TextEdit {
    /// Creates a text replacement.
    #[must_use]
    pub fn new(span: SourceSpan, replacement: impl Into<String>) -> Self {
        Self {
            span,
            replacement: replacement.into(),
        }
    }

    /// Returns the span to replace.
    #[must_use]
    pub const fn span(&self) -> SourceSpan {
        self.span
    }

    /// Returns the replacement text.
    #[must_use]
    pub fn replacement(&self) -> &str {
        &self.replacement
    }
}

/// A suggested fix containing one or more text edits.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Suggestion {
    message: String,
    edits: Vec<TextEdit>,
}

impl Suggestion {
    /// Creates an empty suggestion with a human-readable message.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            edits: Vec::new(),
        }
    }

    /// Adds a text edit to this suggestion.
    #[must_use]
    pub fn with_edit(mut self, edit: TextEdit) -> Self {
        self.edits.push(edit);
        self
    }

    /// Returns the suggestion message.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Returns the edits that implement the suggestion.
    #[must_use]
    pub fn edits(&self) -> &[TextEdit] {
        &self.edits
    }
}

/// A compiler diagnostic.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    code: DiagnosticCode,
    severity: Severity,
    message: String,
    primary_span: Option<SourceSpan>,
    related: Vec<RelatedDiagnostic>,
    notes: Vec<String>,
    suggestions: Vec<Suggestion>,
}

impl Diagnostic {
    /// Creates a diagnostic with no source span, related entries, notes, or
    /// suggestions.
    #[must_use]
    pub fn new(code: DiagnosticCode, severity: Severity, message: impl Into<String>) -> Self {
        Self {
            code,
            severity,
            message: message.into(),
            primary_span: None,
            related: Vec::new(),
            notes: Vec::new(),
            suggestions: Vec::new(),
        }
    }

    /// Attaches the primary source span.
    #[must_use]
    pub fn with_primary_span(mut self, span: SourceSpan) -> Self {
        self.primary_span = Some(span);
        self
    }

    /// Attaches a related source location.
    #[must_use]
    pub fn with_related(mut self, related: RelatedDiagnostic) -> Self {
        self.related.push(related);
        self
    }

    /// Attaches an explanatory note.
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// Attaches a suggested fix.
    #[must_use]
    pub fn with_suggestion(mut self, suggestion: Suggestion) -> Self {
        self.suggestions.push(suggestion);
        self
    }

    /// Returns the stable diagnostic code.
    #[must_use]
    pub const fn code(&self) -> &DiagnosticCode {
        &self.code
    }

    /// Returns the diagnostic severity.
    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.severity
    }

    /// Returns the diagnostic message.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Returns the primary source span when one is attached.
    #[must_use]
    pub const fn primary_span(&self) -> Option<SourceSpan> {
        self.primary_span
    }

    /// Returns the related source locations.
    #[must_use]
    pub fn related(&self) -> &[RelatedDiagnostic] {
        &self.related
    }

    /// Returns the explanatory notes.
    #[must_use]
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Returns the suggested fixes.
    #[must_use]
    pub fn suggestions(&self) -> &[Suggestion] {
        &self.suggestions
    }

    /// Renders the diagnostic in a deterministic human-readable format.
    ///
    /// Source locations are resolved through `sources`. The current baseline
    /// format is:
    ///
    /// ```text
    /// error[TGL-E1004]: message
    ///   --> path:line:column
    ///   note: explanation
    /// ```
    #[must_use]
    pub fn render_human(&self, sources: &SourceMap) -> String {
        let mut output = format!("{}[{}]: {}", self.severity.label(), self.code, self.message);

        if let Some(span) = self.primary_span {
            output.push_str("\n  --> ");
            output.push_str(&render_location(sources, span));
        }

        for related in &self.related {
            output.push_str("\n  --> ");
            output.push_str(&render_location(sources, related.span()));
            output.push_str(": ");
            output.push_str(related.message());
        }

        for note in &self.notes {
            output.push_str("\n  note: ");
            output.push_str(note);
        }

        for suggestion in &self.suggestions {
            output.push_str("\n  help: ");
            output.push_str(suggestion.message());
        }

        output
    }

    /// Renders the diagnostic as a compact JSON object.
    ///
    /// The object always contains `code`, `severity`, `message`, `related`,
    /// `notes`, and `suggestions`, in that order. When the primary span belongs
    /// to a known source file, `file` is included; when both span endpoints lie
    /// on UTF-8 character boundaries, `range` is included as well. `range.start`
    /// and `range.end` use one-based line and Unicode scalar column positions;
    /// `end` is exclusive. Related entries, notes, and suggestions use the same
    /// stable ordering as the human rendering.
    ///
    /// Use [`render_json_report`] to wrap one or more diagnostics in a versioned
    /// JSON report with the field order expected by tooling.
    #[must_use]
    pub fn render_json(&self, sources: &SourceMap) -> String {
        let mut output = String::from("{\"code\":");
        push_json_string(&mut output, self.code.as_str());
        output.push_str(",\"severity\":");
        push_json_string(&mut output, self.severity.label());
        output.push_str(",\"message\":");
        push_json_string(&mut output, &self.message);
        if let Some(span) = self.primary_span {
            push_json_location(&mut output, sources, span, true);
        }
        output.push_str(",\"related\":[");
        for (index, related) in self.related.iter().enumerate() {
            if index > 0 {
                output.push(',');
            }
            output.push_str("{\"message\":");
            push_json_string(&mut output, related.message());
            push_json_location(&mut output, sources, related.span(), true);
            output.push('}');
        }
        output.push_str("],\"notes\":[");
        for (index, note) in self.notes.iter().enumerate() {
            if index > 0 {
                output.push(',');
            }
            push_json_string(&mut output, note);
        }
        output.push_str("],\"suggestions\":[");
        for (index, suggestion) in self.suggestions.iter().enumerate() {
            if index > 0 {
                output.push(',');
            }
            output.push_str("{\"message\":");
            push_json_string(&mut output, suggestion.message());
            output.push_str(",\"edits\":[");
            for (edit_index, edit) in suggestion.edits().iter().enumerate() {
                if edit_index > 0 {
                    output.push(',');
                }
                output.push('{');
                if push_json_location(&mut output, sources, edit.span(), false) {
                    output.push(',');
                }
                output.push_str("\"replacement\":");
                push_json_string(&mut output, edit.replacement());
                output.push('}');
            }
            output.push_str("]}");
        }
        output.push_str("]}");
        output
    }
}

/// Renders diagnostics as a compact, versioned JSON report.
///
/// The report is a single object with the stable shape
/// `{"schemaVersion":1,"diagnostics":[...]}`. Each diagnostic is rendered by
/// [`Diagnostic::render_json`]. The output is deterministic for the same
/// diagnostics and source map: no map or filesystem ordering is involved.
#[must_use]
pub fn render_json_report(diagnostics: &[Diagnostic], sources: &SourceMap) -> String {
    let mut output = String::from("{\"schemaVersion\":1,\"diagnostics\":[");
    for (index, diagnostic) in diagnostics.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        output.push_str(&diagnostic.render_json(sources));
    }
    output.push_str("]}");
    output
}

fn push_json_location(
    output: &mut String,
    sources: &SourceMap,
    span: SourceSpan,
    leading_comma: bool,
) -> bool {
    let Some(file) = sources.file(span.file()) else {
        return false;
    };
    if leading_comma {
        output.push(',');
    }
    output.push_str("\"file\":");
    push_json_string(output, &file.path().display().to_string());
    let (Some(start), Some(end)) = (file.line_col(span.start()), file.line_col(span.end())) else {
        return true;
    };
    output.push_str(",\"range\":{\"start\":{\"line\":");
    write!(output, "{}", start.line()).expect("writing to a String cannot fail");
    output.push_str(",\"column\":");
    write!(output, "{}", start.column()).expect("writing to a String cannot fail");
    output.push_str("},\"end\":{\"line\":");
    write!(output, "{}", end.line()).expect("writing to a String cannot fail");
    output.push_str(",\"column\":");
    write!(output, "{}", end.column()).expect("writing to a String cannot fail");
    output.push_str("}}");
    true
}

fn push_json_string(output: &mut String, value: &str) {
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{08}' => output.push_str("\\b"),
            '\u{0C}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            control if control < ' ' => {
                write!(output, "\\u{:04x}", u32::from(control))
                    .expect("writing to a String cannot fail");
            }
            other => output.push(other),
        }
    }
    output.push('"');
}

fn render_location(sources: &SourceMap, span: SourceSpan) -> String {
    let Some(file) = sources.file(span.file()) else {
        return format!(
            "file#{}:{}..{}",
            span.file().raw(),
            span.start(),
            span.end()
        );
    };

    match file.line_col(span.start()) {
        Some(position) => format!(
            "{}:{}:{}",
            file.path().display(),
            position.line(),
            position.column()
        ),
        None => format!("{}:{}..{}", file.path().display(), span.start(), span.end()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tegal_source::FileId;

    #[test]
    fn valid_diagnostic_codes_parse() {
        for code in ["TGL-E1004", "TGL-W0001", "TGL-N0000", "TGL-H9999"] {
            let parsed = DiagnosticCode::parse(code).unwrap();
            assert_eq!(parsed.as_str(), code);
            assert_eq!(parsed.to_string(), code);
        }
    }

    #[test]
    fn invalid_diagnostic_codes_are_rejected() {
        for code in [
            "E1004",
            "TGL-X1004",
            "TGL-E123",
            "TGL-E12345",
            "TGL-E12A4",
            "tgl-e1004",
        ] {
            let error = DiagnosticCode::parse(code).unwrap_err();
            assert_eq!(error.code(), code);
            assert!(error.to_string().contains("expected TGL-"));
        }
    }

    #[test]
    fn diagnostic_builders_record_their_parts() {
        let code = DiagnosticCode::parse("TGL-E1004").unwrap();
        let span = SourceSpan::new(FileId::new(0), 2, 5).unwrap();
        let related_span = SourceSpan::new(FileId::new(0), 0, 1).unwrap();
        let suggestion = Suggestion::new("use a shared borrow").with_edit(TextEdit::new(
            SourceSpan::new(FileId::new(0), 2, 2).unwrap(),
            "borrow ",
        ));
        let diagnostic = Diagnostic::new(code.clone(), Severity::Error, "borrow conflict")
            .with_primary_span(span)
            .with_related(RelatedDiagnostic::new("previous borrow here", related_span))
            .with_note("see ownership rules")
            .with_suggestion(suggestion.clone());

        assert_eq!(diagnostic.code(), &code);
        assert_eq!(diagnostic.severity(), Severity::Error);
        assert_eq!(diagnostic.message(), "borrow conflict");
        assert_eq!(diagnostic.primary_span(), Some(span));
        assert_eq!(diagnostic.related().len(), 1);
        assert_eq!(diagnostic.related()[0].message(), "previous borrow here");
        assert_eq!(diagnostic.related()[0].span(), related_span);
        assert_eq!(diagnostic.notes(), ["see ownership rules"]);
        assert_eq!(diagnostic.suggestions(), std::slice::from_ref(&suggestion));
        assert_eq!(suggestion.edits().len(), 1);
        assert_eq!(
            suggestion.edits()[0].span(),
            SourceSpan::new(FileId::new(0), 2, 2).unwrap()
        );
        assert_eq!(suggestion.edits()[0].replacement(), "borrow ");
    }

    #[test]
    fn severity_has_stable_labels() {
        assert_eq!(Severity::Error.label(), "error");
        assert_eq!(Severity::Warning.to_string(), "warning");
        assert_eq!(Severity::Note.label(), "note");
        assert_eq!(Severity::Help.to_string(), "help");
    }

    #[test]
    fn human_rendering_resolves_source_locations() {
        let mut sources = SourceMap::new();
        let file = sources
            .add_file("src/main/tegal/com/example/User.tgl", "class User {}\n")
            .unwrap();
        let code = DiagnosticCode::parse("TGL-E1004").unwrap();
        let diagnostic = Diagnostic::new(
            code,
            Severity::Error,
            "mutable borrow conflicts with an active shared borrow",
        )
        .with_primary_span(SourceSpan::new(file, 6, 10).unwrap())
        .with_related(RelatedDiagnostic::new(
            "previous borrow occurs here",
            SourceSpan::new(file, 0, 5).unwrap(),
        ))
        .with_note("see ownership rules")
        .with_suggestion(Suggestion::new("use a shared borrow"));

        assert_eq!(
            diagnostic.render_human(&sources),
            concat!(
                "error[TGL-E1004]: mutable borrow conflicts with an active shared borrow\n",
                "  --> src/main/tegal/com/example/User.tgl:1:7\n",
                "  --> src/main/tegal/com/example/User.tgl:1:1: previous borrow occurs here\n",
                "  note: see ownership rules\n",
                "  help: use a shared borrow"
            )
        );
    }

    #[test]
    fn human_rendering_handles_missing_or_unknown_locations() {
        let sources = SourceMap::new();
        let code = DiagnosticCode::parse("TGL-W0001").unwrap();

        let without_span = Diagnostic::new(code.clone(), Severity::Warning, "no span");
        assert_eq!(
            without_span.render_human(&sources),
            "warning[TGL-W0001]: no span"
        );

        let unknown_span = Diagnostic::new(code, Severity::Warning, "unknown file")
            .with_primary_span(SourceSpan::new(FileId::new(99), 3, 7).unwrap());
        assert_eq!(
            unknown_span.render_human(&sources),
            "warning[TGL-W0001]: unknown file\n  --> file#99:3..7"
        );
    }

    #[test]
    fn human_rendering_falls_back_for_invalid_offsets() {
        let mut sources = SourceMap::new();
        let file = sources.add_file("bad.tgl", "abc").unwrap();
        let code = DiagnosticCode::parse("TGL-E0001").unwrap();
        let diagnostic = Diagnostic::new(code, Severity::Error, "offset past file")
            .with_primary_span(SourceSpan::new(file, 9, 12).unwrap());

        assert_eq!(
            diagnostic.render_human(&sources),
            "error[TGL-E0001]: offset past file\n  --> bad.tgl:9..12"
        );
    }

    #[test]
    fn json_rendering_emits_the_stable_diagnostic_shape() {
        let mut sources = SourceMap::new();
        let file = sources.add_file("src/User.tgl", "class User {}\n").unwrap();
        let code = DiagnosticCode::parse("TGL-E1004").unwrap();
        let diagnostic = Diagnostic::new(
            code,
            Severity::Error,
            "mutable borrow conflicts with an active shared borrow",
        )
        .with_primary_span(SourceSpan::new(file, 0, 5).unwrap())
        .with_related(RelatedDiagnostic::new(
            "previous borrow occurs here",
            SourceSpan::new(file, 6, 10).unwrap(),
        ))
        .with_note("see ownership rules")
        .with_suggestion(
            Suggestion::new("use a shared borrow").with_edit(TextEdit::new(
                SourceSpan::new(file, 2, 2).unwrap(),
                "borrow ",
            )),
        );

        assert_eq!(
            diagnostic.render_json(&sources),
            concat!(
                "{\"code\":\"TGL-E1004\",\"severity\":\"error\",",
                "\"message\":\"mutable borrow conflicts with an active shared borrow\",",
                "\"file\":\"src/User.tgl\",",
                "\"range\":{\"start\":{\"line\":1,\"column\":1},\"end\":{\"line\":1,\"column\":6}},",
                "\"related\":[{\"message\":\"previous borrow occurs here\",",
                "\"file\":\"src/User.tgl\",",
                "\"range\":{\"start\":{\"line\":1,\"column\":7},\"end\":{\"line\":1,\"column\":11}}}],",
                "\"notes\":[\"see ownership rules\"],",
                "\"suggestions\":[{\"message\":\"use a shared borrow\",\"edits\":[{",
                "\"file\":\"src/User.tgl\",",
                "\"range\":{\"start\":{\"line\":1,\"column\":3},\"end\":{\"line\":1,\"column\":3}},",
                "\"replacement\":\"borrow \"}]}]}"
            )
        );
    }

    #[test]
    fn json_rendering_escapes_strings_and_handles_missing_locations() {
        let mut sources = SourceMap::new();
        let code = DiagnosticCode::parse("TGL-W0001").unwrap();
        let escaped = Diagnostic::new(
            code.clone(),
            Severity::Warning,
            "quote \" slash \\ newline\n tab\t control\u{0001}",
        );

        assert_eq!(
            escaped.render_json(&sources),
            concat!(
                "{\"code\":\"TGL-W0001\",\"severity\":\"warning\",",
                "\"message\":\"quote \\\" slash \\\\ newline\\n tab\\t control\\u0001\",",
                "\"related\":[],\"notes\":[],\"suggestions\":[]}"
            )
        );

        let unknown_file = Diagnostic::new(code, Severity::Warning, "unknown file")
            .with_primary_span(SourceSpan::new(FileId::new(99), 3, 7).unwrap());
        assert_eq!(
            unknown_file.render_json(&sources),
            concat!(
                "{\"code\":\"TGL-W0001\",\"severity\":\"warning\",",
                "\"message\":\"unknown file\",\"related\":[],\"notes\":[],\"suggestions\":[]}"
            )
        );

        let file = sources.add_file("bad.tgl", "abc").unwrap();
        let invalid_offsets = Diagnostic::new(
            DiagnosticCode::parse("TGL-E0001").unwrap(),
            Severity::Error,
            "offset past file",
        )
        .with_primary_span(SourceSpan::new(file, 9, 12).unwrap());
        assert_eq!(
            invalid_offsets.render_json(&sources),
            concat!(
                "{\"code\":\"TGL-E0001\",\"severity\":\"error\",",
                "\"message\":\"offset past file\",\"file\":\"bad.tgl\",",
                "\"related\":[],\"notes\":[],\"suggestions\":[]}"
            )
        );
    }

    #[test]
    fn json_report_wraps_empty_and_non_empty_diagnostics() {
        let sources = SourceMap::new();
        assert_eq!(
            render_json_report(&[], &sources),
            "{\"schemaVersion\":1,\"diagnostics\":[]}"
        );

        let code = DiagnosticCode::parse("TGL-E0001").unwrap();
        let diagnostics = [Diagnostic::new(code, Severity::Error, "problem")];
        assert_eq!(
            render_json_report(&diagnostics, &sources),
            concat!(
                "{\"schemaVersion\":1,\"diagnostics\":[{",
                "\"code\":\"TGL-E0001\",\"severity\":\"error\",",
                "\"message\":\"problem\",\"related\":[],\"notes\":[],\"suggestions\":[]}]}"
            )
        );
    }
}
