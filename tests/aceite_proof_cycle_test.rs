//! Acceptance test for cccp#249 (spec docs/spec-249): drives the compiled
//! binary through a synthetic acceptance cycle (acceptance over behavior
//! already delivered, lumen/gost#112 class) in a fixture Rust crate and
//! proves:
//! - ph3 declares the class in the commit body, ph4 reaffirms it: a
//!   born-green acceptance script ADVANCES at phase 4 without `--force`,
//!   carrying the `Aceite-Proof:` trailer instead of `Red-Proof:`;
//! - phase 5 ADVANCES for the class cycle without any `Red-Proof:` (chain
//!   effect), and is BARRED while the acceptance test is not green on the
//!   current tree (`ERR_ACEITE_PROOF_NOT_GREEN`);
//! - the common cycle is untouched: born-green WITHOUT the full declaration
//!   is still BARRED (`ERR_RED_PROOF_BORN_GREEN`), and phase 5 without any
//!   record is still BARRED (`ERR_RED_PROOF_MISSING`).

use std::fs;
use std::path::Path;
use std::process::Command;

const DECLARATION: &str =
    "Aceite-Classe: aceite-sobre-comportamento-entregue soma já entregue pela fixture";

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

fn write(dir: &Path, rel: &str, content: &str) {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("criar diretório pai");
    }
    fs::write(&path, content).expect("escrever arquivo");
}

/// Builds the minimal fixture crate on branch feat/999 and returns the dir
/// guard plus path (the tempdir must outlive the test).
fn fixture(tmp: &tempfile::TempDir) -> &Path {
    let dir = tmp.path();
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test Comrade"]);
    git(dir, &["config", "user.email", "comrade@gosplan.su"]);
    write(
        dir,
        "Cargo.toml",
        "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    );
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-aceite"]);
    dir
}

fn write_acceptance_test(dir: &Path) {
    write(
        dir,
        "tests/aceite_test.rs",
        "#[test]\nfn test_somar_ok() {\n    assert_eq!(fixture::somar(2, 2), 4);\n}\n",
    );
    git(dir, &["add", "tests/aceite_test.rs"]);
}

#[test]
fn test_aceite_cycle_advances_without_force() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = fixture(&tmp);

    // --- Fase 3 declarando a classe no corpo ---
    write(dir, "docs/spec.md", "# Spec do aceite\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(
        dir,
        &["commit", "-p", "3", "-b", DECLARATION, "spec do aceite"],
    );
    assert!(ok, "ph3 deve avançar: {}", out);
    let ph3_sha = git(dir, &["rev-parse", "HEAD"]);
    let ph3_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph3_msg.contains("Aceite-Classe: aceite-sobre-comportamento-entregue"),
        "a declaração da classe deve constar do corpo do ph3: {}",
        ph3_msg
    );

    // --- Fase 4: roteiro que nasce verde + reafirmação → AVANÇA sem --force ---
    write_acceptance_test(dir);
    let (ok, out) = cccp(
        dir,
        &[
            "commit",
            "-p",
            "4",
            "-b",
            DECLARATION,
            "roteiro de aceite da soma",
        ],
    );
    assert!(ok, "ph4 da classe deve avançar sem --force: {}", out);
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("Aceite-Proof:"),
        "commit ph4 deve carregar o trailer substituto: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains("passed=test_somar_ok"),
        "trailer deve listar os testes verdes: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains(&format!("pre={}", &ph3_sha[..12])),
        "trailer deve apontar o pai (árvore anterior): {}",
        ph4_msg
    );
    assert!(
        !ph4_msg.contains("Red-Proof:"),
        "ciclo da classe não carrega Red-Proof: {}",
        ph4_msg
    );
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);

    // --- Fase 5 com o roteiro NÃO verde na árvore atual: deve BARRAR ---
    write(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a - b\n}\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "quebra a soma"]);
    assert!(!ok, "ph5 sem o roteiro verde deve barrar: {}", out);
    assert!(
        out.contains("ERR_ACEITE_PROOF_NOT_GREEN"),
        "saída deve nomear o erro: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
    git(dir, &["reset", "-q"]);
    git(dir, &["checkout", "--", "src/lib.rs"]);

    // --- Fase 5 registrando o resultado do roteiro: deve AVANÇAR ---
    write(
        dir,
        "docs/spec.md",
        "# Spec do aceite\n\nResultado: roteiro verde contra o binário real.\n",
    );
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "resultado do roteiro"]);
    assert!(
        ok,
        "ph5 da classe deve avançar sem Red-Proof (efeito em cadeia): {}",
        out
    );
    assert_ne!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}

