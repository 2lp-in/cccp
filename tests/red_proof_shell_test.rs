//! Tests for the shell form of the Phase 4 Red Proof (cccp#236, spec-207
//! per-stack semantics defined in lunokhod#38).
//!
//! Unit level: deterministic stack detection, shell test path extraction
//! from the staged diff, git index mode parsing and direct script
//! execution. Cycle level: the compiled binary drives a fixture shell
//! repository through ph4/ph5 — failing suite advances with the trailer,
//! born-green suite is barred, no tests is a named refusal, still-red
//! suite is barred at ph5 naming the path, and an unsupported stack is
//! refused naming the stack.

use cccp::ddtdd::{
    detect_stack_from_markers, extract_shell_test_paths_from_diff, is_executable_mode,
    is_shell_test_name, parse_index_mode, run_shell_test, ProjectStack,
};
use std::fs;
use std::path::Path;
use std::process::Command;

// ---------- Detecção determinística de stack ----------

#[test]
fn test_detect_stack_cargo_toml_wins_over_shell_tests() {
    assert_eq!(
        detect_stack_from_markers(true, true, Some("node")),
        ProjectStack::Rust,
        "Cargo.toml na raiz decide por Rust mesmo com scripts sob tests/"
    );
}

#[test]
fn test_detect_stack_shell_without_cargo_with_executable_tests() {
    assert_eq!(
        detect_stack_from_markers(false, true, None),
        ProjectStack::Shell
    );
}

#[test]
fn test_detect_stack_cargo_wins_even_without_shell_tests() {
    assert_eq!(
        detect_stack_from_markers(true, false, None),
        ProjectStack::Rust
    );
}

#[test]
fn test_detect_stack_shell_wins_over_other_stack_marker() {
    assert_eq!(
        detect_stack_from_markers(false, true, Some("node")),
        ProjectStack::Shell,
        "sem Cargo.toml, executáveis sob tests/ definem shell mesmo com marcador de outra stack"
    );
}

#[test]
fn test_detect_stack_unsupported_names_detected_stack() {
    assert_eq!(
        detect_stack_from_markers(false, false, Some("node")),
        ProjectStack::Unsupported("node".to_string())
    );
    assert_eq!(
        detect_stack_from_markers(false, false, None),
        ProjectStack::Unsupported("desconhecida".to_string())
    );
}

// ---------- Extração de testes shell do diff ----------

#[test]
fn test_extract_shell_paths_from_added_and_modified_files() {
    let diff = "\
diff --git a/tests/contrato.sh b/tests/contrato.sh
new file mode 100755
--- /dev/null
+++ b/tests/contrato.sh
@@ -0,0 +1,2 @@
+#!/bin/sh
+exit 1
diff --git a/tests/smoke.sh b/tests/smoke.sh
--- a/tests/smoke.sh
+++ b/tests/smoke.sh
@@ -1,1 +1,1 @@
-exit 0
+exit 1
";
    let paths = extract_shell_test_paths_from_diff(diff);
    assert_eq!(
        paths,
        vec![
            "tests/contrato.sh".to_string(),
            "tests/smoke.sh".to_string()
        ]
    );
}

#[test]
fn test_extract_shell_paths_ignores_outside_tests_and_deletions() {
    let diff = "\
diff --git a/src/lib.sh b/src/lib.sh
--- a/src/lib.sh
+++ b/src/lib.sh
@@ -1,1 +1,1 @@
-a
+b
diff --git a/tests/velho.sh b/tests/velho.sh
deleted file mode 100755
--- a/tests/velho.sh
+++ /dev/null
@@ -1,1 +0,0 @@
-exit 1
";
    let paths = extract_shell_test_paths_from_diff(diff);
    assert!(
        paths.is_empty(),
        "fora de tests/ e remoções não são testes novos/alterados: {:?}",
        paths
    );
}

