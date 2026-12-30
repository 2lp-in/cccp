//! DD-TDD Phase and Lifecycle Engine (GOST 2.0 / Kollontai 2.0)
//! Implements deterministic branch inference, phase progression state machine,
//! message formatting with phase suffixes, phase guards, resolution report validations,
//! and CLI handlers for `cccp start`, `cccp commit`, and `cccp close`.

use crate::cli::{CloseArgs, CommitArgs, StartArgs};
use crate::commit_exec::{execute_commit, CommitOptions};
use crate::cultural::Theme;
use std::fmt;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

/// The 7 active execution phases of the GOST DD-TDD cycle (Phases 3 to 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DdtddPhase {
    /// Fase 3: Doc / Spec (Zero produção)
    Ph3,
    /// Fase 4: Red Test (Teste comprovadamente falho)
    Ph4,
    /// Fase 5: Green Implement (Implementação mínima funcional)
    Ph5,
    /// Fase 6: Refactor (Limpeza, idiomático, zero warnings)
    Ph6,
    /// Fase 7: Mutation Test (Eliminação de mutantes no diff)
    Ph7,
    /// Fase 8: Quality Gate (Hygiene, linter, formatação determinística)
    Ph8,
    /// Fase 9: Finish & Close (Laudo de resolução e fechamento do ticket)
    Ph9,
}

impl fmt::Display for DdtddPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DdtddPhase::Ph3 => write!(f, "ph3"),
            DdtddPhase::Ph4 => write!(f, "ph4"),
            DdtddPhase::Ph5 => write!(f, "ph5"),
            DdtddPhase::Ph6 => write!(f, "ph6"),
            DdtddPhase::Ph7 => write!(f, "ph7"),
            DdtddPhase::Ph8 => write!(f, "ph8"),
            DdtddPhase::Ph9 => write!(f, "ph9"),
        }
    }
}

impl DdtddPhase {
    pub fn description(&self) -> &'static str {
        match self {
            DdtddPhase::Ph3 => "Fase 3: Doc/Spec (Contrato preliminar em docs/ - Zero produção)",
            DdtddPhase::Ph4 => {
                "Fase 4: Red Test (Adicionar teste automatizado comprovadamente falho)"
            }
            DdtddPhase::Ph5 => {
                "Fase 5: Green Implement (Implementação funcional fazendo testes passarem)"
            }
            DdtddPhase::Ph6 => "Fase 6: Refactor (Limpeza de código, idiomático, zero warnings)",
            DdtddPhase::Ph7 => "Fase 7: Mutation Test (Eliminação de mutantes no diff)",
            DdtddPhase::Ph8 => "Fase 8: Quality Gate (Formatador e linters rápidos -D warnings)",
            DdtddPhase::Ph9 => "Fase 9: Finish & Close (Laudo textual de resolução e fechamento)",
        }
    }
}

/// Parses the `-p / --phase` CLI argument into a valid commit phase (Ph3..Ph8).
pub fn parse_phase_arg(input: &str) -> Result<DdtddPhase, String> {
    let clean = input.trim().to_ascii_lowercase();
    match clean.as_str() {
        "3" | "ph3" => Ok(DdtddPhase::Ph3),
        "4" | "ph4" => Ok(DdtddPhase::Ph4),
        "5" | "ph5" => Ok(DdtddPhase::Ph5),
        "6" | "ph6" => Ok(DdtddPhase::Ph6),
        "7" | "ph7" => Ok(DdtddPhase::Ph7),
        "8" | "ph8" => Ok(DdtddPhase::Ph8),
        "1" | "ph1" | "2" | "ph2" => Err(
            "Fases 1 (Ticket) e 2 (Branch) não possuem commits. Inicie o ciclo com 'cccp ticket new' e 'cccp start <id>'.".to_string(),
        ),
        "9" | "ph9" => Err(
            "A Fase 9 (Finish & Close) exige laudo textual e deve ser executada obrigatoriamente através do comando 'cccp close \"<resumo>\"'.".to_string(),
        ),
        other => Err(format!(
            "Fase inválida '{}'. Fases de commit aceitas: 3 a 8.",
            other
        )),
    }
}

/// Identifies if a commit attempt is of kind `chore`, which is exempt from ticket and branch guards.
pub fn is_chore_commit(cz: &CommitArgs) -> bool {
    if let Some(t) = cz.commit_type.as_deref() {
        if ["chore", "ci", "build"].contains(&t) {
            return true;
        }
    }
    if let Some(summary) = &cz.summary {
        let s = summary.trim();
        if s.starts_with("chore:")
            || s.starts_with("chore(")
            || s.starts_with("ci:")
            || s.starts_with("ci(")
            || s.starts_with("build:")
            || s.starts_with("build(")
        {
            return true;
        }
    }
    if let Some(msg) = &cz.message {
        let m = msg.trim();
        if m.starts_with("chore:")
            || m.starts_with("chore(")
            || m.starts_with("ci:")
            || m.starts_with("ci(")
            || m.starts_with("build:")
            || m.starts_with("build(")
        {
            return true;
        }
    }
    false
}

/// Infers ticket ID, conventional commit kind, and title slug from branch name.
/// Expected branch pattern: `<kind>/<id>-<slug>`
pub fn infer_ticket_from_branch(branch: &str) -> Option<(u64, String, String)> {
    let trimmed = branch.trim();
    let parts: Vec<&str> = trimmed.splitn(2, '/').collect();
    if parts.len() != 2 {
        return None;
    }
    let kind = parts[0];
    let valid_kinds = [
        "feat", "fix", "docs", "refactor", "test", "chore", "perf", "ci", "build", "style",
    ];
    if !valid_kinds.contains(&kind) {
        return None;
    }
    let rest = parts[1];
    let hyphen_pos = rest.find('-')?;
    let id_str = &rest[..hyphen_pos];
    let slug = &rest[hyphen_pos + 1..];
    let id: u64 = id_str.parse().ok()?;
    if slug.is_empty() {
        return None;
    }
    Some((id, kind.to_string(), slug.to_string()))
}

/// Infers the next required DD-TDD phase based on kind and commit history.
/// For short cycles (docs, style), ph3 transitions directly to ph8.
pub fn infer_next_phase_for_kind(kind: &str, log_messages: &[&str]) -> DdtddPhase {
    let is_short = kind == "docs" || kind == "style";
    for msg in log_messages {
        let trimmed = msg.trim();
        if trimmed.contains("- ph8)") {
            return DdtddPhase::Ph9;
        }
        if trimmed.contains("- ph7)") {
            return DdtddPhase::Ph8;
        }
        if trimmed.contains("- ph6)") {
            return DdtddPhase::Ph7;
        }
        if trimmed.contains("- ph5)") {
            return DdtddPhase::Ph6;
        }
        if trimmed.contains("- ph4)") {
            return DdtddPhase::Ph5;
        }
        if trimmed.contains("- ph3)") {
            if is_short {
                return DdtddPhase::Ph8;
            }
            return DdtddPhase::Ph4;
        }
    }
    DdtddPhase::Ph3
}

/// Infers the next required DD-TDD phase based on the commit history of the branch.
pub fn infer_next_phase(log_messages: &[&str]) -> DdtddPhase {
    infer_next_phase_for_kind("feat", log_messages)
}

/// Formats a conventional commit message tagged with ticket ID and phase suffix.
pub fn format_phase_commit(
    kind: &str,
    scope: Option<&str>,
    summary: &str,
    ticket_id: u64,
    phase: DdtddPhase,
) -> String {
    let scope_part = match scope {
        Some(s) if !s.trim().is_empty() => format!("({})", s.trim()),
        _ => String::new(),
    };
    format!("{kind}{scope_part}: {summary} (ref #{ticket_id} - {phase})")
}

/// Formats a final closing commit message tagged with ticket ID and Phase 9 suffix.
pub fn format_close_commit(
    kind: &str,
    scope: Option<&str>,
    summary: &str,
    ticket_id: u64,
) -> String {
    let scope_part = match scope {
        Some(s) if !s.trim().is_empty() => format!("({})", s.trim()),
        _ => String::new(),
    };
    format!("{kind}{scope_part}: {summary} (closes #{ticket_id} - ph9)")
}