#[test]
fn test_born_green_without_declaration_still_bars() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = fixture(&tmp);

    write(dir, "docs/spec.md", "# Spec comum\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec comum"]);
    assert!(ok, "ph3 deve avançar: {}", out);
    let ph3_sha = git(dir, &["rev-parse", "HEAD"]);

    write_acceptance_test(dir);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "teste que nasce verde"]);
    assert!(!ok, "ph4 verde sem declaração deve barrar: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_BORN_GREEN"),
        "saída deve nomear o erro: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph3_sha);
}

#[test]
fn test_born_green_without_reaffirmation_still_bars() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = fixture(&tmp);

    // ph3 declara, mas a ph4 NÃO reafirma no próprio corpo: enquadramento
    // incompleto, a guarda não reconhece a classe.
    write(dir, "docs/spec.md", "# Spec do aceite\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(
        dir,
        &["commit", "-p", "3", "-b", DECLARATION, "spec do aceite"],
    );
    assert!(ok, "ph3 deve avançar: {}", out);
    let ph3_sha = git(dir, &["rev-parse", "HEAD"]);

    write_acceptance_test(dir);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "roteiro sem reafirmar"]);
    assert!(!ok, "ph4 verde sem reafirmação deve barrar: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_BORN_GREEN"),
        "saída deve nomear o erro: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph3_sha);
}

#[test]
fn test_ph5_without_any_record_still_bars_missing() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = fixture(&tmp);

    write(dir, "docs/spec.md", "# Spec comum\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec comum"]);
    assert!(ok, "ph3 deve avançar: {}", out);

    // ph4 forjado à mão, sem nenhum registro de prova (nem Red, nem Aceite).
    write_acceptance_test(dir);
    git(dir, &["commit", "-m", "test: roteiro (ref #999 - ph4)"]);
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);

    write(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn dobro(x: i32) -> i32 {\n    x * 2\n}\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa"]);
    assert!(!ok, "ph5 sem registro deve barrar: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_MISSING"),
        "saída deve nomear o erro: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}

#[test]
fn test_ph5_aceite_unsupported_stack_refused_by_name() {
    // Projeto sem Cargo.toml e sem testes shell: a conferência da ph5 do
    // ciclo da classe não tem forma definida e recusa nomeando a stack —
    // nunca aprova em silêncio nem executa nome de teste como caminho.
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path();
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test Comrade"]);
    git(dir, &["config", "user.email", "comrade@gosplan.su"]);
    write(dir, "README.md", "# fixture sem stack suportada\n");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-aceite"]);

    write(dir, "docs/spec.md", "# Spec do aceite\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(
        dir,
        &["commit", "-p", "3", "-b", DECLARATION, "spec do aceite"],
    );
    assert!(ok, "ph3 deve avançar: {}", out);
    let ph3_sha = git(dir, &["rev-parse", "HEAD"]);

    // ph4 forjado à mão com o registro substituto da classe, listando um
    // nome de teste que não é caminho shell.
    write(dir, "docs/roteiro.md", "# roteiro\n");
    git(dir, &["add", "docs/roteiro.md"]);
    let ph4_body = format!(
        "test: roteiro (ref #999 - ph4)\n\n{}\n\nAceite-Proof: pre={} tests=1 passed=test_aceite_x",
        DECLARATION,
        &ph3_sha[..12]
    );
    git(dir, &["commit", "-m", &ph4_body]);
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);

    write(dir, "docs/resultado.md", "# resultado\n");
    git(dir, &["add", "docs/resultado.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "resultado do roteiro"]);
    assert!(!ok, "ph5 sem forma de conferência deve barrar: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_UNSUPPORTED"),
        "saída deve nomear o erro: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}
