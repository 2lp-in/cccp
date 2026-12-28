//! Tests for the workspace-aware execution universe of the spec-207 red
//! proof (cccp#260).
//!
//! The Rust executor of the proof (`run_single_test`, shared by the
//! phase 4 proof and the phase 5 mirror — Red-Proof and Aceite-Proof)
//! must re-run each recorded test in the same universe where it was
//! registered: when the root `Cargo.toml` declares `[workspace]`, the run
//! is `cargo test --workspace -- <name>`; without `[workspace]` (single
//! package) it stays `cargo test -- <name>`. Without this, in a workspace
//! whose root is a package, plain `cargo test` only collects the root
//! package targets — member-crate tests never run and the phase 5 mirror
//! reports them still red forever (afara#4: 27 member tests; afara#5: 45).
//!
//! Unit level: the pure manifest detection and argument building. Cycle
//! level: the compiled binary drives fixture workspace repositories
//! through ph4/ph5.

use cccp::ddtdd::{cargo_test_filter_args, manifest_declares_workspace};
use std::fs;
use std::path::Path;
use std::process::Command;

// ---------- Detecção determinística pelo manifesto da raiz ----------

#[test]
fn test_manifest_package_plus_workspace_declares_workspace() {
    let text = "[package]\nname = \"raiz\"\nversion = \"0.1.0\"\n\n[workspace]\nmembers = [\"crates/membro\"]\n";
    assert!(manifest_declares_workspace(text));
}

#[test]
fn test_manifest_virtual_workspace_declares_workspace() {
    let text = "[workspace]\nmembers = [\"crates/membro\"]\nresolver = \"2\"\n";
    assert!(manifest_declares_workspace(text));
}

#[test]
fn test_manifest_workspace_dependencies_implies_workspace() {
    // [workspace.dependencies] só existe sob a tabela [workspace]: o
    // manifesto é raiz de workspace ainda que a tabela não tenha header
    // próprio no texto.
    let text = "[package]\nname = \"raiz\"\nversion = \"0.1.0\"\n\n[workspace.dependencies]\nserde = \"1\"\n";
    assert!(manifest_declares_workspace(text));
}

#[test]
fn test_manifest_single_package_is_not_workspace() {
    let text = "[package]\nname = \"solo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
    assert!(!manifest_declares_workspace(text));
}

#[test]
fn test_manifest_member_pointer_is_not_workspace() {
    // `workspace = \"..\"` sob [package] é o ponteiro de um membro para o
    // workspace pai — não é a tabela [workspace] da raiz.
    let text = "[package]\nname = \"membro\"\nversion = \"0.1.0\"\nworkspace = \"..\"\n";
    assert!(!manifest_declares_workspace(text));
}

#[test]
fn test_manifest_workspace_non_table_value_is_not_workspace() {
    // A chave de topo precisa ser a TABELA [workspace]; um valor escalar
    // homônimo não declara workspace nenhum.
    let text = "workspace = \"raiz\"\n";
    assert!(!manifest_declares_workspace(text));
}

#[test]
fn test_manifest_garbage_or_empty_is_not_workspace() {
    assert!(!manifest_declares_workspace(""));
    assert!(!manifest_declares_workspace("isto não é toml [["));
    assert!(!manifest_declares_workspace("[dependencies]\nserde = \"1\"\n"));
}

// ---------- Universo da execução: argumentos do cargo ----------

#[test]
fn test_args_workspace_cover_the_whole_workspace() {
    assert_eq!(
        cargo_test_filter_args(true, "test_dobro"),
        vec!["test", "--workspace", "--", "test_dobro"]
    );
}

#[test]
fn test_args_single_package_unchanged() {
    assert_eq!(
        cargo_test_filter_args(false, "test_dobro"),
        vec!["test", "--", "test_dobro"]
    );
}

// ---------- Fixtures de workspace dirigidos pelo binário ----------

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