/// Enforces phase guards on staged files (e.g. no production/test code in Phase 3).
pub fn validate_phase_guards(phase: DdtddPhase, staged_files: &[&str]) -> Result<(), String> {
    if phase == DdtddPhase::Ph3 {
        let forbidden_prefixes = ["src/", "lib/", "tests/", "bin/", "R/"];
        for file in staged_files {
            for prefix in &forbidden_prefixes {
                if file.starts_with(prefix) {
                    return Err(format!(
                        "Trava da Fase 3 violada: arquivo '{}' não pode ser modificado na Fase 3 (Doc/Spec).",
                        file
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Validates that the Phase 9 resolution report meets GOST requirements.
/// Requires headers `[Summary]:` (or `[Resumo]:`), `[Solution]:` (or `[Solução]:`), `[Validation]:` (or `[Validação]:`) and minimum 80 characters.
pub fn validate_resolution_report(body: &str) -> Result<(), String> {
    let trimmed = body.trim();
    if trimmed.chars().count() < 80 {
        return Err(format!(
            "Laudo de resolução muito curto ({} caracteres). Mínimo exigido pela norma GOST: 80 caracteres.",
            trimmed.chars().count()
        ));
    }
    let has_summary = trimmed.contains("[Summary]:") || trimmed.contains("[Resumo]:");
    if !has_summary {
        return Err(
            "Laudo de resolução incompleto. Cabeçalho obrigatório ausente: '[Summary]:' (ou '[Resumo]:')"
                .to_string(),
        );
    }
    let has_solution = trimmed.contains("[Solution]:") || trimmed.contains("[Solução]:");
    if !has_solution {
        return Err(
            "Laudo de resolução incompleto. Cabeçalho obrigatório ausente: '[Solution]:' (ou '[Solução]:')"
                .to_string(),
        );
    }
    let has_validation = trimmed.contains("[Validation]:") || trimmed.contains("[Validação]:");
    if !has_validation {
        return Err(
            "Laudo de resolução incompleto. Cabeçalho obrigatório ausente: '[Validation]:' (ou '[Validação]:')"
                .to_string(),
        );
    }
    Ok(())
}

// ----------------------------------------------------------------------------
// Phase 4 Red Proof (cccp#207, docs/spec-207-prova-de-vermelho-fase-4.md)
// ----------------------------------------------------------------------------

/// Verifiable record of a Phase 4 red proof, serialized as a commit trailer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedProofRecord {
    /// Short SHA of HEAD before the change (the parent of the ph4 commit).
    pub pre_sha: String,
    /// Total number of new/changed tests executed against the previous tree.
    pub total: usize,
    /// Names of the tests that failed on the previous tree (the red ones).
    pub failed: Vec<String>,
    /// Content fingerprint of the ph4 change (`fp=` in the trailer,
    /// cccp#276): the lineage anchor that survives a history rewrite —
    /// see `proof_diff_fingerprint`. Absent in records minted before the
    /// fingerprint existed; those verify strictly by `pre_sha`.
    pub fingerprint: Option<String>,
}

/// Verifiable record of a Phase 4 substitute proof for the red-exemption
/// class "acceptance over behavior already delivered" (lumen/gost#112,
/// GOST §5.1 Clause 6; docs/spec-249), serialized as a commit trailer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AceiteProofRecord {
    /// Short SHA of HEAD before the change (the parent of the ph4 commit).
    pub pre_sha: String,
    /// Total number of new/changed tests executed against the previous tree.
    pub total: usize,
    /// Names of the tests that passed on the previous tree (all of them —
    /// the integral green is the proven fact of the class).
    pub passed: Vec<String>,
}

/// Canonical token of the red-exemption class, as named in the GOST SPEC
/// (§5.1, Clause 6): "aceite sobre comportamento já entregue".
pub const ACEITE_CLASS_TOKEN: &str = "aceite-sobre-comportamento-entregue";

/// One commit of a branch history, newest first, for structural verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryCommit {
    pub sha: String,
    pub parent: String,
    pub message: String,
    /// Content fingerprint of this commit's diff against its parent
    /// (`proof_diff_fingerprint` over `git diff <parent> <sha>`), computed
    /// by whoever builds the history. Empty when the diff is not
    /// computable (e.g. a root commit) — such a commit's proof then
    /// verifies strictly by parent identity (cccp#276).
    pub diff_fingerprint: String,
}

fn push_unique_name(names: &mut Vec<String>, name: String) {
    if !name.is_empty() && !names.contains(&name) {
        names.push(name);
    }
}

fn extract_fn_name(code: &str) -> Option<String> {
    let idx = code.find("fn ")?;
    let rest = &code[idx + 3..];
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// Extracts the names of new or changed tests from a `git diff` patch text.
///
/// Sources, in order of appearance:
/// - added `#[test]` / `#[tokio::test]` attributes followed by `fn <name>`
///   (any file — unit tests live inside `src/` too);
/// - hunk headers (`@@ ... @@ fn <name>`) naming the function enclosing a
///   change, but only inside test files (production files would otherwise
///   leak production function names).
///
/// These are **candidates**, not tests: since cccp#254 the Phase 4 gate
/// uses [`extract_verified_test_names_from_diff`], which only records a
/// candidate that the staged content of the same file marks as a test —
/// a hunk header routinely names a helper function instead.
pub fn extract_test_names_from_diff(diff: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut current_file: Option<String> = None;
    let mut pending_attr = false;

    for line in diff.lines() {
        if let Some(path) = line.strip_prefix("+++ b/") {
            current_file = Some(path.trim().to_string());
            pending_attr = false;
            continue;
        }
        if line.starts_with("diff ") {
            current_file = None;
            pending_attr = false;
            continue;
        }
        if line.starts_with("@@") {
            let in_test_file = current_file
                .as_deref()
                .map(is_test_file_path)
                .unwrap_or(false);
            if in_test_file {
                if let Some(pos) = line.rfind("@@") {
                    if let Some(name) = extract_fn_name(&line[pos + 2..]) {
                        push_unique_name(&mut names, name);
                    }
                }
            }
            pending_attr = false;
            continue;
        }
        if line.starts_with("---") {
            continue;
        }
        if let Some(added) = line.strip_prefix('+') {
            let code = added.trim();
            if code.starts_with("#[test]")
                || code.starts_with("#[test(")
                || code.starts_with("#[tokio::test]")
            {
                pending_attr = true;
                continue;
            }
            if pending_attr {
                if let Some(name) = extract_fn_name(code) {
                    push_unique_name(&mut names, name);
                    pending_attr = false;
                } else if !code.is_empty() && !code.starts_with("#[") {
                    pending_attr = false;
                }
            }
        }
    }
    names
}

/// True when a trimmed source line opens a test attribute
/// (`#[test]`, `#[test(...)]`, `#[tokio::test]`) — the same spellings the
/// diff extraction recognizes.
fn is_test_attribute_line(code: &str) -> bool {
    code.starts_with("#[test]") || code.starts_with("#[test(") || code.starts_with("#[tokio::test]")
}

/// Names of the functions in a whole source file that are actually tests:
/// a `fn` whose immediately preceding attribute block carries a test
/// attribute (cccp#254). Attribute lines, blank lines and `//` comments
/// (doc comments included) keep the attribute pending; the first `fn`
/// consumes it; any other code line drops it. Helper functions — the
/// `fn`s without a test attribute that poisoned the records of
/// cccp#254/#258/#271/#274 — never appear here.
pub fn test_fn_names_in_source(source: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut pending_attr = false;
    for line in source.lines() {
        let code = line.trim();
        if is_test_attribute_line(code) {
            pending_attr = true;
            continue;
        }
        if code.starts_with("#[") || code.starts_with("//") || code.is_empty() {
            continue;
        }
        if pending_attr {
            if let Some(name) = extract_fn_name(code) {
                push_unique_name(&mut names, name);
            }
        }
        pending_attr = false;
    }
    names
}

/// Verified variant of [`extract_test_names_from_diff`] used by the Phase
/// 4 gate (cccp#254, spec-207 "Nomes da prova: só testes de verdade"):
/// the diff yields **candidates** — test attributes, hunk headers and
/// `fn` lines added — but a candidate only enters the proof when it is a
/// real test in the staged content **of the same file**, as decided by
/// [`test_fn_names_in_source`]. Hunk headers name the function enclosing
/// a change, which in a test file is routinely a helper or a neighboring
/// test; without this verification those names entered the record and
/// could never prove green again. A staged file whose content was not
/// provided contributes no names: unverified, unrecorded.
pub fn extract_verified_test_names_from_diff(
    diff: &str,
    staged_contents: &[(String, String)],
) -> Vec<String> {
    let mut real_tests: std::collections::HashMap<&str, Vec<String>> =
        std::collections::HashMap::new();
    for (path, content) in staged_contents {
        real_tests.insert(path.as_str(), test_fn_names_in_source(content));
    }

    let mut names: Vec<String> = Vec::new();
    let mut current_file: Option<String> = None;
    let mut pending_attr = false;

    let push_verified =
        |names: &mut Vec<String>, file: &Option<String>, candidate: Option<String>| {
            if let (Some(file), Some(candidate)) = (file, candidate) {
                if let Some(tests) = real_tests.get(file.as_str()) {
                    if tests.contains(&candidate) {
                        push_unique_name(names, candidate);
                    }
                }
            }
        };

    for line in diff.lines() {
        if let Some(path) = line.strip_prefix("+++ b/") {
            current_file = Some(path.trim().to_string());
            pending_attr = false;
            continue;
        }
        if line.starts_with("diff ") {
            current_file = None;
            pending_attr = false;
            continue;
        }
        if line.starts_with("@@") {
            let in_test_file = current_file
                .as_deref()
                .map(is_test_file_path)
                .unwrap_or(false);
            if in_test_file {
                if let Some(pos) = line.rfind("@@") {
                    let candidate = extract_fn_name(&line[pos + 2..]);
                    push_verified(&mut names, &current_file, candidate);
                }
            }
            pending_attr = false;
            continue;
        }
        if line.starts_with("---") {
            continue;
        }
        if let Some(added) = line.strip_prefix('+') {
            let code = added.trim();
            if is_test_attribute_line(code) {
                pending_attr = true;
                continue;
            }
            // Toda linha `fn` adicionada é candidata (resgata o teste real
            // cujo atributo ficou fora do diff — cccp#258); a verificação
            // contra o conteúdo é quem separa teste de ajudante.
            let candidate = extract_fn_name(code);
            if pending_attr || candidate.is_some() {
                push_verified(&mut names, &current_file, candidate.clone());
            }
            if candidate.is_some() || (!code.is_empty() && !code.starts_with("#[")) {
                pending_attr = false;
            }
        }
    }
    names
}

/// Path-based heuristic for test files: anything under a `tests/` directory
/// or a file whose stem carries a `test` marker.
pub fn is_test_file_path(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    if normalized.contains("/tests/") || normalized.starts_with("tests/") {
        return true;
    }
    let file_name = normalized.rsplit('/').next().unwrap_or("");
    file_name.starts_with("test_")
        || file_name.ends_with("_test.rs")
        || file_name.ends_with("_tests.rs")
}

/// Serializes a red proof record as the canonical commit trailer line.
/// The `fp=` token appears only when the record carries a fingerprint —
/// records without one serialize exactly in the historical format.
pub fn format_red_proof_trailer(record: &RedProofRecord) -> String {
    let base = format!(
        "Red-Proof: pre={} tests={} failed={}",
        record.pre_sha,
        record.total,
        record.failed.join(",")
    );
    match &record.fingerprint {
        Some(fp) => format!("{} fp={}", base, fp),
        None => base,
    }
}

/// Parses the `Red-Proof:` trailer from a commit message, if present and
/// well-formed.
pub fn parse_red_proof_trailer(message: &str) -> Option<RedProofRecord> {
    for line in message.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Red-Proof:") {
            let mut pre_sha: Option<String> = None;
            let mut total: Option<usize> = None;
            let mut failed: Option<Vec<String>> = None;
            let mut fingerprint: Option<String> = None;
            for token in rest.split_whitespace() {
                if let Some(v) = token.strip_prefix("pre=") {
                    if !v.is_empty() {
                        pre_sha = Some(v.to_string());
                    }
                } else if let Some(v) = token.strip_prefix("fp=") {
                    if !v.is_empty() {
                        fingerprint = Some(v.to_string());
                    }
                } else if let Some(v) = token.strip_prefix("tests=") {
                    total = v.parse::<usize>().ok();
                } else if let Some(v) = token.strip_prefix("failed=") {
                    if !v.is_empty() {
                        failed = Some(
                            v.split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect(),
                        );
                    }
                }
            }
            let failed = failed?;
            if failed.is_empty() {
                return None;
            }
            return Some(RedProofRecord {
                pre_sha: pre_sha?,
                total: total?,
                failed,
                fingerprint,
            });
        }
    }
    None
}

/// File names whose changes never enter the proof fingerprint, at any
/// depth: the version metadata (`VERSION`, `Cargo.toml`, `Cargo.lock`).
/// Their phase-4 changes are the cccp's own mechanical version stamps,
/// applied when the commit is recorded — after the proof ran — so
/// including them would make the minted fingerprint unmatchable by
/// construction (cccp#276).
fn is_version_metadata_file(path: &str) -> bool {
    let file_name = path.rsplit('/').next().unwrap_or("");
    matches!(file_name, "VERSION" | "Cargo.toml" | "Cargo.lock")
}

/// Content fingerprint of a change, from its unified diff text (cccp#276,
/// spec-207 "Linhagem da prova após reescrita do histórico").
///
/// Canonical form: for each file of the diff, in diff order, a `file:`
/// marker with the file's path followed by its removed and added lines,
/// sign included. Context lines, hunk headers and line numbers stay out —
/// they are exactly what a rebase rewrites without touching the content —
/// and so do the version metadata files (see `is_version_metadata_file`).
/// The fingerprint is the first 16 hex digits of the SHA-256 of that form:
/// identical content fingerprints identically across a rebase; any change
/// to the proven content fingerprints differently.
pub fn proof_diff_fingerprint(diff: &str) -> String {
    let mut canonical = String::new();
    let mut skipping_file = false;
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            let path = rest.rsplit(" b/").next().unwrap_or("");
            skipping_file = is_version_metadata_file(path);
            if !skipping_file {
                canonical.push_str("file:");
                canonical.push_str(path);
                canonical.push('\n');
            }
            continue;
        }
        if skipping_file {
            continue;
        }
        if (line.starts_with('+') && !line.starts_with("+++"))
            || (line.starts_with('-') && !line.starts_with("---"))
        {
            canonical.push_str(line);
            canonical.push('\n');
        }
    }
    let hex = crate::ci_pipeline::sha256_hex(canonical.as_bytes());
    hex[..16].to_string()
}

/// Runs `git diff` with the flags the fingerprint is defined over
/// (`--no-renames --no-color`, so both sides of a verification — the
/// staged diff at mint time and the committed diff later — render the
/// same change the same way) and returns its text; empty on any failure.
fn git_diff_text(dir: Option<&Path>, args: &[&str]) -> String {
    let mut cmd = Command::new("git");
    cmd.args(["diff", "--no-renames", "--no-color"]);
    cmd.args(args);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    match cmd.output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
        _ => String::new(),
    }
}

/// Characters that may separate the class token from the behavior
/// identification in an `Aceite-Classe:` declaration line.
fn is_aceite_separator(c: char) -> bool {
    c.is_whitespace() || c == '-' || c == '—' || c == ':'
}

/// Parses the class declaration of the red-exemption class (cccp#249) from
/// a commit message: a body line `Aceite-Classe: aceite-sobre-comportamento-entregue
/// <identification of the delivered behavior>`. Returns the identification
/// text when the declaration is present and complete; a declaration without
/// the behavior identification does not frame the cycle in the class.
pub fn parse_aceite_class_declaration(message: &str) -> Option<String> {
    for line in message.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Aceite-Classe:") {
            let rest = rest.trim();
            let after = rest.strip_prefix(ACEITE_CLASS_TOKEN)?;
            // The token must end at a boundary (end, whitespace or a
            // separator) — a longer glued word is another token.
            if !after.is_empty() && !after.starts_with(is_aceite_separator) {
                return None;
            }
            let identification = after.trim_start_matches(is_aceite_separator).trim();
            if identification.is_empty() {
                return None;
            }
            return Some(identification.to_string());
        }
    }
    None
}

/// Serializes an acceptance proof record as the canonical commit trailer line.
pub fn format_aceite_proof_trailer(record: &AceiteProofRecord) -> String {
    format!(
        "Aceite-Proof: pre={} tests={} passed={}",
        record.pre_sha,
        record.total,
        record.passed.join(",")
    )
}

/// Parses the `Aceite-Proof:` trailer from a commit message, if present and
/// well-formed.
pub fn parse_aceite_proof_trailer(message: &str) -> Option<AceiteProofRecord> {
    for line in message.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Aceite-Proof:") {
            let mut pre_sha: Option<String> = None;
            let mut total: Option<usize> = None;
            let mut passed: Option<Vec<String>> = None;
            for token in rest.split_whitespace() {
                if let Some(v) = token.strip_prefix("pre=") {
                    if !v.is_empty() {
                        pre_sha = Some(v.to_string());
                    }
                } else if let Some(v) = token.strip_prefix("tests=") {
                    total = v.parse::<usize>().ok();
                } else if let Some(v) = token.strip_prefix("passed=") {
                    if !v.is_empty() {
                        passed = Some(
                            v.split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect(),
                        );
                    }
                }
            }
            let passed = passed?;
            if passed.is_empty() {
                return None;
            }
            return Some(AceiteProofRecord {
                pre_sha: pre_sha?,
                total: total?,
                passed,
            });
        }
    }
    None
}

