//! Tests for the content-based precedence of the spec-207 red proof
//! (cccp#251, form defined in lunokhod#43).
//!
//! The guard decides the proof form from the CONTENT of the cycle — the
//! new/changed tests in the phase 4 stage — not from the repository root:
//! a hybrid repo (root Cargo.toml + shell suites under tests/) proves a
//! shell-only stage in the shell form, a Rust-only stage in the Rust form,
//! and a stage with both families in the mixed form (each family proven
//! on its own path, one trailer).
//!
//! Unit level: the pure form decision. Cycle level: the compiled binary
//! drives a fixture hybrid repository through ph4/ph5.

use cccp::ddtdd::{decide_proof_form, ProofForm};
use std::fs;
use std::path::Path;
use std::process::Command;

// ---------- Decisão da forma pelo conteúdo do ciclo ----------

#[test]
fn test_decide_form_rust_only_stage_is_rust() {
    assert_eq!(decide_proof_form(2, 0), Some(ProofForm::Rust));
    assert_eq!(decide_proof_form(1, 0), Some(ProofForm::Rust));
}

#[test]
fn test_decide_form_shell_only_stage_is_shell() {
    assert_eq!(decide_proof_form(0, 1), Some(ProofForm::Shell));
    assert_eq!(decide_proof_form(0, 3), Some(ProofForm::Shell));
}

#[test]
fn test_decide_form_both_families_is_mixed() {
    assert_eq!(decide_proof_form(1, 1), Some(ProofForm::Mixed));
    assert_eq!(decide_proof_form(4, 2), Some(ProofForm::Mixed));
}

#[test]
fn test_decide_form_no_family_is_none() {
    assert_eq!(decide_proof_form(0, 0), None);
}

// ---------- Fixture híbrido dirigido pelo binário ----------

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

#[cfg(unix)]
fn write_script(dir: &Path, rel: &str, content: &str) {
    use std::os::unix::fs::PermissionsExt;
    write_file(dir, rel, content);
    fs::set_permissions(dir.join(rel), fs::Permissions::from_mode(0o755)).expect("chmod +x");
}

#[cfg(not(unix))]
fn write_script(dir: &Path, rel: &str, content: &str) {
    write_file(dir, rel, content);
}

/// Fixture: repositório híbrido mínimo — Cargo.toml na raiz (crate Rust)
/// E suítes shell sob tests/ — na branch de ticket, com a ph3 gravada.
/// Retorna o SHA da ph3.
fn hybrid_fixture(tag: &str) -> (tempfile::TempDir, String) {
    let tmp = tempfile::TempDir::with_prefix(format!("cccp_hibrido_{}_", tag)).expect("tempdir");
    let dir = tmp.path();
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test Comrade"]);
    git(dir, &["config", "user.email", "comrade@gosplan.su"]);
    write_file(
        dir,
        "Cargo.toml",
        "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write_file(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    );
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-prova-hibrida"]);
    write_file(dir, "docs/spec.md", "# Spec do ciclo híbrido\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec do ciclo hibrido"]);
    assert!(ok, "ph3 deve avançar: {}", out);
    let ph3_sha = git(dir, &["rev-parse", "HEAD"]);
    (tmp, ph3_sha)
}

#[test]
fn test_hybrid_shell_only_cycle_advances_red_then_green() {
    let (tmp, ph3_sha) = hybrid_fixture("shell");
    let dir = tmp.path();

    // ph4 só com suíte shell executável falhando, com Cargo.toml na raiz:
    // a forma é a shell (conteúdo do ciclo), não a Rust (raiz).
    write_script(dir, "tests/contrato.sh", "#!/bin/sh\nexit 1\n");
    git(dir, &["add", "tests/contrato.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "suite de contrato shell"]);
    assert!(
        ok,
        "ph4 híbrida só-shell com suíte vermelha deve avançar: {}",
        out
    );
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);
    assert_ne!(ph4_sha, ph3_sha);
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("failed=tests/contrato.sh"),
        "trailer deve listar o caminho vermelho: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains("tests=1"),
        "trailer deve contar só a família do ciclo: {}",
        ph4_msg
    );

    // ph5 ainda vermelha → barrada nomeando o caminho (espelho shell no
    // híbrido: o caminho nunca vira filtro de cargo).
    write_file(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\n// parcial\n",
    );
    git(dir, &["add", "src/lib.rs"]);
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
    git(dir, &["checkout", "--", "src/lib.rs"]);

    // ph5 verde: a suíte corrigida sai 0 → avança. Com a precedência pela
    // raiz, este passo barraria: o caminho iria ao cargo como filtro e
    // nunca provaria verde.
    write_script(dir, "tests/contrato.sh", "#!/bin/sh\nexit 0\n");
    git(dir, &["add", "tests/contrato.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa o contrato"]);
    assert!(ok, "ph5 híbrida com suíte verde deve avançar: {}", out);
    assert_ne!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}

