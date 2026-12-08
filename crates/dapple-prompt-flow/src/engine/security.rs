use nu_protocol::ast::{
    self, Argument, Block, Expr, Expression, MatchPattern, Operator, Pattern, PipelineRedirection,
    RedirectionTarget,
};
use nu_protocol::engine::{Call, Command, CommandType, EngineState, Stack, StateWorkingSet};
use nu_protocol::{
    BlockId, Category, DeclId, ENV_VARIABLE_ID, ParseError, PipelineData, ShellError, Signature,
    Span, SyntaxShape,
};
use std::collections::HashSet;

use super::NuError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SecurityError {
    #[error("Command '{0}' is not allowed by security policy")]
    DisallowedCommand(String),
    /// Carries the offending command name and its line, because the bare form of
    /// this message is close to useless: guide task scripts run to thousands of
    /// lines, and the usual cause is a typo or a continuation line starting with
    /// an operator (`and` / `or`), which is invisible when you are told only
    /// that *something* somewhere is an external call.
    #[error("External commands are not permitted: `{name}` on line {line}")]
    ExternalCommandNotAllowed { name: String, line: usize },
    #[error("Redirecting output to a file is not permitted")]
    FileRedirectionNotAllowed,
    #[error("Environment mutation is not permitted")]
    EnvMutationNotAllowed,
    #[error("Plugin commands are not permitted")]
    PluginNotAllowed,
}

/// Commands no task script may call, in any [`SecurityMode`].
///
/// When upgrading nushell, check its new commands against these two groups.
pub(super) const BLOCKED_COMMANDS: &[&str] = &[
    // Start, replace or signal a process. Nushell runs every external call through
    // `run-external`, including calls to commands declared with `extern`.
    "run-external",
    "exec",
    "start",
    "kill",
    "config env",
    "config nu",
    "generate completions",
    "extern",
    "export extern",
    // Load code from a file, which the policy has not checked.
    "run",
    "source",
    "source-env",
    "use",
    "export use",
    "overlay use",
    "module",
    "export module",
    "nu-check",
];