/// Locates the most recent ph4 commit in a newest-first history and validates
/// its red proof trailer's lineage against the commit as it stands today.
///
/// The lineage confers by the first match (cccp#276, spec-207): `pre`
/// equal to the ph4 commit's real parent — the unrevised-history path —,
/// or, when the history was rewritten (a rebase gives the ph4 a new
/// parent), the trailer's `fp` fingerprint equal to the fingerprint of
/// the ph4 commit's current diff. Neither match is divergence: the
/// proven content changed after the proof, or the trailer was
/// transplanted from another cycle. Records without `fp` (minted before
/// the fingerprint) confer only by `pre` — no silent compatibility.
fn locate_red_proof(commits: &[HistoryCommit]) -> Result<(usize, RedProofRecord), String> {
    let ph4_idx = commits
        .iter()
        .position(|c| c.message.contains("- ph4)"))
        .ok_or_else(|| {
            "ERR_RED_PROOF_NO_PH4: nenhum commit de fase 4 encontrado no histórico da branch."
                .to_string()
        })?;
    let ph4 = &commits[ph4_idx];
    let record = parse_red_proof_trailer(&ph4.message).ok_or_else(|| {
        "ERR_RED_PROOF_MISSING: o commit da fase 4 não carrega o trailer 'Red-Proof:' — a prova de vermelho não foi registrada.".to_string()
    })?;
    let pre_matches =
        ph4.parent.starts_with(&record.pre_sha) || record.pre_sha.starts_with(&ph4.parent);
    if pre_matches {
        return Ok((ph4_idx, record));
    }
    if let Some(fp) = &record.fingerprint {
        if !ph4.diff_fingerprint.is_empty() && ph4.diff_fingerprint == *fp {
            return Ok((ph4_idx, record));
        }
        let atual = if ph4.diff_fingerprint.is_empty() {
            "não calculável".to_string()
        } else {
            ph4.diff_fingerprint.clone()
        };
        return Err(format!(
            "ERR_RED_PROOF_DIVERGENT: o trailer registra pre={} mas o pai real do commit ph4 é {}; a impressão digital do conteúdo também diverge (fp={} × atual {}).",
            record.pre_sha, ph4.parent, fp, atual
        ));
    }
    Err(format!(
        "ERR_RED_PROOF_DIVERGENT: o trailer registra pre={} mas o pai real do commit ph4 é {}.",
        record.pre_sha, ph4.parent
    ))
}

/// Structural verification of the red proof from branch history alone — the
/// repetition of the proof that CI performs: a ph4 commit carrying a valid
/// trailer whose lineage confers against the commit (`pre` matching its
/// parent, or the `fp` fingerprint matching its current diff — cccp#276),
/// followed (later) by a ph5 commit.
pub fn verify_red_proof_from_history(commits: &[HistoryCommit]) -> Result<RedProofRecord, String> {
    let (ph4_idx, record) = locate_red_proof(commits)?;
    let ph5_idx = commits.iter().position(|c| c.message.contains("- ph5)"));
    match ph5_idx {
        Some(idx) if idx < ph4_idx => Ok(record),
        _ => Err(
            "ERR_RED_PROOF_NO_PH5: nenhum commit de fase 5 posterior ao ph4 foi encontrado."
                .to_string(),
        ),
    }
}

/// Locates the most recent ph4 commit in a newest-first history and validates
/// its acceptance proof trailer (cccp#249) against the commit's real parent.
fn locate_aceite_proof(commits: &[HistoryCommit]) -> Result<(usize, AceiteProofRecord), String> {
    let ph4_idx = commits
        .iter()
        .position(|c| c.message.contains("- ph4)"))
        .ok_or_else(|| {
            "ERR_RED_PROOF_NO_PH4: nenhum commit de fase 4 encontrado no histórico da branch."
                .to_string()
        })?;
    let ph4 = &commits[ph4_idx];
    let record = parse_aceite_proof_trailer(&ph4.message).ok_or_else(|| {
        "ERR_ACEITE_PROOF_MISSING: o commit da fase 4 não carrega o trailer 'Aceite-Proof:' — a prova substituta da classe não foi registrada.".to_string()
    })?;
    if !ph4.parent.starts_with(&record.pre_sha) && !record.pre_sha.starts_with(&ph4.parent) {
        return Err(format!(
            "ERR_ACEITE_PROOF_DIVERGENT: o trailer registra pre={} mas o pai real do commit ph4 é {}.",
            record.pre_sha, ph4.parent
        ));
    }
    Ok((ph4_idx, record))
}

/// Structural verification of the acceptance-class proof from branch history
/// alone (cccp#249): a ph4 commit carrying a valid `Aceite-Proof:` trailer
/// whose `pre` matches the ph4 commit's parent, the class declaration in the
/// ph4 body and in an earlier ph3 commit of the same cycle, and a later ph5
/// commit. The chain effect of the class (GOST §5.1, Clause 6): no artifact
/// derived from the red proof may be demanded from such a cycle.
pub fn verify_aceite_proof_from_history(
    commits: &[HistoryCommit],
) -> Result<AceiteProofRecord, String> {
    let (ph4_idx, record) = locate_aceite_proof(commits)?;
    if parse_aceite_class_declaration(&commits[ph4_idx].message).is_none() {
        return Err(
            "ERR_ACEITE_PROOF_NO_DECLARATION: o commit da fase 4 não reafirma a declaração da classe 'Aceite-Classe:' no corpo."
                .to_string(),
        );
    }
    let ph3_declared = commits[ph4_idx + 1..]
        .iter()
        .filter(|c| c.message.contains("- ph3)"))
        .any(|c| parse_aceite_class_declaration(&c.message).is_some());
    if !ph3_declared {
        return Err(
            "ERR_ACEITE_PROOF_NO_DECLARATION: nenhum commit da fase 3 do ciclo declara a classe 'Aceite-Classe:' no corpo."
                .to_string(),
        );
    }
    let ph5_idx = commits.iter().position(|c| c.message.contains("- ph5)"));
    match ph5_idx {
        Some(idx) if idx < ph4_idx => Ok(record),
        _ => Err(
            "ERR_ACEITE_PROOF_NO_PH5: nenhum commit de fase 5 posterior ao ph4 foi encontrado."
                .to_string(),
        ),
    }
}

fn get_staged_diff_text(dir: Option<&Path>) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(["diff", "--cached"]);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("Falha ao obter diff do stage: {}", e))?;
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Staged content (`git show :<file>`) of each staged file, for the
/// verified test-name extraction of the Phase 4 proof (cccp#254): a diff
/// candidate only enters the record when the staged content of the same
/// file marks it as a test. Files that cannot be read are left out —
/// their candidates stay unverified and unrecorded.
fn staged_file_contents(dir: Option<&Path>, files: &[String]) -> Vec<(String, String)> {
    let mut contents: Vec<(String, String)> = Vec::new();
    for file in files {
        let mut cmd = Command::new("git");
        cmd.args(["show", &format!(":{}", file)]);
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                contents.push((
                    file.clone(),
                    String::from_utf8_lossy(&out.stdout).into_owned(),
                ));
            }
        }
    }
    contents
}

fn get_head_sha(dir: Option<&Path>) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(["rev-parse", "HEAD"]);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("Falha ao executar git rev-parse: {}", e))?;
    if !output.status.success() {
        return Err("HEAD inexistente: repositório sem commits".to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn get_branch_history_with_parents(dir: Option<&Path>, base: &str) -> Vec<HistoryCommit> {
    let mut cmd = Command::new("git");
    cmd.args([
        "log",
        &format!("{}..HEAD", base),
        "--pretty=format:%H%x1f%P%x1f%B%x1e",
    ]);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let output = match cmd.output() {
        Ok(o) if o.status.success() => o,
        _ => return vec![],
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut commits = Vec::new();
    for record in text.split('\u{1e}') {
        let record = record.trim_start_matches('\n');
        if record.trim().is_empty() {
            continue;
        }
        let mut parts = record.splitn(3, '\u{1f}');
        let sha = parts.next().unwrap_or("").trim().to_string();
        let parents = parts.next().unwrap_or("");
        let parent = parents.split_whitespace().next().unwrap_or("").to_string();
        let message = parts.next().unwrap_or("").trim().to_string();
        if !sha.is_empty() {
            // A linhagem por conteúdo (cccp#276) confere contra a
            // impressão digital do diff de cada commit, calculada aqui,
            // onde o git está ao alcance; sem pai, não há diff.
            let diff_fingerprint = if parent.is_empty() {
                String::new()
            } else {
                proof_diff_fingerprint(&git_diff_text(dir, &[&parent, &sha]))
            };
            commits.push(HistoryCommit {
                sha,
                parent,
                message,
                diff_fingerprint,
            });
        }
    }
    commits
}

/// Classified outcome of one filtered `cargo test` run (cccp#254,
/// spec-207 "Nomes da prova: só testes de verdade"). The historical bool
/// verdict merged three different facts into "not proven green": the test
/// ran and failed; the target never ran (compile error); and the filter
/// matched **no test at all** — the signature of a recorded name that is
/// not a test, which the bool stamped `failed=` in Phase 4 and
/// `ERR_RED_PROOF_STILL_RED` forever in Phase 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestRunOutcome {
    /// At least one test executed and passed, nothing failed.
    ProvenPass,
    /// At least one executed test failed.
    RanAndFailed,
    /// The filter matched only ignored tests: no green proven (the
    /// cccp#275 territory — behavior preserved), but a test does exist.
    MatchedNotRun,
    /// The run succeeded and every suite reported zero passed, failed and
    /// ignored: the filter matched no test — the name is not a test.
    NoMatch,
    /// No `test result:` line at all: the run never executed (compile
    /// error, cargo failure). In Phase 4 this is the legitimate red of a
    /// real test whose API does not exist yet.
    NoRun,
}

/// Parses one `<n>` count of a `test result:` summary segment, given the
/// segment text after `test result:` (`" ok. 1 passed; 0 failed; ..."`):
/// the count is the numeric token immediately before the label token.
fn parse_result_count(segment: &str, label: &str) -> u64 {
    for part in segment.split(';') {
        let tokens: Vec<&str> = part.split_whitespace().collect();
        for pair in tokens.windows(2) {
            if pair[1] == label {
                return pair[0].parse::<u64>().unwrap_or(0);
            }
        }
    }
    0
}

/// Classifies a filtered `cargo test` run from its stdout and exit
/// status, summing every suite's `test result:` line (a filter run spans
/// lib, bins and each integration target).
pub fn classify_test_run(output: &str, success: bool) -> TestRunOutcome {
    let mut saw_result = false;
    let mut passed: u64 = 0;
    let mut failed: u64 = 0;
    let mut ignored: u64 = 0;
    for line in output.lines() {
        if let Some(rest) = line.split("test result:").nth(1) {
            saw_result = true;
            passed += parse_result_count(rest, "passed");
            failed += parse_result_count(rest, "failed");
            ignored += parse_result_count(rest, "ignored");
        }
    }
    if !saw_result {
        return TestRunOutcome::NoRun;
    }
    if failed > 0 {
        return TestRunOutcome::RanAndFailed;
    }
    if success && passed > 0 {
        return TestRunOutcome::ProvenPass;
    }
    if passed == 0 && ignored == 0 {
        // Todas as linhas de resultado em zero: ou o filtro não casou
        // teste nenhum (sucesso), ou algo abortou sem executar (falha).
        return if success {
            TestRunOutcome::NoMatch
        } else {
            TestRunOutcome::NoRun
        };
    }
    TestRunOutcome::MatchedNotRun
}

/// Decides whether a `cargo test` run proves the filtered test passed: the
/// classified outcome must be [`TestRunOutcome::ProvenPass`]. A filter
/// that matches nothing exits 0 with only "0 passed" lines — that is
/// "not proven", never a pass.
pub fn test_run_proves_pass(output: &str, success: bool) -> bool {
    classify_test_run(output, success) == TestRunOutcome::ProvenPass
}

/// True when a root `Cargo.toml` text declares the `[workspace]` table —
/// the deterministic workspace signal of cccp#260, read from the manifest
/// itself (the same idiom as `workspace_member_manifests` in
/// semver_calc.rs). A manifest that does not parse, or parses without a
/// top-level `workspace` table, is a single package: `[workspace.dependencies]`
/// counts (the table exists), while the `workspace = "..."` member pointer
/// under `[package]` does not (it names somebody else's workspace).
pub fn manifest_declares_workspace(text: &str) -> bool {
    let parsed: toml::Value = match toml::from_str(text) {
        Ok(v) => v,
        Err(_) => return false,
    };
    parsed.get("workspace").and_then(|w| w.as_table()).is_some()
}

/// True when the repository rooted at `root` declares a workspace in its
/// root manifest. An unreadable manifest is not a workspace.
fn root_declares_workspace(root: &Path) -> bool {
    fs::read_to_string(root.join("Cargo.toml"))
        .map(|text| manifest_declares_workspace(&text))
        .unwrap_or(false)
}

/// Builds the `cargo test` argument vector for one named test: in a
/// workspace root the run covers the whole workspace (cccp#260 — the
/// proof re-runs each test in the same universe where it was recorded);
/// in a single-package repo the vector is exactly the historical one.
pub fn cargo_test_filter_args(workspace: bool, name: &str) -> Vec<String> {
    let mut args = vec!["test".to_string()];
    if workspace {
        args.push("--workspace".to_string());
    }
    args.push("--".to_string());
    args.push(name.to_string());
    args
}

/// Runs a single named test with `cargo test` in `root` and classifies
/// the outcome (see `classify_test_run`). In a workspace root the run
/// covers the whole workspace (cccp#260): plain `cargo test` at a package
/// root never collects member-crate tests, so a member test would be
/// unprovable green in the phase 5 mirror — and its phase 4 red would be
/// absence of collection, not execution. A cargo invocation failure is
/// `NoRun`: the execution never happened.
fn run_single_test_outcome(root: &Path, name: &str) -> TestRunOutcome {
    let output = Command::new("cargo")
        .args(cargo_test_filter_args(root_declares_workspace(root), name))
        .current_dir(root)
        .output();
    match output {
        Ok(o) => classify_test_run(&String::from_utf8_lossy(&o.stdout), o.status.success()),
        Err(_) => TestRunOutcome::NoRun,
    }
}

/// Project stack classification from repository markers. Since cccp#251
/// the proof form is decided by the CONTENT of the cycle
/// (`decide_proof_form`), never by this classification; the classification
/// remains only to NAME the refusal of a cycle whose stage carries no
/// identifiable test of any family — an unsupported stack is refused by
/// name, never silence, never an empty approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectStack {
    Rust,
    Shell,
    Unsupported(String),
}

/// Proof form of a cycle, decided by the content of the Phase 4 stage
/// (spec-207 as amended by cccp#251, form defined in lunokhod#43): the
/// families of new/changed tests the stage carries — Rust (`#[test]`
/// names) and shell (executable files under `tests/`) — never the
/// repository root. A hybrid repo (root Cargo.toml + shell suites) proves
/// a shell-only stage in the Shell form and a stage with both families in
/// the Mixed form, each family on its own path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProofForm {
    Rust,
    Shell,
    Mixed,
}