#[test]
fn test_extract_shell_paths_nested_and_deduped() {
    let diff = "\
diff --git a/tests/e2e/contrato.sh b/tests/e2e/contrato.sh
--- a/tests/e2e/contrato.sh
+++ b/tests/e2e/contrato.sh
@@ -1,1 +1,1 @@
-a
+b
@@ -5,1 +5,1 @@
-c
+d
";
    let paths = extract_shell_test_paths_from_diff(diff);
    assert_eq!(paths, vec!["tests/e2e/contrato.sh".to_string()]);
}

// ---------- Modo executável no índice git ----------

#[test]
fn test_index_mode_parsing_and_executable_check() {
    let (mode, path) = parse_index_mode("100755 abc123 0\ttests/contrato.sh")
        .expect("linha de ls-files -s deve ser legível");
    assert_eq!(mode, "100755");
    assert_eq!(path, "tests/contrato.sh");
    assert!(is_executable_mode("100755"));
    assert!(!is_executable_mode("100644"));
    assert!(parse_index_mode("linha invalida").is_none());
}

// ---------- Nome de teste shell (forma do trailer) ----------

#[test]
fn test_is_shell_test_name() {
    assert!(is_shell_test_name("tests/contrato.sh"));
    assert!(is_shell_test_name("tests/e2e/contrato.sh"));
    assert!(!is_shell_test_name("test_dobro"));
    assert!(!is_shell_test_name("src/contrato.sh"));
}

// ---------- Execução direta de script ----------

#[test]
fn test_run_shell_test_exit_codes() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path();
    fs::create_dir_all(dir.join("tests")).expect("criar tests/");
    write_script(dir, "tests/ok.sh", "#!/bin/sh\nexit 0\n");
    write_script(dir, "tests/falha.sh", "#!/bin/sh\nexit 3\n");
    assert!(run_shell_test(dir, "tests/ok.sh"), "saída 0 é verde");
    assert!(
        !run_shell_test(dir, "tests/falha.sh"),
        "saída ≠ 0 é vermelho"
    );
    assert!(
        !run_shell_test(dir, "tests/inexistente.sh"),
        "script ausente não prova verde"
    );
}

#[cfg(unix)]
fn write_script(dir: &Path, rel: &str, content: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("criar diretório pai");
    }
    fs::write(&path, content).expect("escrever script");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod +x");
}

#[cfg(not(unix))]
fn write_script(dir: &Path, rel: &str, content: &str) {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("criar diretório pai");
    }
    fs::write(&path, content).expect("escrever script");
}

// ---------- Ciclo dirigido pelo binário (fixture shell) ----------

fn cccp_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cccp"))
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git falhou ao executar");
    assert!(
        out.status.success(),
        "git {:?} falhou: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn cccp(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = cccp_bin()
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("cccp falhou ao executar");
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.success(), text)
}

fn write_file(dir: &Path, rel: &str, content: &str) {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("criar diretório pai");
    }
    fs::write(&path, content).expect("escrever arquivo");
}

/// Fixture: repositório shell mínimo (sem Cargo.toml) na branch de ticket,
/// com o commit inicial e a ph3 já gravada. Retorna o SHA da ph3.
fn shell_fixture(tag: &str) -> (tempfile::TempDir, String) {
    let tmp = tempfile::TempDir::with_prefix(format!("cccp_shell_{}_", tag)).expect("tempdir");
    let dir = tmp.path();
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test Comrade"]);
    git(dir, &["config", "user.email", "comrade@gosplan.su"]);
    write_file(dir, "app.sh", "#!/bin/sh\necho app\n");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-prova-shell"]);
    write_file(dir, "docs/spec.md", "# Spec do ciclo shell\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec do ciclo shell"]);
    assert!(ok, "ph3 deve avançar: {}", out);
    let ph3_sha = git(dir, &["rev-parse", "HEAD"]);
    (tmp, ph3_sha)
}