/// Commands a task script may call under the default policy.
///
/// The nushell commands here only work on values. Those that reach files, the network, the
/// system, other processes or state shared between scripts are left out; a script does such
/// work through a Dapple command.
pub(super) const STANDARD_COMMANDS: &[&str] = &[
    // Language.
    "alias",
    "break",
    "collect",
    "const",
    "continue",
    "debug",
    "def",
    "describe",
    "do",
    "echo",
    "error make",
    "for",
    "if",
    "ignore",
    "inspect",
    "let",
    "loop",
    "match",
    "metadata",
    "mut",
    "return",
    "tee",
    "try",
    "while",
    // Lists, records and tables.
    "all",
    "any",
    "append",
    "chunk-by",
    "chunks",
    "columns",
    "combinations",
    "compact",
    "default",
    "difference",
    "drop",
    "drop column",
    "drop nth",
    "each",
    "enumerate",
    "every",
    "find",
    "first",
    "flatten",
    "generate",
    "get",
    "group-by",
    "headers",
    "histogram",
    "insert",
    "interleave",
    "intersect",
    "is-empty",
    "is-not-empty",
    "items",
    "join",
    "last",
    "length",
    "lines",
    "merge",
    "merge deep",
    "move",
    "par-each",
    "permutations",
    "prepend",
    "record",
    "record apply",
    "record each",
    "record walk",
    "record where",
    "reduce",
    "reject",
    "rename",
    "reverse",
    "select",
    "shuffle",
    "skip",
    "skip until",
    "skip while",
    "slice",
    "sort",
    "sort-by",
    "split list",
    "take",
    "take until",
    "take while",
    "transpose",
    "union",
    "uniq",
    "uniq-by",
    "update",
    "upsert",
    "values",
    "where",
    "window",
    "wrap",
    "zip",
    // Text.
    "char",
    "detect columns",
    "detect type",
    "fill",
    "format",
    "format date",
    "format duration",
    "format filesize",
    "parse",
    "split",
    "split chars",
    "split column",
    "split row",
    "split words",
    "str",
    "str capitalize",
    "str contains",
    "str distance",
    "str downcase",
    "str ends-with",
    "str escape-regex",
    "str expand",
    "str index-of",
    "str join",
    "str length",
    "str lowercase",
    "str replace",
    "str reverse",
    "str starts-with",
    "str stats",
    "str substring",
    "str trim",
    "str upcase",
    "str uppercase",
    "url build-query",
    "url decode",
    "url encode",
    "url join",
    "url parse",
    "url split-query",
    // Numbers, dates and random values.
    "date",
    "date from-human",
    "date humanize",
    "date list-timezone",
    "date now",
    "date to-timezone",
    "math",
    "math abs",
    "math avg",
    "math cbrt",
    "math ceil",
    "math floor",
    "math log",
    "math max",
    "math median",
    "math min",
    "math mode",
    "math product",
    "math round",
    "math sqrt",
    "math stddev",
    "math sum",
    "math variance",
    "random",
    "random binary",
    "random bool",
    "random chars",
    "random float",
    "random int",
    "random uuid",
    "seq",
    "seq char",
    "seq date",
    // Conversions.
    "into",
    "into binary",
    "into bool",
    "into cell-path",
    "into datetime",
    "into duration",
    "into filesize",
    "into float",
    "into int",
    "into record",
    "into string",
    "into value",
    "split cell-path",
    // Data formats.
    "from",
    "from csv",
    "from json",
    "from md",
    "from nuon",
    "from ssv",
    "from toml",
    "from tsv",
    "from xml",
    "from yaml",
    "from yml",
    "to",
    "to csv",
    "to json",
    "to md",
    "to nuon",
    "to text",
    "to toml",
    "to tsv",
    "to xml",
    "to yaml",
    "to yml",
    // Bytes, encodings and hashes.
    "bytes",
    "bytes add",
    "bytes at",
    "bytes build",
    "bytes collect",
    "bytes ends-with",
    "bytes index-of",
    "bytes length",
    "bytes remove",
    "bytes replace",
    "bytes reverse",
    "bytes split",
    "bytes starts-with",
    "decode",
    "decode base32",
    "decode base32hex",
    "decode base64",
    "decode hex",
    "encode",
    "encode base32",
    "encode base32hex",
    "encode base64",
    "encode hex",
    "hash",
    "hash md5",
    "hash sha256",
    "hash sha512",
    // Path names. The `path` commands that look at the file system are left out.
    "path",
    "path basename",
    "path dirname",
    "path join",
    "path parse",
    "path relative-to",
    "path split",
    // Dapple prompt commands
    "prompt",
    "prompt send",
    // Value-slot binding commands (envelope-delivery handle resolution)
    "binding",
    "binding open",
    // Dapple guide commands
    "guide",
    "guide search",
    // Dapple asset commands
    "asset",
    "asset text",
    "asset status",
    // Dapple image commands: `imagine` (generate pieces) + `composite`
    // (low-level, caller-positioned assembly) + `imager compose`
    // (strategy-driven, content-aware assembly). No generative edit/inpaint.
    "imagine",
    "composite",
    "imager",
    "imager compose",
    // Dapple video command: `animate` generates net-new clips (the video
    // analog of `imagine`). No generative edit path; assembly is `av *`.
    "animate",
    // Dapple A/V commands: `av compose` arranges generated audio/video pieces
    // into an editable OTIO timeline document (no model re-encodes the media).
    "av",
    "av compose",
    "av mix",
    "av render",
    "av snapshot",
    // Dapple audio-analysis commands: `audio analyze` turns multitrack WAV
    // stems into an annotated song map via the conduit-oximedia media service.
    "audio",
    "audio analyze",
    // Dapple SVG mechanics: `svg shapes` extracts basic shape geometry
    // (pure local parse) so guide tasks can compile composition documents.
    "svg",
    "svg shapes",
    // Dapple media-gateway commands: Twitch VOD → learning-highlight clips via
    // the opt-in conduit-media-gateway service (DAPPLE_MEDIA_GATEWAY_URL).
    "twitch",
    "twitch pull",
    "vod",
    "vod analyze",
    "vod transcribe",
    "vod detect",
    "vod context",
    "vod cut",
    "vod assemble",
    "vod job",
    // Dapple SEC EDGAR commands: filings sectioned by Item, XBRL facts, and
    // fund identity/holdings (opt-in at call time via DAPPLE_EDGAR_USER_AGENT).
    "edgar",
    "edgar filings",
    "edgar facts",
    "edgar source",
    "edgar exhibits",
    "edgar holders",
    "edgar insiders",
    "edgar segments",
    "edgar manager",
    "edgar security",
    "edgar fund",
    "edgar nport",
    "edgar ncen",
    "edgar nmfp",
    "edgar nmfp-universe",
    "edgar fund-sections",
    "edgar resolve",
    "edgar company-cik",
    "edgar search",
    "edgar adv",
    "edgar advised",
    "edgar portfolio",
    "edgar bdc",
    "edgar book",
    // Dapple document commands: markdown → PDF document asset (deterministic
    // conduit render; the report-deliverable path).
    "document",
    "document render",
    // Dapple fluent commands (deterministic Fluent-file emission)
    "fluent",
    "fluent emit-guide",
    // Shared report furniture: markdown emission and number display. Pure
    // string building, no I/O of any kind.
    "md",
    "md table",
    "md admonish",
    "md src",
    "md fact",
    "md attribute",
    "md provenance",
    "fmt",
    "fmt scale",
    "fmt usd",
    "fmt round",
    // Long-text sampling (pure local string work, no I/O).
    "text",
    "text window",
    // Dapple dataset, text and speech commands.
    "dataset",
    "dataset open",
    "dataset schema",
    "json-schema",
    "madlib",
    "summarize",
    "synth",
];