/// Pure form decision from the family sizes extracted from the stage:
/// Rust only → Rust; shell only → Shell; both → Mixed; neither → None
/// (the caller refuses, naming the cause via the marker classification).
pub fn decide_proof_form(rust_tests: usize, shell_tests: usize) -> Option<ProofForm> {
    match (rust_tests > 0, shell_tests > 0) {
        (true, false) => Some(ProofForm::Rust),
        (false, true) => Some(ProofForm::Shell),
        (true, true) => Some(ProofForm::Mixed),
        (false, false) => None,
    }
}

/// Pure stack classification from detection markers: Cargo.toml wins over
/// shell tests; a known other-stack marker names the unsupported stack.
/// Used only to name the refusal of a cycle with no identifiable test
/// (see `ProjectStack`) — the proof form itself is `decide_proof_form`.
pub fn detect_stack_from_markers(
    cargo_toml: bool,
    shell_tests: bool,
    other_marker: Option<&str>,
) -> ProjectStack {
    if cargo_toml {
        return ProjectStack::Rust;
    }
    if shell_tests {
        return ProjectStack::Shell;
    }
    ProjectStack::Unsupported(other_marker.unwrap_or("desconhecida").to_string())
}

/// Names the stack detected from well-known root markers of stacks that
/// have no red-proof form yet (used by the ERR_RED_PROOF_UNSUPPORTED
/// refusal, which must name what was detected).
fn detect_other_stack_marker(root: &Path) -> Option<&'static str> {
    if root.join("package.json").exists() {
        Some("node")
    } else if root.join("go.mod").exists() {
        Some("go")
    } else if root.join("pyproject.toml").exists() || root.join("setup.py").exists() {
        Some("python")
    } else if root.join("composer.json").exists() {
        Some("php")
    } else {
        None
    }
}

/// True when `name` has the shell-form test shape: a non-empty path under
/// `tests/` (a shell test is named by its repo-relative path).
pub fn is_shell_test_name(name: &str) -> bool {
    name.starts_with("tests/") && name.len() > "tests/".len()
}

/// Extracts the paths of files under `tests/` added or modified in a
/// `git diff` patch text (the `+++ b/<path>` side). Deletions are excluded:
/// their `+++` line points at `/dev/null`.
pub fn extract_shell_test_paths_from_diff(diff: &str) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for line in diff.lines() {
        if let Some(path) = line.strip_prefix("+++ b/") {
            let path = path.trim();
            if path.starts_with("tests/") && !paths.iter().any(|p| p == path) {
                paths.push(path.to_string());
            }
        }
    }
    paths
}

/// Characters that glue a file name to a longer name: an occurrence of
/// a path glued to one of these on either side names a different file
/// (`tests/contrato.sh.bak`, `mydocker.sh`), not the candidate.
fn is_name_glue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-'
}

/// True when `needle` occurs in `content` at a reference position: not
/// glued to a longer file name before (a `/` before is fine — `./`, a
/// prefix root) nor after (a `/` after would make it a longer path).
fn contains_reference(content: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut start = 0;
    while let Some(pos) = content[start..].find(needle) {
        let idx = start + pos;
        let before_ok = content[..idx]
            .chars()
            .next_back()
            .map(|c| !is_name_glue(c))
            .unwrap_or(true);
        let after_ok = content[idx + needle.len()..]
            .chars()
            .next()
            .map(|c| !is_name_glue(c) && c != '/')
            .unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
        start = idx + 1;
    }
    false
}

/// True when `content` references `candidate` in one of the forms a
/// suite uses to load another file of the test tree: the root-relative
/// path (`tests/stubs/docker.sh`), the `tests/`-relative path
/// (`stubs/docker.sh`), or the bare file name (`docker.sh`) — the name
/// form only when `basename_unique`, because a shared name cannot name
/// one file.
fn content_references_candidate(content: &str, candidate: &str, basename_unique: bool) -> bool {
    if contains_reference(content, candidate) {
        return true;
    }
    if let Some(rel) = candidate.strip_prefix("tests/") {
        if rel.contains('/') && contains_reference(content, rel) {
            return true;
        }
    }
    if basename_unique {
        let base = candidate.rsplit('/').next().unwrap_or(candidate);
        if contains_reference(content, base) {
            return true;
        }
    }
    false
}

/// The shell proof set of a Phase 4 stage (spec-207, cccp#267): among
/// the executable candidates under `tests/`, the **suites** — those no
/// other executable of the test tree references. An executable that
/// another one loads is test mass (a fixture: a stub/double of an
/// external command, a helper), not a proof: executed standalone it
/// dies by design, and recording it would leave a "red" in the trailer
/// that never turns green. `tree` carries (path, staged content) of
/// every executable file of the indexed test tree; the partition is
/// deterministic on that content — no name or directory heuristic.
pub fn shell_proof_suites(candidates: &[String], tree: &[(String, String)]) -> Vec<String> {
    let mut suites: Vec<String> = Vec::new();
    for candidate in candidates {
        let base = candidate.rsplit('/').next().unwrap_or(candidate.as_str());
        let basename_unique = tree
            .iter()
            .filter(|(p, _)| p.rsplit('/').next() == Some(base))
            .count()
            <= 1;
        let referenced = tree.iter().any(|(path, content)| {
            path != candidate && content_references_candidate(content, candidate, basename_unique)
        });
        if !referenced {
            suites.push(candidate.clone());
        }
    }
    suites
}

/// (path, staged content) of every executable file under `tests/` in
/// the git index — the test tree as the Phase 4 stage leaves it, which
/// is the universe the suite/fixture partition reads (spec-207,
/// cccp#267). Unreadable entries are skipped: a file that cannot be
/// read cannot be a referrer, and the candidates themselves are read
/// again by the proof execution proper.
fn indexed_test_tree_contents(dir: Option<&Path>) -> Vec<(String, String)> {
    let mut cmd = Command::new("git");
    cmd.args(["ls-files", "-s", "--", "tests/"]);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let out = match cmd.output() {
        Ok(o) if o.status.success() => o,
        _ => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut tree: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let Some((mode, path)) = parse_index_mode(line) else {
            continue;
        };
        if !is_executable_mode(&mode) {
            continue;
        }
        let mut cmd = Command::new("git");
        cmd.args(["show", &format!(":{}", path)]);
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                tree.push((path, String::from_utf8_lossy(&out.stdout).into_owned()));
            }
        }
    }
    tree
}

/// Parses one `git ls-files -s` output line (`<mode> <sha> <stage>\t<path>`)
/// into (mode, path).
pub fn parse_index_mode(line: &str) -> Option<(String, String)> {
    let (meta, path) = line.split_once('\t')?;
    let mode = meta.split_whitespace().next()?;
    if path.trim().is_empty() {
        return None;
    }
    Some((mode.to_string(), path.trim().to_string()))
}

/// True when a git index mode is the executable regular-file mode.
pub fn is_executable_mode(mode: &str) -> bool {
    mode == "100755"
}

/// Mode of a path in the git index (e.g. "100755"), if the path is indexed.
fn index_mode_of(dir: Option<&Path>, path: &str) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(["ls-files", "-s", "--", path]);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .next()
        .and_then(parse_index_mode)
        .map(|(mode, _)| mode)
}

/// True when the staged (indexed) version of `path` is executable.
fn is_staged_executable(dir: Option<&Path>, path: &str) -> bool {
    index_mode_of(dir, path)
        .map(|m| is_executable_mode(&m))
        .unwrap_or(false)
}