#[test]
fn test_shell_cycle_advances_red_then_green() {
    let (tmp, ph3_sha) = shell_fixture("ciclo");
    let dir = tmp.path();

    // ph4: suíte nova executável que falha → avança com trailer.
    write_script(dir, "tests/contrato.sh", "#!/bin/sh\nexit 1\n");
    git(dir, &["add", "tests/contrato.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "suite de contrato"]);
    assert!(ok, "ph4 com suíte vermelha deve avançar: {}", out);
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);
    assert_ne!(ph4_sha, ph3_sha);
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("Red-Proof:"),
        "commit ph4 deve carregar o trailer: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains("failed=tests/contrato.sh"),
        "trailer deve listar o caminho vermelho: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains(&format!("pre={}", &ph3_sha[..12])),
        "trailer deve apontar a árvore anterior: {}",
        ph4_msg
    );

    // ph5 ainda vermelha: a suíte segue saindo ≠ 0 → barrada nomeando o caminho.
    write_file(dir, "app.sh", "#!/bin/sh\necho app v2\n");
    git(dir, &["add", "app.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementacao parcial"]);
    assert!(!ok, "ph5 com suíte ainda vermelha deve barrar: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_STILL_RED"),
        "saída deve nomear o erro: {}",
        out
    );
    assert!(
        out.contains("tests/contrato.sh"),
        "o erro deve nomear a suíte que falha: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
    git(dir, &["reset", "-q"]);
    git(dir, &["checkout", "--", "app.sh"]);

    // ph5 verde: a suíte corrigida sai 0 → avança.
    write_script(dir, "tests/contrato.sh", "#!/bin/sh\nexit 0\n");
    write_file(dir, "app.sh", "#!/bin/sh\necho app v2\n");
    git(dir, &["add", "tests/contrato.sh", "app.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa o contrato"]);
    assert!(ok, "ph5 com suíte verde deve avançar: {}", out);
    assert_ne!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}

#[test]
fn test_shell_cycle_bars_born_green_suite() {
    let (tmp, ph3_sha) = shell_fixture("verde");
    let dir = tmp.path();
    write_script(dir, "tests/smoke.sh", "#!/bin/sh\nexit 0\n");
    git(dir, &["add", "tests/smoke.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "suite que nasce verde"]);
    assert!(!ok, "ph4 com suíte verde deve ser barrado: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_BORN_GREEN"),
        "saída deve nomear o erro: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph3_sha);
}

#[test]
fn test_shell_cycle_bars_ph4_without_tests() {
    let (tmp, ph3_sha) = shell_fixture("semtestes");
    let dir = tmp.path();
    // Projeto shell (suíte executável já existe na árvore), mas a ph4 não
    // traz teste nenhum novo/alterado.
    write_script(dir, "tests/base.sh", "#!/bin/sh\nexit 0\n");
    git(dir, &["add", "tests/base.sh"]);
    git(dir, &["commit", "-m", "test: suite base do fixture"]);
    let head_before = git(dir, &["rev-parse", "HEAD"]);
    let _ = ph3_sha;
    write_file(dir, "app.sh", "#!/bin/sh\necho mudanca sem teste\n");
    git(dir, &["add", "app.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "mudanca sem teste"]);
    assert!(!ok, "ph4 sem testes deve ser barrado: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_NO_TESTS"),
        "saída deve nomear o erro: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), head_before);
}

#[test]
fn test_unsupported_stack_refused_naming_stack() {
    let tmp = tempfile::TempDir::with_prefix("cccp_shell_node_").expect("tempdir");
    let dir = tmp.path();
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test Comrade"]);
    git(dir, &["config", "user.email", "comrade@gosplan.su"]);
    write_file(dir, "package.json", "{ \"name\": \"fixture\" }\n");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-prova-node"]);
    write_file(dir, "docs/spec.md", "# Spec\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec"]);
    assert!(ok, "ph3 deve avançar: {}", out);
    write_file(dir, "index.js", "console.log('oi');\n");
    git(dir, &["add", "index.js"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "codigo sem prova"]);
    assert!(!ok, "ph4 em stack não suportada deve ser barrado: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_UNSUPPORTED"),
        "saída deve nomear o erro: {}",
        out
    );
    assert!(
        out.contains("node"),
        "a recusa deve nomear a stack detectada: {}",
        out
    );
}