/// Takes the place of a command the policy forbids, and always fails.
#[derive(Clone)]
struct BlockedCommand {
    name: String,
    command_type: CommandType,
}

impl Command for BlockedCommand {
    fn name(&self) -> &str {
        &self.name
    }

    fn signature(&self) -> Signature {
        let signature =
            Signature::build(self.name.as_str()).category(Category::Custom("dapple".into()));
        match self.command_type {
            // With no parameters, the parser has no file name to open.
            CommandType::Keyword => signature,
            _ => signature
                .rest("args", SyntaxShape::Any, "Ignored.")
                .allows_unknown_args(),
        }
    }

    fn command_type(&self) -> CommandType {
        self.command_type
    }

    fn description(&self) -> &str {
        "Not available in task scripts."
    }

    fn run(
        &self,
        _engine_state: &EngineState,
        _stack: &mut Stack,
        call: &Call,
        _input: PipelineData,
    ) -> Result<PipelineData, ShellError> {
        Err(ShellError::CommandNotFound { span: call.head })
    }
}

/// Register a stand-in for `run` before nushell's own.
///
/// The parser resolves `run` to the first keyword registered under that name, hidden or
/// not, and opens the file it names. [`SecurityPolicy::restrict_engine`] comes too late.
pub(super) fn reserve_run_keyword(engine_state: &mut EngineState) {
    let mut working_set = StateWorkingSet::new(engine_state);
    working_set.add_decl(Box::new(BlockedCommand {
        name: "run".to_string(),
        command_type: CommandType::Keyword,
    }));
    let delta = working_set.render();
    engine_state
        .merge_delta(delta)
        .expect("adding a command to a new engine state succeeds");
}

#[derive(Debug, Clone)]
pub enum SecurityMode {
    /// Allow all internal Nushell commands. External commands are still blocked.
    Permissive,
    /// Only allow commands in the specified allowlist.
    Allowlist(HashSet<String>),
}

#[derive(Debug, Clone)]
pub struct SecurityPolicy {
    mode: SecurityMode,
    max_metadata_size: usize,
}

impl Default for SecurityPolicy {
    fn default() -> Self {
        Self::new_with_defaults()
    }
}

impl SecurityPolicy {
    /// Create a new policy with allowlist mode
    pub fn new_with_allowlist(allowed_commands: HashSet<String>, max_metadata_size: usize) -> Self {
        Self {
            mode: SecurityMode::Allowlist(allowed_commands),
            max_metadata_size,
        }
    }

    /// Create a policy that allows every internal command except [`BLOCKED_COMMANDS`],
    /// including those that read and write files. Not for scripts from guides.
    pub fn new_permissive() -> Self {
        Self {
            mode: SecurityMode::Permissive,
            max_metadata_size: 512 * 1024, // 512KB default
        }
    }