/// True when the git index holds at least one executable file under
/// `tests/` — the deterministic shell-project signal of the spec-207 form.
fn repo_has_shell_tests(dir: Option<&Path>) -> bool {
    let mut cmd = Command::new("git");
    cmd.args(["ls-files", "-s", "--", "tests/"]);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let out = match cmd.output() {
        Ok(o) if o.status.success() => o,
        _ => return false,
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(parse_index_mode)
        .any(|(mode, _)| is_executable_mode(&mode))
}

/// Classifies the project stack from the repository itself (Cargo.toml on
/// disk, executable tests in the index, other-stack markers on disk).
/// Since cccp#251 this only names the refusal of a cycle whose stage
/// carries no test of any family; it no longer decides the proof form.
fn classify_project_stack(dir: Option<&Path>) -> ProjectStack {
    let root = dir.unwrap_or(Path::new("."));
    if root.join("Cargo.toml").exists() {
        return ProjectStack::Rust;
    }
    detect_stack_from_markers(
        false,
        repo_has_shell_tests(dir),
        detect_other_stack_marker(root),
    )
}

/// Runs one shell test directly by path in `root`; true only when the
/// process exits 0. A missing or non-executable file proves nothing green.
pub fn run_shell_test(root: &Path, rel_path: &str) -> bool {
    match Command::new(root.join(rel_path)).current_dir(root).output() {
        Ok(o) => o.status.success(),
        Err(_) => false,
    }
}

/// Outcome of executing the Phase 4 proof run against the previous tree:
/// either an honest red (some new test fails — the common path of spec-207)
/// or an integral green (every new test already passes there — the
/// structural shape of the acceptance class of cccp#249, where the red is
/// impossible because the behavior is already delivered).
enum ProofRun {
    Red(RedProofRecord),
    BornGreen {
        pre_sha: String,
        total: usize,
        passed: Vec<String>,
    },
}

/// The three name lists a red-proof run partitions the candidates into:
/// proven failed, proven passed, and excluded (no executable test matched
/// the name on the previous tree — cccp#254).
type RedProofPartition = (Vec<String>, Vec<String>, Vec<String>);

/// Executes the Phase 4 red proof: copies the staged test files into a
/// temporary worktree at HEAD (the previous tree), runs each new test there
/// and demands at least one failure.
fn execute_red_proof(
    dir: Option<&Path>,
    names: &[String],
    staged_files: &[String],
) -> Result<ProofRun, String> {
    let root = dir.unwrap_or(Path::new("."));
    if !root.join("Cargo.toml").exists() {
        return Err(
            "ERR_RED_PROOF_UNSUPPORTED: a prova de vermelho executável está implementada apenas para projetos Rust (Cargo.toml na raiz). Consulte docs/spec-207-prova-de-vermelho-fase-4.md."
                .to_string(),
        );
    }

    let head_full = get_head_sha(dir)?;
    let pre_sha: String = head_full.chars().take(12).collect();

    // Arquivos staged que carregam testes: sob tests/ ou com #[test] no conteúdo.
    let mut test_files: Vec<String> = Vec::new();
    for file in staged_files {
        if is_test_file_path(file) {
            test_files.push(file.clone());
            continue;
        }
        let mut cmd = Command::new("git");
        cmd.args(["show", &format!(":{}", file)]);
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        if let Ok(out) = cmd.output() {
            let content = String::from_utf8_lossy(&out.stdout);
            if content.contains("#[test]") || content.contains("#[tokio::test]") {
                test_files.push(file.clone());
            }
        }
    }

    let tmp = tempfile::tempdir()
        .map_err(|e| format!("Falha ao criar diretório temporário da prova: {}", e))?;
    let wt_path = tmp.path().join("red-proof-wt");

    let mut add_cmd = Command::new("git");
    add_cmd.args([
        "worktree",
        "add",
        "--detach",
        &wt_path.to_string_lossy(),
        "HEAD",
    ]);
    if let Some(d) = dir {
        add_cmd.current_dir(d);
    }
    let add_out = add_cmd
        .output()
        .map_err(|e| format!("Falha ao criar worktree da prova: {}", e))?;
    if !add_out.status.success() {
        return Err(format!(
            "Falha ao criar worktree da prova em HEAD: {}",
            String::from_utf8_lossy(&add_out.stderr).trim()
        ));
    }

    let proof_result = (|| -> Result<RedProofPartition, String> {
        // Copia a versão staged de cada arquivo de teste para o worktree.
        for file in &test_files {
            let mut cmd = Command::new("git");
            cmd.args(["show", &format!(":{}", file)]);
            if let Some(d) = dir {
                cmd.current_dir(d);
            }
            let out = cmd
                .output()
                .map_err(|e| format!("Falha ao ler '{}' do stage: {}", file, e))?;
            if !out.status.success() {
                return Err(format!("Falha ao ler '{}' do stage", file));
            }
            let dest = wt_path.join(file);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Falha ao criar diretório no worktree: {}", e))?;
            }
            fs::write(&dest, &out.stdout)
                .map_err(|e| format!("Falha ao copiar '{}' para o worktree: {}", file, e))?;
        }

        let mut failed: Vec<String> = Vec::new();
        let mut passed: Vec<String> = Vec::new();
        let mut excluded: Vec<String> = Vec::new();
        for name in names {
            match run_single_test_outcome(&wt_path, name) {
                TestRunOutcome::ProvenPass => {
                    println!("  Red-Proof: '{}' PASSOU na árvore anterior (verde)", name);
                    passed.push(name.clone());
                }
                TestRunOutcome::NoMatch => {
                    // O filtro não executou teste nenhum: o nome não é um
                    // teste executável naquela árvore (cccp#254). Registrar
                    // como vermelho fabricaria prova — sai do registro, com
                    // aviso nomeado.
                    println!(
                        "  Red-Proof: '{}' não corresponde a nenhum teste executável na árvore anterior — fora do registro (não é um teste)",
                        name
                    );
                    excluded.push(name.clone());
                }
                _ => {
                    println!(
                        "  Red-Proof: '{}' FALHOU na árvore anterior (vermelho ✓)",
                        name
                    );
                    failed.push(name.clone());
                }
            }
        }
        Ok((failed, passed, excluded))
    })();

    // Limpeza do worktree em todos os caminhos.
    let mut rm_cmd = Command::new("git");
    rm_cmd.args(["worktree", "remove", "--force", &wt_path.to_string_lossy()]);
    if let Some(d) = dir {
        rm_cmd.current_dir(d);
    }
    let _ = rm_cmd.output();
    let mut prune_cmd = Command::new("git");
    prune_cmd.args(["worktree", "prune"]);
    if let Some(d) = dir {
        prune_cmd.current_dir(d);
    }
    let _ = prune_cmd.output();

    let (failed, passed, excluded) = proof_result?;
    if failed.is_empty() && passed.is_empty() {
        return Err(format!(
            "ERR_RED_PROOF_NO_TESTS: nenhum dos nomes candidatos corresponde a um teste executável na árvore anterior ({} excluído(s) por não casarem nenhum teste: {}). A fase 4 exige teste de verdade comprovadamente falho (docs/spec-207-prova-de-vermelho-fase-4.md).",
            excluded.len(),
            excluded.join(", ")
        ));
    }
    let total = failed.len() + passed.len();
    if failed.is_empty() {
        return Ok(ProofRun::BornGreen {
            pre_sha,
            total,
            passed,
        });
    }

    Ok(ProofRun::Red(RedProofRecord {
        pre_sha,
        total,
        failed,
        fingerprint: None,
    }))
}

/// Executes the Phase 4 red proof for a shell project (spec-207 shell
/// form): copies the staged files under `tests/` into a temporary worktree
/// at HEAD (the previous tree), runs each new/changed executable test
/// directly by path there and demands at least one exit ≠ 0.
fn execute_red_proof_shell(
    dir: Option<&Path>,
    test_paths: &[String],
    staged_files: &[String],
) -> Result<ProofRun, String> {
    let head_full = get_head_sha(dir)?;
    let pre_sha: String = head_full.chars().take(12).collect();

    // Arquivos staged sob tests/ (testes e fixtures de apoio) são copiados
    // na versão staged para o worktree da árvore anterior.
    let support_files: Vec<String> = staged_files
        .iter()
        .filter(|f| f.starts_with("tests/"))
        .cloned()
        .collect();

    let tmp = tempfile::tempdir()
        .map_err(|e| format!("Falha ao criar diretório temporário da prova: {}", e))?;
    let wt_path = tmp.path().join("red-proof-wt");

    let mut add_cmd = Command::new("git");
    add_cmd.args([
        "worktree",
        "add",
        "--detach",
        &wt_path.to_string_lossy(),
        "HEAD",
    ]);
    if let Some(d) = dir {
        add_cmd.current_dir(d);
    }
    let add_out = add_cmd
        .output()
        .map_err(|e| format!("Falha ao criar worktree da prova: {}", e))?;
    if !add_out.status.success() {
        return Err(format!(
            "Falha ao criar worktree da prova em HEAD: {}",
            String::from_utf8_lossy(&add_out.stderr).trim()
        ));
    }

    let proof_result = (|| -> Result<Vec<String>, String> {
        for file in &support_files {
            let mut cmd = Command::new("git");
            cmd.args(["show", &format!(":{}", file)]);
            if let Some(d) = dir {
                cmd.current_dir(d);
            }
            let out = cmd
                .output()
                .map_err(|e| format!("Falha ao ler '{}' do stage: {}", file, e))?;
            if !out.status.success() {
                return Err(format!("Falha ao ler '{}' do stage", file));
            }
            let dest = wt_path.join(file);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Falha ao criar diretório no worktree: {}", e))?;
            }
            fs::write(&dest, &out.stdout)
                .map_err(|e| format!("Falha ao copiar '{}' para o worktree: {}", file, e))?;
            // A cópia perde o bit executável: restaura o modo do índice.
            #[cfg(unix)]
            if is_staged_executable(dir, file) {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
            }
        }

        let mut failed: Vec<String> = Vec::new();
        for path in test_paths {
            if run_shell_test(&wt_path, path) {
                println!("  Red-Proof: '{}' PASSOU na árvore anterior (verde)", path);
            } else {
                println!(
                    "  Red-Proof: '{}' FALHOU na árvore anterior (vermelho ✓)",
                    path
                );
                failed.push(path.clone());
            }
        }
        Ok(failed)
    })();

    // Limpeza do worktree em todos os caminhos.
    let mut rm_cmd = Command::new("git");
    rm_cmd.args(["worktree", "remove", "--force", &wt_path.to_string_lossy()]);
    if let Some(d) = dir {
        rm_cmd.current_dir(d);
    }
    let _ = rm_cmd.output();
    let mut prune_cmd = Command::new("git");
    prune_cmd.args(["worktree", "prune"]);
    if let Some(d) = dir {
        prune_cmd.current_dir(d);
    }
    let _ = prune_cmd.output();

    let failed = proof_result?;
    if failed.is_empty() {
        return Ok(ProofRun::BornGreen {
            pre_sha,
            total: test_paths.len(),
            passed: test_paths.to_vec(),
        });
    }

    Ok(ProofRun::Red(RedProofRecord {
        pre_sha,
        total: test_paths.len(),
        failed,
        fingerprint: None,
    }))
}

/// Executes the Phase 4 red proof for a mixed stage (spec-207 mixed
/// form, lunokhod#43): each family is proven on its own path against the
/// previous tree (Rust via `execute_red_proof`, shell via
/// `execute_red_proof_shell`) and the records merge into a single
/// trailer. Each family present must show at least one red — a family
/// born entirely green next to a red one is refused naming the family;
/// both families born green are the common born-green outcome, and the
/// gost#112 acceptance class applies as in the pure forms.
fn execute_red_proof_mixed(
    dir: Option<&Path>,
    rust_names: &[String],
    shell_paths: &[String],
    staged_files: &[String],
) -> Result<ProofRun, String> {
    let rust_run = execute_red_proof(dir, rust_names, staged_files)?;
    let shell_run = execute_red_proof_shell(dir, shell_paths, staged_files)?;
    match (rust_run, shell_run) {
        (ProofRun::Red(r), ProofRun::Red(s)) => Ok(ProofRun::Red(RedProofRecord {
            pre_sha: r.pre_sha,
            total: r.total + s.total,
            failed: [r.failed, s.failed].concat(),
            fingerprint: None,
        })),
        (ProofRun::BornGreen { total, .. }, ProofRun::Red(_)) => Err(format!(
            "ERR_RED_PROOF_BORN_GREEN: na forma mista, a família Rust nasceu verde ({} teste(s) já passam na árvore anterior) — teste que nasce verde não prova nada em nenhuma família, e o vermelho da outra família não o cobre.",
            total
        )),
        (ProofRun::Red(_), ProofRun::BornGreen { total, .. }) => Err(format!(
            "ERR_RED_PROOF_BORN_GREEN: na forma mista, a família shell nasceu verde ({} teste(s) já passam na árvore anterior) — teste que nasce verde não prova nada em nenhuma família, e o vermelho da outra família não o cobre.",
            total
        )),
        (
            ProofRun::BornGreen {
                pre_sha,
                total: rust_total,
                passed: rust_passed,
            },
            ProofRun::BornGreen {
                total: shell_total,
                passed: shell_passed,
                ..
            },
        ) => Ok(ProofRun::BornGreen {
            pre_sha,
            total: rust_total + shell_total,
            passed: [rust_passed, shell_passed].concat(),
        }),
    }
}

/// The Phase 4 record a Phase 5 gate conferred: the common red proof of
/// spec-207, or the substitute acceptance proof of the cccp#249 class.
enum Phase5Proof {
    Red(RedProofRecord),
    Aceite(AceiteProofRecord),
}