#[test]
fn test_hybrid_shell_only_born_green_bars_born_green() {
    let (tmp, ph3_sha) = hybrid_fixture("verde");
    let dir = tmp.path();
    // Suíte shell que já nasce verde num repo híbrido: a recusa é a de
    // nascido-verde da forma shell — não ERR_RED_PROOF_NO_TESTS (que é o
    // que a precedência pela raiz responde, ao cair na forma Rust).
    write_script(dir, "tests/smoke.sh", "#!/bin/sh\nexit 0\n");
    git(dir, &["add", "tests/smoke.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "suite que nasce verde"]);
    assert!(!ok, "ph4 com suíte verde deve ser barrado: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_BORN_GREEN"),
        "saída deve nomear o nascido-verde: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph3_sha);
}

#[test]
fn test_hybrid_rust_only_stage_uses_rust_form() {
    let (tmp, _ph3_sha) = hybrid_fixture("rust");
    let dir = tmp.path();

    // Uma suíte shell executável já commitada (fora do stage) não desvia
    // um ciclo Rust: quem decide é o conteúdo do stage.
    write_script(dir, "tests/base.sh", "#!/bin/sh\nexit 0\n");
    git(dir, &["add", "tests/base.sh"]);
    git(dir, &["commit", "-m", "test: suite shell base do fixture"]);

    write_file(
        dir,
        "tests/dobro_test.rs",
        "#[test]\nfn test_dobro() {\n    assert_eq!(fixture::dobro(3), 6);\n}\n",
    );
    git(dir, &["add", "tests/dobro_test.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "teste do dobro"]);
    assert!(
        ok,
        "ph4 híbrida só-Rust deve avançar pela forma Rust: {}",
        out
    );
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("failed=test_dobro"),
        "trailer deve listar o teste Rust vermelho: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains("tests=1"),
        "a suíte shell fora do stage não entra na prova: {}",
        ph4_msg
    );
}

#[test]
fn test_mixed_cycle_proves_each_family_on_its_path() {
    let (tmp, _ph3_sha) = hybrid_fixture("misto");
    let dir = tmp.path();

    // ph4 mista: teste Rust vermelho (API inexistente) + suíte shell
    // falhando → avança com trailer único somando as famílias.
    write_file(
        dir,
        "tests/dobro_test.rs",
        "#[test]\nfn test_dobro() {\n    assert_eq!(fixture::dobro(3), 6);\n}\n",
    );
    write_script(dir, "tests/contrato.sh", "#!/bin/sh\nexit 1\n");
    git(dir, &["add", "tests/dobro_test.rs", "tests/contrato.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "prova mista"]);
    assert!(
        ok,
        "ph4 mista com as duas famílias vermelhas deve avançar: {}",
        out
    );
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("tests=2"),
        "trailer deve somar as duas famílias: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains("test_dobro"),
        "trailer deve listar o vermelho Rust: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains("tests/contrato.sh"),
        "trailer deve listar o vermelho shell: {}",
        ph4_msg
    );

    // ph5: implementar o dobro e corrigir a suíte → cada família confere
    // verde no seu caminho e o ciclo avança.
    write_file(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn dobro(x: i32) -> i32 {\n    x * 2\n}\n",
    );
    write_script(dir, "tests/contrato.sh", "#!/bin/sh\nexit 0\n");
    git(dir, &["add", "src/lib.rs", "tests/contrato.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa as duas familias"]);
    assert!(ok, "ph5 mista verde deve avançar: {}", out);
    assert_ne!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}

#[test]
fn test_hybrid_ph4_without_any_family_bars_no_tests() {
    let (tmp, ph3_sha) = hybrid_fixture("semtestes");
    let dir = tmp.path();
    // Stage sem nenhuma família (só código de produção) num repo híbrido:
    // a recusa é ERR_RED_PROOF_NO_TESTS — a classificação pela raiz não
    // transforma a ausência de prova em forma Rust vazada.
    write_file(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn dobro(x: i32) -> i32 {\n    x * 2\n}\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "mudanca sem teste"]);
    assert!(!ok, "ph4 sem testes deve ser barrado: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_NO_TESTS"),
        "saída deve nomear o erro: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph3_sha);
}

#[test]
fn test_mixed_ph5_bars_while_shell_family_still_red() {
    let (tmp, _ph3_sha) = hybrid_fixture("misto-parcial");
    let dir = tmp.path();

    write_file(
        dir,
        "tests/dobro_test.rs",
        "#[test]\nfn test_dobro() {\n    assert_eq!(fixture::dobro(3), 6);\n}\n",
    );
    write_script(dir, "tests/contrato.sh", "#!/bin/sh\nexit 1\n");
    git(dir, &["add", "tests/dobro_test.rs", "tests/contrato.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "prova mista"]);
    assert!(ok, "ph4 mista deve avançar: {}", out);
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);

    // ph5 só com a família Rust verde: o espelho por nome roda a suíte
    // shell pelo caminho, ela segue vermelha → STILL_RED nomeando o
    // caminho (e não o nome Rust, já verde).
    write_file(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn dobro(x: i32) -> i32 {\n    x * 2\n}\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "so a familia rust"]);
    assert!(
        !ok,
        "ph5 com família shell ainda vermelha deve barrar: {}",
        out
    );
    assert!(
        out.contains("ERR_RED_PROOF_STILL_RED"),
        "saída deve nomear o erro: {}",
        out
    );
    assert!(
        out.contains("tests/contrato.sh"),
        "o erro deve nomear a suíte que segue vermelha: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}

#[test]
fn test_mixed_cycle_bars_family_born_green() {
    let (tmp, ph3_sha) = hybrid_fixture("misto-verde");
    let dir = tmp.path();

    // Família Rust vermelha + família shell inteira verde: a vermelhidão
    // de uma família não cobre o nascido-verde da outra.
    write_file(
        dir,
        "tests/dobro_test.rs",
        "#[test]\nfn test_dobro() {\n    assert_eq!(fixture::dobro(3), 6);\n}\n",
    );
    write_script(dir, "tests/smoke.sh", "#!/bin/sh\nexit 0\n");
    git(dir, &["add", "tests/dobro_test.rs", "tests/smoke.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "prova mista com familia verde"]);
    assert!(!ok, "ph4 mista com família verde deve barrar: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_BORN_GREEN"),
        "saída deve nomear o nascido-verde: {}",
        out
    );
    assert!(
        out.contains("shell"),
        "a recusa deve nomear a família que nasceu verde: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph3_sha);
}