    /// Create the default policy, which is the standard allowlist.
    pub fn new_with_defaults() -> Self {
        Self::new_with_standard_allowlist()
    }

    /// Create a policy that allows only [`STANDARD_COMMANDS`].
    pub fn new_with_standard_allowlist() -> Self {
        Self::new_with_allowlist(
            STANDARD_COMMANDS.iter().map(|c| c.to_string()).collect(),
            512 * 1024, // 512KB default
        )
    }

    pub fn max_metadata_size(&self) -> usize {
        self.max_metadata_size
    }

    /// Whether a script may call the nushell or Dapple command `name`. Commands a script
    /// defines itself are always allowed, because their bodies are checked.
    pub fn is_command_allowed(&self, name: &str) -> bool {
        if BLOCKED_COMMANDS.contains(&name) {
            return false;
        }
        match &self.mode {
            SecurityMode::Permissive => true,
            SecurityMode::Allowlist(allowed) => allowed.contains(name),
        }
    }

    /// Make every command the policy forbids unreachable in `engine_state`.
    ///
    /// This holds when a script runs, whatever [`Self::validate_ast`] made of it. Each
    /// forbidden command is replaced, because a name computed at run time resolves to the
    /// latest registration. The name is then hidden, so that the parser doesn't recognize
    /// it and, for `source` and similar, doesn't open the file.
    pub(super) fn restrict_engine(&self, engine_state: &mut EngineState) {
        let mut working_set = StateWorkingSet::new(engine_state);
        for (name, _) in engine_state.get_decls_sorted(true) {
            let text = String::from_utf8_lossy(&name);
            if !self.is_command_allowed(&text) {
                working_set.add_decl(Box::new(BlockedCommand {
                    name: text.into_owned(),
                    command_type: CommandType::Builtin,
                }));
                working_set.hide_decl(&name);
            }
        }
        let delta = working_set.render();
        engine_state
            .merge_delta(delta)
            .expect("adding commands to a new engine state succeeds");
    }

    /// Explain a script that did not parse.
    ///
    /// Where the parser expects a command that [`Self::restrict_engine`] hid, it only reports
    /// an unknown state, so name the command instead.
    pub(super) fn parse_failure(&self, working_set: &StateWorkingSet) -> Option<NuError> {
        for error in &working_set.parse_errors {
            if let ParseError::UnknownState(_, span) = error {
                let source = String::from_utf8_lossy(working_set.get_span_contents(*span));
                if let Some(name) = self.forbidden_command(&source, working_set) {
                    return Some(SecurityError::DisallowedCommand(name).into());
                }
            }
        }
        let errors: Vec<String> = working_set
            .parse_errors
            .iter()
            .map(|e| e.to_string())
            .collect();
        (!errors.is_empty()).then(|| NuError::Parse(errors.join("; ")))
    }

    /// The longest name of a forbidden nushell command that `source` starts with.
    fn forbidden_command(&self, source: &str, working_set: &StateWorkingSet) -> Option<String> {
        let engine_state = working_set.permanent_state;
        (0..engine_state.num_decls())
            .map(|id| engine_state.get_decl(DeclId::new(id)).name())
            .filter(|name| {
                source
                    .strip_prefix(name)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
            })
            .filter(|name| !self.is_command_allowed(name))
            .max_by_key(|name| name.len())
            .map(str::to_string)
    }

    /// Walk a parsed script's AST and reject anything the policy forbids.
    ///
    /// `working_set` is required because a closure / subexpression / block is
    /// stored in the AST as a `BlockId`, not inline — without it those bodies
    /// cannot be reached at all. That is not a theoretical gap: essentially all
    /// guide logic lives inside closures (`where {|e| … }`, `each {|r| … }`), so
    /// while this walked only top-level pipeline elements the
    /// [`SecurityError::ExternalCommandNotAllowed`] arm below was effectively
    /// dead code, and an external call nested one closure deep passed validation
    /// and blew up at RUNTIME instead — on whatever stage happened to execute it.
    pub fn validate_ast(
        &self,
        block: &Block,
        working_set: &StateWorkingSet,
    ) -> Result<(), SecurityError> {
        let mut visited = HashSet::new();
        self.validate_block(block, working_set, &mut visited)
    }