/// Re-runs `names` on the current tree under the label of a proof family,
/// demanding every one green; returns the names that do not pass. The
/// mirror is per name (spec-207 mixed form, lunokhod#43): a path under
/// `tests/` is a shell test and re-runs directly by path — never as a
/// cargo filter (e2e#108 episode), with or without a root Cargo.toml (the
/// hybrid case of cccp#251); any other name is a Rust test and re-runs
/// via `cargo test`, which requires a root Cargo.toml — a Rust name in a
/// repo without one is refused naming the detected stack.
fn rerun_demanding_green(
    root: &Path,
    names: &[String],
    label: &str,
) -> Result<Vec<String>, String> {
    let cargo = root.join("Cargo.toml").exists();
    if !cargo && names.iter().any(|n| !is_shell_test_name(n)) {
        let stack = detect_other_stack_marker(root).unwrap_or("desconhecida");
        return Err(format!(
            "ERR_RED_PROOF_UNSUPPORTED: a conferência da fase 5 não tem forma definida para a stack detectada '{}' (suportadas: Rust e shell). Consulte docs/spec-207-prova-de-vermelho-fase-4.md.",
            stack
        ));
    }

    let mut failing: Vec<String> = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    for name in names {
        if is_shell_test_name(name) {
            if run_shell_test(root, name) {
                println!("  {}: '{}' agora passa (verde ✓)", label, name);
            } else {
                println!("  {}: '{}' AINDA falha na árvore atual", label, name);
                failing.push(name.clone());
            }
            continue;
        }
        match run_single_test_outcome(root, name) {
            TestRunOutcome::ProvenPass => {
                println!("  {}: '{}' agora passa (verde ✓)", label, name);
            }
            TestRunOutcome::NoMatch => {
                // O nome registrado não corresponde a nenhum teste da
                // árvore atual: não é um teste ainda vermelho, é um
                // registro defeituoso (cccp#254) — erro próprio, nomeando
                // o registro, nunca ERR_RED_PROOF_STILL_RED.
                println!(
                    "  {}: '{}' não corresponde a nenhum teste da árvore atual (registro defeituoso)",
                    label, name
                );
                unknown.push(name.clone());
            }
            _ => {
                println!("  {}: '{}' AINDA falha na árvore atual", label, name);
                failing.push(name.clone());
            }
        }
    }
    if !unknown.is_empty() {
        let code = if label == "Aceite-Proof" {
            "ERR_ACEITE_PROOF_UNKNOWN_TEST"
        } else {
            "ERR_RED_PROOF_UNKNOWN_TEST"
        };
        return Err(format!(
            "{}: o registro da fase 4 nomeia como teste(s) nome(s) que não correspondem a nenhum teste da árvore atual: {}. Registro defeituoso — capturas antigas registravam nomes de funções ajudantes como se fossem testes (cccp#254). Refaça a fase 4 com a captura corrigida para cunhar um registro válido.",
            code,
            unknown.join(", ")
        ));
    }
    Ok(failing)
}

/// Phase 5 gate: validates the ph4 record from history and re-runs its
/// tests, demanding all of them green on the current tree. A ph4 carrying
/// `Red-Proof:` follows spec-207; a ph4 carrying `Aceite-Proof:` follows
/// the cccp#249 class — the chain effect of GOST §5.1 Clause 6: no
/// red-derived artifact (in particular the `Red-Proof:` stamp) may be
/// demanded from a class cycle, so the substitute record is conferred
/// instead. A ph4 with neither record is refused as today.
fn verify_phase5_green_gate(dir: Option<&Path>) -> Result<Phase5Proof, String> {
    let root = dir.unwrap_or(Path::new("."));
    let history = get_branch_history_with_parents(dir, "main");

    // O registro que o ph4 mais recente carrega decide o caminho: com
    // `Red-Proof:` vale a spec-207; com `Aceite-Proof:` vale a classe do
    // gost#112; sem nenhum dos dois, a prova não foi registrada.
    let ph4_idx = history
        .iter()
        .position(|c| c.message.contains("- ph4)"))
        .ok_or_else(|| {
            "ERR_RED_PROOF_NO_PH4: nenhum commit de fase 4 encontrado no histórico da branch."
                .to_string()
        })?;
    let ph4_message = &history[ph4_idx].message;

    if parse_red_proof_trailer(ph4_message).is_some() {
        let (_, record) = locate_red_proof(&history)?;
        let still_red = rerun_demanding_green(root, &record.failed, "Red-Proof")?;
        if !still_red.is_empty() {
            return Err(format!(
                "ERR_RED_PROOF_STILL_RED: a fase 5 exige os testes da prova de vermelho verdes; ainda falham: {}.",
                still_red.join(", ")
            ));
        }
        Ok(Phase5Proof::Red(record))
    } else if parse_aceite_proof_trailer(ph4_message).is_some() {
        let (_, record) = locate_aceite_proof(&history)?;
        let failing = rerun_demanding_green(root, &record.passed, "Aceite-Proof")?;
        if !failing.is_empty() {
            return Err(format!(
                "ERR_ACEITE_PROOF_NOT_GREEN: a fase 5 exige o roteiro de aceite verde na árvore atual; ainda falham: {}.",
                failing.join(", ")
            ));
        }
        Ok(Phase5Proof::Aceite(record))
    } else {
        Err(
            "ERR_RED_PROOF_MISSING: o commit da fase 4 não carrega o trailer 'Red-Proof:' — a prova de vermelho não foi registrada."
                .to_string(),
        )
    }
}

/// True when the cycle is framed in the red-exemption class (cccp#249,
/// GOST §5.1 Clause 6): the class declaration is present in the body of the
/// most recent ph3 commit of the branch history AND reaffirmed in the body
/// of the ph4 commit being made. Both declarations are required — one
/// without the other does not frame the cycle.
fn aceite_class_declared(dir: Option<&Path>, current_body: Option<&str>) -> bool {
    let reaffirmed = current_body
        .map(|b| parse_aceite_class_declaration(b).is_some())
        .unwrap_or(false);
    if !reaffirmed {
        return false;
    }
    let history = get_branch_history_with_parents(dir, "main");
    history
        .iter()
        .find(|c| c.message.contains("- ph3)"))
        .map(|c| parse_aceite_class_declaration(&c.message).is_some())
        .unwrap_or(false)
}

// ----------------------------------------------------------------------------
// CLI Execution Handlers
// ----------------------------------------------------------------------------