/// Fixture: workspace cuja raiz é um pacote (`raiz`) com um crate membro
/// (`crates/membro`), na branch de ticket com a ph3 gravada — a
/// miniatura do repo do afara#4/#5. Retorna o SHA da ph3.
fn workspace_fixture(tag: &str) -> (tempfile::TempDir, String) {
    let tmp = tempfile::TempDir::with_prefix(format!("cccp_ws_{}_", tag)).expect("tempdir");
    let dir = tmp.path();
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test Comrade"]);
    git(dir, &["config", "user.email", "comrade@gosplan.su"]);
    write_file(
        dir,
        "Cargo.toml",
        "[package]\nname = \"raiz\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\nmembers = [\"crates/membro\"]\n",
    );
    write_file(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    );
    write_file(
        dir,
        "crates/membro/Cargo.toml",
        "[package]\nname = \"membro\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write_file(
        dir,
        "crates/membro/src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    );
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-prova-workspace"]);
    write_file(dir, "docs/spec.md", "# Spec do ciclo workspace\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec do ciclo workspace"]);
    assert!(ok, "ph3 deve avançar: {}", out);
    let ph3_sha = git(dir, &["rev-parse", "HEAD"]);
    (tmp, ph3_sha)
}

#[test]
fn test_workspace_member_red_then_green_advances() {
    let (tmp, _ph3_sha) = workspace_fixture("membro");
    let dir = tmp.path();

    // ph4: teste novo no crate membro, contra API que ainda não existe.
    // O registro é legítimo: o teste é vermelho na árvore anterior.
    write_file(
        dir,
        "crates/membro/tests/dobro_test.rs",
        "#[test]\nfn test_dobro_membro() {\n    assert_eq!(membro::dobro(3), 6);\n}\n",
    );
    git(dir, &["add", "crates/membro/tests/dobro_test.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "teste do dobro no membro"]);
    assert!(
        ok,
        "ph4 com teste de membro vermelho deve avançar: {}",
        out
    );
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("failed=test_dobro_membro"),
        "trailer deve listar o teste do membro: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains("tests=1"),
        "trailer deve contar só o teste do ciclo: {}",
        ph4_msg
    );

    // ph5 ainda vermelha (mudança alheia, membro sem a implementação):
    // barrada nomeando o teste do membro.
    write_file(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\n// parcial\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementacao parcial"]);
    assert!(!ok, "ph5 com membro ainda vermelho deve barrar: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_STILL_RED"),
        "saída deve nomear o erro: {}",
        out
    );
    assert!(
        out.contains("test_dobro_membro"),
        "o erro deve nomear o teste do membro: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
    git(dir, &["reset", "-q"]);
    git(dir, &["checkout", "--", "src/lib.rs"]);

    // ph5 verde: a implementação pousa no membro e o espelho a enxerga
    // via --workspace. Sem a correção, este passo barra para sempre: o
    // cargo test puro na raiz-pacote nunca coleta o teste do membro.
    write_file(
        dir,
        "crates/membro/src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn dobro(x: i32) -> i32 {\n    x * 2\n}\n",
    );
    git(dir, &["add", "crates/membro/src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa o dobro no membro"]);
    assert!(
        ok,
        "ph5 com membro verde via workspace deve avançar: {}",
        out
    );
    assert_ne!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}

#[test]
fn test_workspace_member_still_red_bars_ph5() {
    let (tmp, _ph3_sha) = workspace_fixture("ainda-vermelho");
    let dir = tmp.path();

    // Teste do membro que compila mas nasce vermelho por asserção.
    write_file(
        dir,
        "crates/membro/tests/soma_test.rs",
        "#[test]\nfn test_soma_membro() {\n    assert_eq!(membro::somar(2, 2), 5);\n}\n",
    );
    git(dir, &["add", "crates/membro/tests/soma_test.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "teste da soma no membro"]);
    assert!(ok, "ph4 deve avançar com o vermelho do membro: {}", out);
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);

    // ph5 sem corrigir o membro: a guarda continua guardando — o
    // --workspace não vira aprovação vazia.
    write_file(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\n// mexeu só na raiz\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "sem corrigir o membro"]);
    assert!(
        !ok,
        "ph5 com membro ainda vermelho deve barrar: {}",
        out
    );
    assert!(
        out.contains("ERR_RED_PROOF_STILL_RED"),
        "saída deve nomear o erro: {}",
        out
    );
    assert!(
        out.contains("test_soma_membro"),
        "o erro deve nomear o teste que segue vermelho: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}

#[test]
fn test_workspace_root_package_test_also_proven() {
    let (tmp, _ph3_sha) = workspace_fixture("raiz");
    let dir = tmp.path();

    // O universo --workspace inclui o pacote raiz: um teste dele,
    // registrado na ph4, também é provado nos dois lados — a correção
    // não pode trocar "só a raiz" por "só os membros".
    write_file(
        dir,
        "tests/dobro_raiz_test.rs",
        "#[test]\nfn test_dobro_raiz() {\n    assert_eq!(raiz::dobro(4), 8);\n}\n",
    );
    git(dir, &["add", "tests/dobro_raiz_test.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "teste do dobro na raiz"]);
    assert!(ok, "ph4 com teste da raiz deve avançar: {}", out);
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("failed=test_dobro_raiz"),
        "trailer deve listar o teste da raiz: {}",
        ph4_msg
    );

    write_file(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn dobro(x: i32) -> i32 {\n    x * 2\n}\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa o dobro na raiz"]);
    assert!(
        ok,
        "ph5 com teste da raiz verde no workspace deve avançar: {}",
        out
    );
    assert_ne!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}

/// Fixture: workspace virtual — a raiz só declara `[workspace]`, sem
/// pacote próprio; o único crate é o membro.
fn virtual_workspace_fixture(tag: &str) -> (tempfile::TempDir, String) {
    let tmp = tempfile::TempDir::with_prefix(format!("cccp_wsv_{}_", tag)).expect("tempdir");
    let dir = tmp.path();
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test Comrade"]);
    git(dir, &["config", "user.email", "comrade@gosplan.su"]);
    write_file(
        dir,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/membro\"]\nresolver = \"2\"\n",
    );
    write_file(
        dir,
        "crates/membro/Cargo.toml",
        "[package]\nname = \"membro\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write_file(
        dir,
        "crates/membro/src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    );
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-prova-workspace-virtual"]);
    write_file(dir, "docs/spec.md", "# Spec do ciclo workspace virtual\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec do ciclo virtual"]);
    assert!(ok, "ph3 deve avançar: {}", out);
    let ph3_sha = git(dir, &["rev-parse", "HEAD"]);
    (tmp, ph3_sha)
}

#[test]
fn test_virtual_workspace_member_cycle_advances() {
    let (tmp, _ph3_sha) = virtual_workspace_fixture("virtual");
    let dir = tmp.path();

    write_file(
        dir,
        "crates/membro/tests/dobro_test.rs",
        "#[test]\nfn test_dobro_membro() {\n    assert_eq!(membro::dobro(3), 6);\n}\n",
    );
    git(dir, &["add", "crates/membro/tests/dobro_test.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "teste do dobro no membro"]);
    assert!(
        ok,
        "ph4 no workspace virtual deve avançar: {}",
        out
    );
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("failed=test_dobro_membro"),
        "trailer deve listar o teste do membro: {}",
        ph4_msg
    );

    write_file(
        dir,
        "crates/membro/src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn dobro(x: i32) -> i32 {\n    x * 2\n}\n",
    );
    git(dir, &["add", "crates/membro/src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa o dobro no membro"]);
    assert!(
        ok,
        "ph5 no workspace virtual com membro verde deve avançar: {}",
        out
    );
    assert_ne!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}