    fn validate_block(
        &self,
        block: &Block,
        working_set: &StateWorkingSet,
        visited: &mut HashSet<BlockId>,
    ) -> Result<(), SecurityError> {
        for pipeline in &block.pipelines {
            for element in &pipeline.elements {
                self.validate_expression(&element.expr, working_set, visited)?;
                match &element.redirection {
                    None => {}
                    Some(PipelineRedirection::Single { source: _, target }) => {
                        self.validate_redirection(target, working_set, visited)?;
                    }
                    Some(PipelineRedirection::Separate { out, err }) => {
                        self.validate_redirection(out, working_set, visited)?;
                        self.validate_redirection(err, working_set, visited)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn validate_redirection(
        &self,
        target: &RedirectionTarget,
        working_set: &StateWorkingSet,
        visited: &mut HashSet<BlockId>,
    ) -> Result<(), SecurityError> {
        match target {
            RedirectionTarget::File { expr, .. } => {
                // `o> file` writes a file without calling a command.
                if !self.is_command_allowed("save") {
                    return Err(SecurityError::FileRedirectionNotAllowed);
                }
                self.validate_expression(expr, working_set, visited)
            }
            RedirectionTarget::Pipe { .. } => Ok(()),
        }
    }

    fn validate_call(
        &self,
        call: &ast::Call,
        working_set: &StateWorkingSet,
        visited: &mut HashSet<BlockId>,
    ) -> Result<(), SecurityError> {
        // `%$name` and `%('name')` are compiled to a `run-internal` call. Until then the call
        // holds a placeholder command, which says nothing about what it runs.
        if call.parser_info.contains_key("percent_forced_builtin")
            && !self.is_command_allowed("run-internal")
        {
            return Err(SecurityError::DisallowedCommand("run-internal".into()));
        }
        let decl = working_set.get_decl(call.decl_id);
        match decl.command_type() {
            CommandType::Builtin | CommandType::Keyword => {
                if !self.is_command_allowed(decl.name()) {
                    return Err(SecurityError::DisallowedCommand(decl.name().to_string()));
                }
            }
            CommandType::Custom => {
                if let Some(block_id) = decl.block_id() {
                    self.validate_block_id(block_id, working_set, visited)?;
                }
            }
            CommandType::Alias => {
                if let Some(alias) = decl.as_alias() {
                    self.validate_expression(&alias.wrapped_call, working_set, visited)?;
                }
            }
            CommandType::External => {
                return Err(external_call_error(
                    decl.name().to_string(),
                    call.head,
                    working_set,
                ));
            }
            CommandType::Plugin => return Err(SecurityError::PluginNotAllowed),
        }
        for arg in &call.arguments {
            match arg {
                Argument::Positional(e) | Argument::Unknown(e) | Argument::Spread(e) => {
                    self.validate_expression(e, working_set, visited)?;
                }
                Argument::Named((_, _, value)) => {
                    if let Some(e) = value {
                        self.validate_expression(e, working_set, visited)?;
                    }
                }
            }
        }
        for e in call.parser_info.values() {
            self.validate_expression(e, working_set, visited)?;
        }
        Ok(())
    }

    fn validate_match_pattern(
        &self,
        pattern: &MatchPattern,
        working_set: &StateWorkingSet,
        visited: &mut HashSet<BlockId>,
    ) -> Result<(), SecurityError> {
        if let Some(guard) = &pattern.guard {
            self.validate_expression(guard, working_set, visited)?;
        }
        match &pattern.pattern {
            Pattern::Record(fields) => {
                for (_, p) in fields {
                    self.validate_match_pattern(p, working_set, visited)?;
                }
                Ok(())
            }
            Pattern::List(patterns) | Pattern::Or(patterns) => {
                for p in patterns {
                    self.validate_match_pattern(p, working_set, visited)?;
                }
                Ok(())
            }
            Pattern::Expression(e) => self.validate_expression(e, working_set, visited),
            Pattern::Value(_)
            | Pattern::Variable(_)
            | Pattern::Rest(_)
            | Pattern::IgnoreRest
            | Pattern::IgnoreValue
            | Pattern::Garbage => Ok(()),
        }
    }

    /// Resolve a referenced block and walk it, guarding against revisiting one.
    ///
    /// The `visited` set is not just belt-and-braces: a captured closure can be
    /// referenced from more than one place in a script, so without it a walk can
    /// recurse without end on a self-referential capture.
    fn validate_block_id(
        &self,
        block_id: BlockId,
        working_set: &StateWorkingSet,
        visited: &mut HashSet<BlockId>,
    ) -> Result<(), SecurityError> {
        if !visited.insert(block_id) {
            return Ok(());
        }
        let block = working_set.get_block(block_id);
        self.validate_block(block, working_set, visited)
    }

    fn validate_expression(
        &self,
        expr: &Expression,
        working_set: &StateWorkingSet,
        visited: &mut HashSet<BlockId>,
    ) -> Result<(), SecurityError> {
        match &expr.expr {
            Expr::Call(call) => self.validate_call(call, working_set, visited),
            Expr::ExternalCall(head, _) => {
                let bytes = working_set.get_span_contents(head.span);
                let name = String::from_utf8_lossy(bytes).trim().to_string();
                // The parser takes a hidden command for an external one, unless the script
                // asked for an external with `^`.
                let source = working_set.get_span_contents(expr.span);
                if let Some(name) =
                    self.forbidden_command(&String::from_utf8_lossy(source), working_set)
                {
                    return Err(SecurityError::DisallowedCommand(name));
                }
                Err(external_call_error(name, head.span, working_set))
            }
            // Every block-bearing variant is resolved through the working set and
            // walked. These four used to return Ok without descending, which is
            // what let a bare `and` at the start of a line inside a closure body
            // (parsed as an external call to a command named `and`) reach
            // production.
            Expr::Subexpression(block_id) => {
                self.validate_block_id(*block_id, working_set, visited)
            }
            Expr::Block(block_id) => self.validate_block_id(*block_id, working_set, visited),
            Expr::Closure(block_id) => self.validate_block_id(*block_id, working_set, visited),
            // `Expr::Collect` is the single most important arm here, because it
            // wraps EVERY real guide task. When a script mentions `$in` — and the
            // house pattern opens with `let b = ($in.bindings? | default {})` —
            // nushell rewrites the whole script body into one `Collect`
            // expression that binds the pipeline input. Without this arm the
            // entire script hides behind it and the walk inspects nothing at all,
            // which is precisely how a bare `and` reached production and how the
            // first cut of this very fix still passed every guide.
            Expr::Collect(_, inner) => self.validate_expression(inner, working_set, visited),
            Expr::FullCellPath(fcp) => self.validate_expression(&fcp.head, working_set, visited),
            Expr::BinaryOp(lhs, op, rhs) => {
                // `$env.NAME = value` changes the environment without calling a command. Dapple
                // commands read their settings from there.
                if matches!(op.expr, Expr::Operator(Operator::Assignment(_)))
                    && is_env(lhs)
                    && !self.is_command_allowed("load-env")
                {
                    return Err(SecurityError::EnvMutationNotAllowed);
                }
                self.validate_expression(lhs, working_set, visited)?;
                self.validate_expression(op, working_set, visited)?;
                self.validate_expression(rhs, working_set, visited)
            }
            Expr::UnaryNot(e) | Expr::UnaryMinus(e) => {
                self.validate_expression(e, working_set, visited)
            }
            Expr::List(items) => {
                for item in items {
                    self.validate_expression(item.expr(), working_set, visited)?;
                }
                Ok(())
            }
            Expr::Record(fields) => {
                for field in fields {
                    match field {
                        nu_protocol::ast::RecordItem::Pair(k, v) => {
                            self.validate_expression(k, working_set, visited)?;
                            self.validate_expression(v, working_set, visited)?;
                        }
                        nu_protocol::ast::RecordItem::Spread(_, e) => {
                            self.validate_expression(e, working_set, visited)?;
                        }
                    }
                }
                Ok(())
            }
            Expr::Table(table) => {
                for col in &table.columns {
                    self.validate_expression(col, working_set, visited)?;
                }
                for row in &table.rows {
                    for cell in row {
                        self.validate_expression(cell, working_set, visited)?;
                    }
                }
                Ok(())
            }
            Expr::RowCondition(block_id) => self.validate_block_id(*block_id, working_set, visited),
            Expr::StringInterpolation(parts) => {
                for p in parts {
                    self.validate_expression(p, working_set, visited)?;
                }
                Ok(())
            }
            Expr::GlobInterpolation(parts, _) => {
                for p in parts {
                    self.validate_expression(p, working_set, visited)?;
                }
                Ok(())
            }
            Expr::MatchBlock(cases) => {
                for (pattern, expr) in cases {
                    self.validate_match_pattern(pattern, working_set, visited)?;
                    self.validate_expression(expr, working_set, visited)?;
                }
                Ok(())
            }
            Expr::Keyword(keyword) => self.validate_expression(&keyword.expr, working_set, visited),
            Expr::AttributeBlock(block) => {
                for attribute in &block.attributes {
                    self.validate_expression(&attribute.expr, working_set, visited)?;
                }
                self.validate_expression(&block.item, working_set, visited)
            }
            Expr::Range(range) => {
                for e in [&range.from, &range.next, &range.to].into_iter().flatten() {
                    self.validate_expression(e, working_set, visited)?;
                }
                Ok(())
            }
            Expr::ValueWithUnit(value) => {
                self.validate_expression(&value.expr, working_set, visited)
            }
            // These hold no expression. List every variant instead of using `_`, so that a
            // new one in a nushell upgrade fails to compile until it is handled.
            Expr::Bool(_)
            | Expr::Int(_)
            | Expr::Float(_)
            | Expr::Binary(_)
            | Expr::Var(_)
            | Expr::VarDecl(_)
            | Expr::Operator(_)
            | Expr::DateTime(_)
            | Expr::Filepath(..)
            | Expr::Directory(..)
            | Expr::GlobPattern(..)
            | Expr::String(_)
            | Expr::RawString(_)
            | Expr::CellPath(_)
            | Expr::ImportPattern(_)
            | Expr::Overlay(_)
            | Expr::Signature(_)
            | Expr::Nothing
            | Expr::Garbage => Ok(()),
        }
    }
}

/// Whether `expr` is `$env` or a path into it.
fn is_env(expr: &Expression) -> bool {
    match &expr.expr {
        Expr::Var(id) => *id == ENV_VARIABLE_ID,
        Expr::FullCellPath(path) => is_env(&path.head),
        _ => false,
    }
}

/// Reports the command name and its line, so the author can find it in a long script.
fn external_call_error(name: String, head: Span, working_set: &StateWorkingSet) -> SecurityError {
    let line = working_set
        .get_span_contents(Span::new(0, head.start))
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1;
    SecurityError::ExternalCommandNotAllowed { name, line }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_policy_is_the_standard_allowlist() {
        let policy = SecurityPolicy::default();
        assert!(policy.is_command_allowed("echo"));
        assert!(!policy.is_command_allowed("open"));
        assert!(!policy.is_command_allowed("made-up-command"));
    }

    #[test]
    fn test_permissive_policy_allows_everything() {
        let policy = SecurityPolicy::new_permissive();
        assert!(policy.is_command_allowed("echo"));
        assert!(policy.is_command_allowed("str"));
        assert!(policy.is_command_allowed("str trim"));
        assert!(policy.is_command_allowed("random-command"));
    }

    #[test]
    fn test_standard_allowlist_policy() {
        let policy = SecurityPolicy::new_with_standard_allowlist();
        assert!(policy.is_command_allowed("echo"));
        assert!(policy.is_command_allowed("str"));
        assert!(policy.is_command_allowed("str trim"));
        // Commands not in the allowlist should be blocked
        assert!(!policy.is_command_allowed("random-command"));
        assert!(!policy.is_command_allowed("exec"));
    }

    #[test]
    fn test_custom_allowlist_policy() {
        let mut allowed = HashSet::new();
        allowed.insert("echo".to_string());
        let policy = SecurityPolicy::new_with_allowlist(allowed, 1024);
        assert!(policy.is_command_allowed("echo"));
        assert!(!policy.is_command_allowed("str"));
    }
}