fn get_current_branch(dir: Option<&Path>) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(["symbolic-ref", "--short", "HEAD"]);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("Falha ao invocar git symbolic-ref: {}", e))?;
    if !output.status.success() {
        return Err("HEAD está detached ou repositório não inicializado".to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn get_staged_files(dir: Option<&Path>) -> Result<Vec<String>, String> {
    let mut cmd = Command::new("git");
    cmd.args(["diff", "--cached", "--name-only"]);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("Falha ao obter diff do stage: {}", e))?;
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

fn get_branch_recent_commit_messages(dir: Option<&Path>, base: &str) -> Vec<String> {
    let mut cmd = Command::new("git");
    cmd.args(["log", &format!("{}..HEAD", base), "--oneline"]);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    if let Ok(output) = cmd.output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            return text
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    // Fallback: últimos 10 commits
    let mut cmd2 = Command::new("git");
    cmd2.args(["log", "-n", "10", "--oneline"]);
    if let Some(d) = dir {
        cmd2.current_dir(d);
    }
    if let Ok(output) = cmd2.output() {
        let text = String::from_utf8_lossy(&output.stdout);
        return text
            .lines()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }
    vec![]
}

/// Canonical branch name builder: <kind>/<id>-<slug>
pub fn canonical_branch_name(issue_num: u64, title: &str) -> String {
    let trimmed = title.trim();
    let (kind, rest) = if let Some((raw_prefix, raw_rest)) = trimmed.split_once(':') {
        let clean_kind = raw_prefix
            .split('(')
            .next()
            .unwrap_or(raw_prefix)
            .trim()
            .to_ascii_lowercase();
        if [
            "feat", "fix", "docs", "refactor", "test", "chore", "style", "perf", "build", "ci",
        ]
        .contains(&clean_kind.as_str())
        {
            (clean_kind, raw_rest.trim())
        } else {
            ("feat".to_string(), trimmed)
        }
    } else {
        ("feat".to_string(), trimmed)
    };

    let slug = transliterate_slug(rest);
    if slug.is_empty() {
        format!("{}/{}", kind, issue_num)
    } else {
        format!("{}/{}-{}", kind, issue_num, slug)
    }
}

pub fn transliterate_slug(text: &str) -> String {
    let mut slug = String::new();
    let mut prev_hyphen = false;
    for c in text.chars() {
        let mapped = match c {
            'a'..='z' | '0'..='9' => {
                slug.push(c);
                prev_hyphen = false;
                continue;
            }
            'A'..='Z' => {
                slug.push(c.to_ascii_lowercase());
                prev_hyphen = false;
                continue;
            }
            'á' | 'à' | 'ã' | 'â' | 'ä' | 'Á' | 'À' | 'Ã' | 'Â' | 'Ä' => "a",
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => "e",
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => "i",
            'ó' | 'ò' | 'õ' | 'ô' | 'ö' | 'Ó' | 'Ò' | 'Õ' | 'Ô' | 'Ö' => "o",
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => "u",
            'ç' | 'Ç' => "c",
            'ñ' | 'Ñ' => "n",
            _ => {
                if !prev_hyphen && !slug.is_empty() {
                    slug.push('-');
                    prev_hyphen = true;
                }
                continue;
            }
        };
        slug.push_str(mapped);
        prev_hyphen = false;
        if slug.len() >= 45 {
            break;
        }
    }
    slug.trim_matches('-').to_string()
}

// ============================================================================
// Contrato do start para o Dia Zero (ticket #209 — spec-209)
// ============================================================================

/// O ticket precisa estar aberto para abrir um ciclo.
pub fn validate_ticket_open(state: &str) -> Result<(), String> {
    if state == "open" {
        Ok(())
    } else {
        Err(format!(
            "ERR_START_TICKET_CLOSED: o ticket existe na forja, mas não está aberto (state='{state}'). \
             Reabra o ticket ou informe outro número para iniciar o ciclo. \
             Contrato: docs/spec-209-contrato-start-dia-zero.md"
        ))
    }
}

/// A mensagem de 404 da forja é a que classifica "ticket inexistente".
/// Dois formatos: a mensagem canônica ("Issue #N not found on ...") e a
/// mensagem real do transporte ureq 3 ("http status: 404"), que o `call()`
/// produz ao errar para status não-2xx (ticket #216). 5xx e falhas de rede
/// não casam nenhum dos dois e seguem como forja inalcançável.
pub fn is_not_found_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("not found") || lower.contains("http status: 404")
}

/// Classifica a consulta do ticket na forja para o `cccp start`:
/// título (aberto), inexistente, fechado ou forja inacessível — cada causa
/// com seu código, para o chamador (gossnab new) decidir sem adivinhar.
pub fn classify_ticket_lookup(
    result: Result<crate::forges::ForgeIssue, String>,
) -> Result<String, String> {
    match result {
        Ok(issue) => {
            validate_ticket_open(&issue.state)?;
            Ok(issue.title)
        }
        Err(e) if is_not_found_error(&e) => Err(format!(
            "ERR_START_TICKET_NOT_FOUND: {e}. \
             Crie o ticket na forja antes de iniciar o ciclo (no Dia Zero, o ticket de inauguração precede o start). \
             Contrato: docs/spec-209-contrato-start-dia-zero.md"
        )),
        Err(e) => Err(format!(
            "ERR_START_FORGE_UNREACHABLE: {e}. \
             Sem resposta da forja e sem cache local, o start não grava estado parcial. \
             Contrato: docs/spec-209-contrato-start-dia-zero.md"
        )),
    }
}

/// Dispatches `cccp start <id> [--base <b>]`
pub fn handle_start(args: &StartArgs, dir: Option<&Path>, theme: &Theme) -> ExitCode {
    // 0. Contrato do Dia Zero (spec-209): --forge e --repo são um par.
    if args.forge.is_some() != args.repo.is_some() {
        eprintln!(
            "{}: ERR_START_PARAMS: --forge e --repo devem ser informados juntos (contrato do Dia Zero, docs/spec-209-contrato-start-dia-zero.md)",
            theme.red_bold("Erro GOST (Fase 2)")
        );
        return ExitCode::FAILURE;
    }

    // 1. Verifica se working tree está limpa
    let mut cmd_status = Command::new("git");
    cmd_status.args(["status", "--porcelain"]);
    if let Some(d) = dir {
        cmd_status.current_dir(d);
    }
    if let Ok(output) = cmd_status.output() {
        if !output.stdout.is_empty() {
            eprintln!(
                "{}: Working tree possui arquivos não comitados. Limpe ou dê stash antes de iniciar um novo ticket.",
                theme.red_bold("Erro GOST (Fase 2)")
            );
            return ExitCode::FAILURE;
        }
    }

    // 2. Busca informações do ticket no .antigravity/tickets.md ou na forja remota
    let root = dir.unwrap_or(Path::new("."));
    let tickets_path = root.join(".antigravity/tickets.md");
    let mut resolved_title: Option<String> = None;

    if tickets_path.is_file() {
        if let Ok(content) = fs::read_to_string(&tickets_path) {
            let marker = format!("## [#{}]", args.id);
            for line in content.lines() {
                if let Some(pos) = line.find(&marker) {
                    let after = line[pos + marker.len()..].trim();
                    if !after.is_empty() {
                        resolved_title = Some(after.to_string());
                        break;
                    }
                }
            }
        }
    }

    // 2b. Coordenadas da forja (spec-209): --forge/--repo explícitos têm
    // precedência; sem eles, detecta pelo remote origin.
    let forge_info: Option<crate::forges::RepoForgeInfo> = match (&args.forge, &args.repo) {
        (Some(host), Some(repo)) => {
            let parts: Vec<&str> = repo.split('/').filter(|s| !s.is_empty()).collect();
            if parts.len() != 2 {
                eprintln!(
                    "{}: ERR_START_PARAMS: --repo deve ser '<dono>/<nome>' (recebido: '{repo}'). Contrato: docs/spec-209-contrato-start-dia-zero.md",
                    theme.red_bold("Erro GOST (Fase 2)")
                );
                return ExitCode::FAILURE;
            }
            match crate::forges::forge_info_from_parts(host, parts[0], parts[1]) {
                Some(info) => Some(info),
                None => {
                    eprintln!(
                        "{}: ERR_START_PARAMS: não foi possível montar as coordenadas da forja a partir de --forge '{host}' e --repo '{repo}'.",
                        theme.red_bold("Erro GOST (Fase 2)")
                    );
                    return ExitCode::FAILURE;
                }
            }
        }
        _ => crate::git::GitRepo::open(dir)
            .ok()
            .and_then(|r| crate::forges::detect_forge_from_repo(&r).ok()),
    };

    // 2c. A resposta da forja governa quando ela responde: ticket fechado ou
    // inexistente é erro duro e distinto, mesmo com cache local presente.
    // Forja inacessível cai para o cache (uso interativo offline).
    let mut unreachable_note: Option<String> = None;
    let mut remote_title: Option<String> = None;
    if let Some(info) = &forge_info {
        let client = crate::forges::ForgeClient::new();
        match classify_ticket_lookup(client.fetch_single_issue(info, args.id)) {
            Ok(t) => remote_title = Some(t),
            Err(e)
                if e.starts_with("ERR_START_TICKET_NOT_FOUND")
                    || e.starts_with("ERR_START_TICKET_CLOSED") =>
            {
                eprintln!("{}: {}", theme.red_bold("Erro GOST (Fase 2)"), e);
                return ExitCode::FAILURE;
            }
            Err(e) => {
                eprintln!(
                    "{} Consulta remota à forja falhou para o Ticket #{}: {}",
                    theme.yellow("!"),
                    args.id,
                    e
                );
                unreachable_note = Some(e);
            }
        }
    }

    let ticket_title = match remote_title.or(resolved_title) {
        Some(t) => t,
        None => {
            let msg = unreachable_note.unwrap_or_else(|| {
                format!(
                    "ERR_START_FORGE_UNREACHABLE: nenhuma forja identificada (sem remote 'origin' e sem --forge/--repo) e o Ticket #{} não está no cache local .antigravity/tickets.md. Contrato: docs/spec-209-contrato-start-dia-zero.md",
                    args.id
                )
            });
            eprintln!("{}: {}", theme.red_bold("Erro GOST (Fase 2)"), msg);
            return ExitCode::FAILURE;
        }
    };

    let branch_name = canonical_branch_name(args.id, &ticket_title);
    let base_branch = args.base.as_deref().unwrap_or("main");

    println!(
        "{} [GOSPLAN DD-TDD] Ativando ciclo de trabalho para Ticket #{}",
        theme.gold_bold("★"),
        args.id
    );

    // 3. Verifica se a branch já existe localmente
    let mut cmd_branch_check = Command::new("git");
    cmd_branch_check.args(["rev-parse", "--verify", &branch_name]);
    if let Some(d) = dir {
        cmd_branch_check.current_dir(d);
    }
    let branch_exists = cmd_branch_check
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    // Idempotência (spec-209): se a branch do ticket já é a ativa, o ciclo já
    // está aberto — sucesso sem tocar em nada.
    let already_active = get_current_branch(dir)
        .map(|b| b == branch_name)
        .unwrap_or(false);

    // Repo vazio (Dia Zero): HEAD não nascida — não há commit base; a branch
    // nasce apenas como referência simbólica do HEAD.
    let head_unborn = {
        let mut cmd = Command::new("git");
        cmd.args(["rev-parse", "--verify", "HEAD"]);
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        !cmd.output().map(|o| o.status.success()).unwrap_or(false)
    };

    if already_active {
        println!(
            "  Ciclo já ativo nesta branch: {}",
            theme.cyan(&branch_name)
        );
        println!(
            "✓ {} Branch ativa configurada com sucesso!",
            theme.green("Fase 2 (Branch):")
        );
        println!(
            "  {} {}",
            theme.gold_bold("Próximo Passo Obrigatório:"),
            theme.cyan("Fase 3 (Doc/Spec): elabore a documentação em docs/ e README.md")
        );
        return ExitCode::SUCCESS;
    }

    let checkout_res = if branch_exists {
        println!("  Branch existente detectada: {}", theme.cyan(&branch_name));
        let mut cmd = Command::new("git");
        cmd.args(["checkout", &branch_name]);
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        cmd.status()
    } else if head_unborn {
        println!(
            "  Criando branch em repo vazio (HEAD não nascida): {}",
            theme.green(&branch_name)
        );
        let mut cmd = Command::new("git");
        cmd.args(["checkout", "-b", &branch_name]);
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        cmd.status()
    } else {
        println!(
            "  Criando nova branch de trabalho: {} (base: {})",
            theme.green(&branch_name),
            theme.dim(base_branch)
        );
        let mut cmd = Command::new("git");
        cmd.args(["checkout", "-b", &branch_name, base_branch]);
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        cmd.status()
    };

    match checkout_res {
        Ok(s) if s.success() => {
            println!(
                "✓ {} Branch ativa configurada com sucesso!",
                theme.green("Fase 2 (Branch):")
            );
            println!(
                "  {} {}",
                theme.gold_bold("Próximo Passo Obrigatório:"),
                theme.cyan("Fase 3 (Doc/Spec): elabore a documentação em docs/ e README.md")
            );
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!(
                "{}: Falha ao realizar checkout para branch '{}'",
                theme.red_bold("Erro"),
                branch_name
            );
            ExitCode::FAILURE
        }
    }
}

// ============================================================================
// Fase 7 obrigatória (ticket #208 — GOST §5.3/§7.2 via gost#52)
// ============================================================================

/// Arquivo de código de domínio: produção sob `src/` ou `lib/`, excluídos os
/// arquivos de teste (mesma heurística de caminhos da prova de vermelho).
pub fn is_domain_file(path: &str) -> bool {
    let p = path.replace('\\', "/");
    (p.starts_with("src/") || p.starts_with("lib/")) && !is_test_file_path(&p)
}

/// A fase 7 (mutação) é obrigatória quando o ticket é `fix` ou o diff da
/// branch toca código de domínio.
pub fn phase7_required(kind: &str, diff_files: &[&str]) -> bool {
    kind == "fix" || diff_files.iter().any(|f| is_domain_file(f))
}

/// Portão do fechamento (ph9): exige a fase 7 cumprida quando
/// [`phase7_required`]. Cumprida = histórico da branch contém commit `- ph7)`.
pub fn validate_phase7_before_close(
    kind: &str,
    diff_files: &[&str],
    log_messages: &[String],
) -> Result<(), String> {
    if !phase7_required(kind, diff_files) {
        return Ok(());
    }
    if log_messages.iter().any(|m| m.contains("- ph7)")) {
        return Ok(());
    }
    let motivo = if kind == "fix" {
        "o ticket é do tipo 'fix'".to_string()
    } else {
        let arquivos: Vec<&str> = diff_files
            .iter()
            .copied()
            .filter(|f| is_domain_file(f))
            .collect();
        format!("o diff toca código de domínio ({})", arquivos.join(", "))
    };
    Err(format!(
        "ERR_PHASE7_REQUIRED: a fase 7 (mutação) é obrigatória antes do fechamento porque {motivo} \
         (GOST §5.3/§7.2), mas nenhum commit '- ph7)' foi encontrado no histórico da branch. \
         Execute a fase 7 (testes de mutação do diff) e tente fechar novamente. \
         Spec: docs/spec-208-fase-7-obrigatoria-fix-dominio.md"
    ))
}

/// Arquivos do diff da branch contra a base, somados aos arquivos staged
/// (o commit de fechamento pode carregar arquivos de domínio).
fn branch_diff_files(dir: Option<&Path>) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for args in [
        vec!["diff", "--name-only", "main...HEAD"],
        vec!["diff", "--cached", "--name-only"],
    ] {
        let mut cmd = Command::new("git");
        cmd.args(&args).env("GIT_CONFIG_NOSYSTEM", "1");
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    let f = line.trim().to_string();
                    if !f.is_empty() && !files.contains(&f) {
                        files.push(f);
                    }
                }
            }
        }
    }
    files
}

/// Dispatches `cccp commit [summary]` in DD-TDD automated flow
pub fn handle_commit(cz: &CommitArgs, dir: Option<&Path>, theme: &Theme) -> Option<ExitCode> {
    let summary = cz.summary.as_ref().or(cz.message.as_ref())?;
    let branch = match get_current_branch(dir) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("{}: {}", theme.red_bold("Erro de Git"), e);
            return Some(ExitCode::FAILURE);
        }
    };

    let is_chore = is_chore_commit(cz);

    let (ticket_id, kind, _) = match infer_ticket_from_branch(&branch) {
        Some(t) => t,
        None => {
            if is_chore || cz.force {
                let formatted_msg =
                    if summary.starts_with("chore:") || summary.starts_with("chore(") {
                        summary.to_string()
                    } else if is_chore {
                        if let Some(scope) = &cz.scope {
                            format!("chore({}): {}", scope, summary)
                        } else {
                            format!("chore: {}", summary)
                        }
                    } else {
                        format_phase_commit(
                            cz.commit_type.as_deref().unwrap_or("chore"),
                            cz.scope.as_deref(),
                            summary,
                            0,
                            DdtddPhase::Ph5,
                        )
                    };

                println!(
                    "  Mensagem Canônica (Isento) : {}",
                    theme.yellow(&formatted_msg)
                );

                let commit_opts = CommitOptions {
                    all: cz.all,
                    sign: cz.sign,
                    no_sign: cz.no_sign,
                    dry_run: cz.dry_run,
                    force: cz.force,
                    dir: dir.map(|p| p.to_path_buf()),
                };
                return match execute_commit(&formatted_msg, &commit_opts, theme) {
                    Ok(0) => Some(ExitCode::SUCCESS),
                    Ok(c) => Some(ExitCode::from(c as u8)),
                    Err(e) => {
                        eprintln!("{}: {}", theme.red_bold("Erro"), e);
                        Some(ExitCode::FAILURE)
                    }
                };
            }
            if branch == "main" && cz.phase.is_none() {
                eprintln!(
                    "{}: Commits diretos na branch 'main' são estritamente proibidos pela norma GOST 2.0 (Regra GOST-04-B).",
                    theme.red_bold("Bloqueio de Governança GOST")
                );
                eprintln!(
                    "  Execute '{}' para abrir a branch de trabalho da issue.",
                    theme.cyan("cccp start <id>")
                );
                return Some(ExitCode::FAILURE);
            }
            return None;
        }
    };

    let log_messages = get_branch_recent_commit_messages(dir, "main");
    let msg_slices: Vec<&str> = log_messages.iter().map(|s| s.as_str()).collect();

    let phase = if let Some(ref p_str) = cz.phase {
        match parse_phase_arg(p_str) {
            Ok(p) => p,
            Err(err) => {
                eprintln!("{}: {}", theme.red_bold("Erro GOST"), err);
                return Some(ExitCode::FAILURE);
            }
        }
    } else {
        infer_next_phase_for_kind(&kind, &msg_slices)
    };

    println!(
        "{} [GOSPLAN DD-TDD] Dedução Automática de Ciclo:",
        theme.gold_bold("★")
    );
    println!(
        "  Ticket Identificado: #{}",
        theme.cyan(&ticket_id.to_string())
    );
    println!(
        "  Fase Reconhecida   : {} ({})",
        theme.green(&phase.to_string()),
        phase.description()
    );

    // Validação de Phase Guards no stage (desativada quando force = true ou chore)
    let mut staged_files: Vec<String> = Vec::new();
    if !cz.force && !is_chore {
        staged_files = match get_staged_files(dir) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("{}: {}", theme.red_bold("Erro"), e);
                return Some(ExitCode::FAILURE);
            }
        };
        let file_slices: Vec<&str> = staged_files.iter().map(|s| s.as_str()).collect();
        if let Err(guard_err) = validate_phase_guards(phase, &file_slices) {
            eprintln!("{}: {}", theme.red_bold("Trava de Fase Violada"), guard_err);
            return Some(ExitCode::FAILURE);
        }
    }

    // Portões da Prova de Vermelho (cccp#207): fase 4 executa a prova contra a
    // árvore anterior e registra o trailer; fase 5 confere o trailer e exige
    // os mesmos testes verdes na árvore atual.
    let mut red_proof_trailer: Option<String> = None;
    if !cz.force && !is_chore && !cz.dry_run {
        if phase == DdtddPhase::Ph4 {
            let diff_text = match get_staged_diff_text(dir) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("{}: {}", theme.red_bold("Erro"), e);
                    return Some(ExitCode::FAILURE);
                }
            };
            // Semântica por stack da spec-207 (forma em lunokhod#38;
            // precedência pelo conteúdo do ciclo em lunokhod#43/cccp#251):
            // a forma se decide pelas famílias de testes que o stage
            // carrega — Rust por nomes de #[test], shell por executáveis
            // sob tests/ — nunca pela raiz do repo. Sem nenhuma família, a
            // classificação por marcadores só nomeia a recusa.
            // Captura verificada (cccp#254): o diff só produz candidatos;
            // nome entra na prova quando o conteúdo staged do mesmo
            // arquivo o marca como teste de verdade — função ajudante
            // nomeada por cabeçalho de hunk nunca entra no registro.
            let staged_contents = staged_file_contents(dir, &staged_files);
            let rust_names = extract_verified_test_names_from_diff(&diff_text, &staged_contents);
            let shell_candidates: Vec<String> = extract_shell_test_paths_from_diff(&diff_text)
                .into_iter()
                .filter(|p| is_staged_executable(dir, p))
                .collect();
            // O conjunto da prova shell é o das suítes (spec-207,
            // cccp#267): executável que outra peça da árvore de testes
            // carrega é fixture — entra no worktree como suporte, mas
            // não é executado nem registrado.
            let shell_paths: Vec<String> = if shell_candidates.is_empty() {
                shell_candidates
            } else {
                let tree = indexed_test_tree_contents(dir);
                shell_proof_suites(&shell_candidates, &tree)
            };
            let proof_result = match decide_proof_form(rust_names.len(), shell_paths.len()) {
                Some(ProofForm::Rust) => {
                    println!(
                        "  Executando Prova de Vermelho contra a árvore anterior ({} teste(s))...",
                        rust_names.len()
                    );
                    execute_red_proof(dir, &rust_names, &staged_files)
                }
                Some(ProofForm::Shell) => {
                    println!(
                        "  Executando Prova de Vermelho (shell) contra a árvore anterior ({} teste(s))...",
                        shell_paths.len()
                    );
                    execute_red_proof_shell(dir, &shell_paths, &staged_files)
                }
                Some(ProofForm::Mixed) => {
                    println!(
                        "  Executando Prova de Vermelho (mista) contra a árvore anterior ({} teste(s) Rust + {} shell)...",
                        rust_names.len(),
                        shell_paths.len()
                    );
                    execute_red_proof_mixed(dir, &rust_names, &shell_paths, &staged_files)
                }
                None => match classify_project_stack(dir) {
                    ProjectStack::Unsupported(stack) => Err(format!(
                        "ERR_RED_PROOF_UNSUPPORTED: a stack detectada '{}' ainda não tem forma de prova de vermelho executável definida (suportadas: Rust e shell). Consulte docs/spec-207-prova-de-vermelho-fase-4.md.",
                        stack
                    )),
                    _ => Err(
                        "ERR_RED_PROOF_NO_TESTS: nenhum teste novo ou alterado foi identificado no stage. A fase 4 exige teste comprovadamente falho (docs/spec-207-prova-de-vermelho-fase-4.md)."
                            .to_string(),
                    ),
                },
            };
            match proof_result {
                Ok(ProofRun::Red(mut record)) => {
                    // A linhagem por conteúdo (cccp#276): a impressão
                    // digital do diff do stage é cunhada no trailer, no
                    // mesmo ato da prova — é ela que confere a prova
                    // depois que um rebase reescrever o commit ph4.
                    let staged_fp_diff = git_diff_text(dir, &["--cached"]);
                    record.fingerprint = Some(proof_diff_fingerprint(&staged_fp_diff));
                    println!(
                        "  {} Prova registrada: {} de {} teste(s) vermelhos na árvore anterior.",
                        theme.green("✓"),
                        record.failed.len(),
                        record.total
                    );
                    red_proof_trailer = Some(format_red_proof_trailer(&record));
                }
                Ok(ProofRun::BornGreen {
                    pre_sha,
                    total,
                    passed,
                }) => {
                    // Verde integral na árvore anterior: ou é a classe de
                    // isenção do gost#112 (aceite sobre comportamento já
                    // entregue), declarada na ph3 e reafirmada neste corpo —
                    // e a prova substituta é registrada —, ou é o teste que
                    // nasce verde e não prova nada (spec-207).
                    if aceite_class_declared(dir, cz.body.as_deref()) {
                        let record = AceiteProofRecord {
                            pre_sha,
                            total,
                            passed,
                        };
                        println!(
                            "  {} Classe de isenção do gost#112 reconhecida: prova substituta registrada ({} teste(s) verdes na árvore anterior, comportamento já entregue).",
                            theme.green("✓"),
                            record.total
                        );
                        red_proof_trailer = Some(format_aceite_proof_trailer(&record));
                    } else {
                        eprintln!(
                            "{}: ERR_RED_PROOF_BORN_GREEN: todos os {} teste(s) novo(s) já passam na árvore anterior ({}). Teste que nasce verde não prova nada — ajuste o teste para falhar antes da implementação. (Se o ciclo é aceite sobre comportamento já entregue, declare a classe do gost#112 no corpo dos commits da ph3 e da ph4: docs/spec-249-classe-aceite-comportamento-entregue.md.)",
                            theme.red_bold("Prova de Vermelho Barrada"),
                            total,
                            theme.cyan(&pre_sha)
                        );
                        return Some(ExitCode::FAILURE);
                    }
                }
                Err(e) => {
                    eprintln!("{}: {}", theme.red_bold("Prova de Vermelho Barrada"), e);
                    return Some(ExitCode::FAILURE);
                }
            }
        } else if phase == DdtddPhase::Ph5 {
            println!("  Conferindo Prova de Vermelho da fase 4...");
            match verify_phase5_green_gate(dir) {
                Ok(Phase5Proof::Red(record)) => {
                    println!(
                        "  {} Prova conferida: os {} teste(s) vermelhos da fase 4 estão verdes.",
                        theme.green("✓"),
                        record.failed.len()
                    );
                }
                Ok(Phase5Proof::Aceite(record)) => {
                    println!(
                        "  {} Prova substituta conferida (classe do gost#112): os {} teste(s) do roteiro de aceite estão verdes.",
                        theme.green("✓"),
                        record.passed.len()
                    );
                }
                Err(e) => {
                    eprintln!("{}: {}", theme.red_bold("Prova de Vermelho Barrada"), e);
                    return Some(ExitCode::FAILURE);
                }
            }
        }
    }

    let final_kind = cz.commit_type.as_deref().unwrap_or(&kind);
    let is_chore_branch = final_kind == "chore" || final_kind == "ci" || final_kind == "build";
    let mut formatted_msg = if is_chore_branch && cz.phase.is_none() {
        let scope_part = match cz.scope.as_deref() {
            Some(s) if !s.trim().is_empty() => format!("({})", s.trim()),
            _ => String::new(),
        };
        format!("{final_kind}{scope_part}: {summary} (ref #{ticket_id})")
    } else {
        format_phase_commit(final_kind, cz.scope.as_deref(), summary, ticket_id, phase)
    };
    // O corpo (--body) entra na mensagem entre o assunto e os trailers: é o
    // canal das declarações normativas no corpo (ex.: a declaração da classe
    // de isenção do gost#112, cccp#249). Sem --body, a mensagem não muda.
    if let Some(body) = &cz.body {
        let body = body.trim();
        if !body.is_empty() {
            formatted_msg = format!("{}\n\n{}", formatted_msg, body);
        }
    }
    if let Some(trailer) = &red_proof_trailer {
        formatted_msg = format!("{}\n\n{}", formatted_msg, trailer);
    }

    println!("  Mensagem Canônica  : {}", theme.yellow(&formatted_msg));

    let commit_opts = CommitOptions {
        all: cz.all,
        sign: cz.sign,
        no_sign: cz.no_sign,
        dry_run: cz.dry_run,
        force: cz.force,
        dir: dir.map(|p| p.to_path_buf()),
    };

    match execute_commit(&formatted_msg, &commit_opts, theme) {
        Ok(0) => {
            let next = match phase {
                DdtddPhase::Ph3 => {
                    "Fase 4 (Red Test) — adicione testes falhos antes da implementação"
                }
                DdtddPhase::Ph4 => "Fase 5 (Green Implement) — faça os testes passarem",
                DdtddPhase::Ph5 => "Fase 6 (Refactor) ou Fase 7 (Mutation Test)",
                DdtddPhase::Ph6 => "Fase 7 (Mutation Test) com 'cccp mutate'",
                DdtddPhase::Ph7 => "Fase 8 (Quality Gate) com 'cccp hygiene'",
                DdtddPhase::Ph8 => "Fase 9 (Close) com 'cccp close \"<resumo>\"'",
                DdtddPhase::Ph9 => {
                    "Integração via pull request na forja (merge exclusivo da forja)"
                }
            };
            println!("✓ Commit registrado com sucesso!");
            println!("  Próxima fase sugerida: {}", theme.cyan(next));
            Some(ExitCode::SUCCESS)
        }
        Ok(code) => Some(ExitCode::from(code as u8)),
        Err(err) => {
            eprintln!("{}: {}", theme.red_bold("Erro"), err);
            Some(ExitCode::FAILURE)
        }
    }
}

/// Dispatches `cccp close <summary> [--body <b>]`
pub fn handle_close(args: &CloseArgs, dir: Option<&Path>, theme: &Theme) -> ExitCode {
    let branch = match get_current_branch(dir) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("{}: {}", theme.red_bold("Erro de Git"), e);
            return ExitCode::FAILURE;
        }
    };

    let (ticket_id, kind, _) = match infer_ticket_from_branch(&branch) {
        Some(t) => t,
        None => {
            eprintln!(
                "{}: O comando 'cccp close' deve ser executado a partir de uma branch de trabalho vinculada a ticket (<tipo>/<id>-<slug>). Branch ativa: '{}'",
                theme.red_bold("Erro de Governança"),
                branch
            );
            return ExitCode::FAILURE;
        }
    };

    // Portão da fase 7 (ticket #208): fix ou diff em domínio exigem a mutação
    // cumprida antes do fechamento.
    {
        let diff_files = branch_diff_files(dir);
        let diff_refs: Vec<&str> = diff_files.iter().map(|s| s.as_str()).collect();
        let messages = get_branch_recent_commit_messages(dir, "main");
        if let Err(e) = validate_phase7_before_close(&kind, &diff_refs, &messages) {
            eprintln!("{}: {}", theme.red_bold("Fase 7 Barrada"), e);
            return ExitCode::FAILURE;
        }
    }

    let body = if let Some(ref b) = args.body {
        b.clone()
    } else {
        // Template padrão para edição
        let template = format!(
            "[Summary]:\nConclusão do atendimento do Ticket #{ticket_id}.\n\n[Solution]:\nImplementadas as alterações e validações requeridas conforme especificação.\n\n[Validation]:\nExecutados testes unitários, análise estática (-D warnings) e testes de regressão com sucesso.\n"
        );
        template
    };

    if let Err(val_err) = validate_resolution_report(&body) {
        eprintln!(
            "{}: {}\n\nO Laudo Textual da Fase 9 exige comprimento >= 80 caracteres e os cabeçalhos:\n  • [Summary]: (ou [Resumo]:)\n  • [Solution]: (ou [Solução]:)\n  • [Validation]: (ou [Validação]:)",
            theme.red_bold("Laudo Inválido"),
            val_err
        );
        return ExitCode::FAILURE;
    }

    let closing_subject = format_close_commit(&kind, None, &args.summary, ticket_id);
    let full_message = format!("{}\n\n{}", closing_subject, body.trim());

    println!(
        "{} [GOSPLAN DD-TDD] Finalizando ciclo e gerando Laudo de Fechamento (Fase 9):",
        theme.gold_bold("★")
    );
    println!("  Ticket : #{}", theme.cyan(&ticket_id.to_string()));
    println!("  Header : {}", theme.yellow(&closing_subject));

    let commit_opts = CommitOptions {
        all: false,
        sign: false,
        no_sign: false,
        dry_run: false,
        force: false,
        dir: dir.map(|p| p.to_path_buf()),
    };

    match execute_commit(&full_message, &commit_opts, theme) {
        Ok(0) => {
            println!("✓ Ticket #{} concluído com sucesso na branch!", ticket_id);
            println!(
                "  Faça o push da branch '{}' e integre pelo pull request na forja — merge é ato exclusivo da forja (cccp#212).",
                theme.cyan(&branch)
            );
            ExitCode::SUCCESS
        }
        Ok(code) => ExitCode::from(code as u8),
        Err(err) => {
            eprintln!("{}: {}", theme.red_bold("Erro"), err);
            ExitCode::FAILURE
        }
    }
}
