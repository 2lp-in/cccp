//! Tests for the shell proof set of spec-207 (cccp#267): not every
//! executable under `tests/` is a suite. Test mass — stubs/doubles that
//! the suites load while mounting their environment — dies standalone by
//! design, so treating it as proof records a "red" in the trailer that
//! never turns green and bars Phase 5 with `ERR_RED_PROOF_STILL_RED`
//! without a real cause in the tree (measured live in the e2e bench,
//! cycle e2e#130, cccp 3.3.0).
//!
//! Unit level: the deterministic suite/fixture partition — an executable
//! referenced by another executable of the test tree (by root-relative
//! path, by `tests/`-relative path, or by a unique file name) is a
//! fixture; an executable referenced by none is a suite. Cycle level:
//! the compiled binary drives fixture repositories where a suite loads
//! a stub: Phase 4 records only the suite, Phase 5 still bars a suite
//! that stays red (naming the suite, never the stub), and advances when
//! the suite turns green — with no `--force`.

use cccp::ddtdd::shell_proof_suites;
use std::fs;
use std::path::Path;
use std::process::Command;

// ---------- Partição suítes × fixtures (função pura) ----------

fn tree_of(entries: &[(&str, &str)]) -> Vec<(String, String)> {
    entries
        .iter()
        .map(|(p, c)| (p.to_string(), c.to_string()))
        .collect()
}

fn candidates(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|p| p.to_string()).collect()
}

#[test]
fn test_partition_keeps_unreferenced_suite() {
    let tree = tree_of(&[(
        "tests/contrato.sh",
        "#!/bin/sh\nexit 1\n",
    )]);
    assert_eq!(
        shell_proof_suites(&candidates(&["tests/contrato.sh"]), &tree),
        candidates(&["tests/contrato.sh"])
    );
}

#[test]
fn test_partition_excludes_fixture_referenced_by_full_path() {
    let tree = tree_of(&[
        (
            "tests/lemmy.sh",
            "#!/bin/sh\nsh tests/stubs/docker.sh || exit 1\nexit 1\n",
        ),
        (
            "tests/stubs/docker.sh",
            "#!/bin/sh\n[ -n \"$E2E_STUB_REDE\" ] || exit 1\n",
        ),
    ]);
    assert_eq!(
        shell_proof_suites(
            &candidates(&["tests/lemmy.sh", "tests/stubs/docker.sh"]),
            &tree
        ),
        candidates(&["tests/lemmy.sh"])
    );
}

#[test]
fn test_partition_excludes_fixture_referenced_by_tests_relative_path() {
    let tree = tree_of(&[
        (
            "tests/lemmy.sh",
            "#!/bin/sh\n. \"$(dirname \"$0\")/stubs/lemmy-curl.sh\"\nexit 1\n",
        ),
        (
            "tests/stubs/lemmy-curl.sh",
            "#!/bin/sh\n[ -n \"$E2E_STUB_REDE\" ] || exit 1\n",
        ),
    ]);
    assert_eq!(
        shell_proof_suites(
            &candidates(&["tests/lemmy.sh", "tests/stubs/lemmy-curl.sh"]),
            &tree
        ),
        candidates(&["tests/lemmy.sh"])
    );
}

#[test]
fn test_partition_excludes_fixture_referenced_by_unique_basename() {
    let tree = tree_of(&[
        (
            "tests/lemmy.sh",
            "#!/bin/sh\nSTUB_DIR=stubs\nsh \"$STUB_DIR/docker.sh\" || exit 1\nexit 1\n",
        ),
        (
            "tests/stubs/docker.sh",
            "#!/bin/sh\n[ -n \"$E2E_STUB_REDE\" ] || exit 1\n",
        ),
    ]);
    // A menção a `docker.sh` (nome único na árvore) já marca a fixture,
    // mesmo sem o caminho qualificado.
    assert_eq!(
        shell_proof_suites(
            &candidates(&["tests/lemmy.sh", "tests/stubs/docker.sh"]),
            &tree
        ),
        candidates(&["tests/lemmy.sh"])
    );
}

#[test]
fn test_partition_shared_basename_needs_qualified_reference() {
    let tree = tree_of(&[
        ("tests/a/run.sh", "#!/bin/sh\nexit 1\n"),
        ("tests/b/run.sh", "#!/bin/sh\nexit 1\n"),
        (
            "tests/roteiro.sh",
            "#!/bin/sh\n# executa o run.sh de cada frente\nexit 1\n",
        ),
    ]);
    // `run.sh` sozinho é ambíguo (dois candidatos com o mesmo nome):
    // nenhum dos dois vira fixture pela menção ao nome.
    assert_eq!(
        shell_proof_suites(
            &candidates(&["tests/a/run.sh", "tests/b/run.sh", "tests/roteiro.sh"]),
            &tree
        ),
        candidates(&["tests/a/run.sh", "tests/b/run.sh", "tests/roteiro.sh"])
    );
}

#[test]
fn test_partition_self_reference_does_not_exclude() {
    let tree = tree_of(&[(
        "tests/contrato.sh",
        "#!/bin/sh\n# reexecução: exec tests/contrato.sh --interno\nexit 1\n",
    )]);
    assert_eq!(
        shell_proof_suites(&candidates(&["tests/contrato.sh"]), &tree),
        candidates(&["tests/contrato.sh"])
    );
}

#[test]
fn test_partition_referrer_need_not_be_candidate() {
    // A suíte que carrega o stub já está commitada (fora do stage); o
    // stub alterado sozinho no ciclo continua fixture.
    let tree = tree_of(&[
        (
            "tests/base.sh",
            "#!/bin/sh\nsh tests/stubs/docker.sh || exit 1\nexit 0\n",
        ),
        (
            "tests/stubs/docker.sh",
            "#!/bin/sh\n[ -n \"$E2E_STUB_REDE\" ] || exit 1\n",
        ),
    ]);
    assert_eq!(
        shell_proof_suites(&candidates(&["tests/stubs/docker.sh"]), &tree),
        candidates(&[])
    );
}

#[test]
fn test_partition_fixture_chain_leaves_only_the_entry_point() {
    // suíte → ajudante → dublê: só o ponto de entrada é prova.
    let tree = tree_of(&[
        (
            "tests/lemmy.sh",
            "#!/bin/sh\n. tests/apoio/monta.sh\nexit 1\n",
        ),
        (
            "tests/apoio/monta.sh",
            "#!/bin/sh\nsh tests/stubs/docker.sh || exit 1\n",
        ),
        (
            "tests/stubs/docker.sh",
            "#!/bin/sh\n[ -n \"$E2E_STUB_REDE\" ] || exit 1\n",
        ),
    ]);
    assert_eq!(
        shell_proof_suites(
            &candidates(&[
                "tests/lemmy.sh",
                "tests/apoio/monta.sh",
                            "tests/stubs/docker.sh"
            ]),
            &tree
        ),
        candidates(&["tests/lemmy.sh"])
    );
}

#[test]
fn test_partition_reference_glued_to_longer_name_does_not_count() {
    // Menção colada a um nome maior nomeia OUTRO arquivo: o .bak do
    // contrato e o mydocker.sh não são o contrato nem o dublê.
    let tree = tree_of(&[
        (
            "tests/lemmy.sh",
            "#!/bin/sh\ncp app.sh tests/contrato.sh.bak\nsh ./mydocker.sh || exit 1\nexit 1\n",
        ),
        ("tests/contrato.sh", "#!/bin/sh\nexit 1\n"),
        (
            "tests/stubs/docker.sh",
            "#!/bin/sh\n[ -n \"$E2E_STUB_REDE\" ] || exit 1\n",
        ),
    ]);
    assert_eq!(
        shell_proof_suites(
            &candidates(&[
                "tests/lemmy.sh",
                "tests/contrato.sh",
                "tests/stubs/docker.sh"
            ]),
            &tree
        ),
        candidates(&[
            "tests/lemmy.sh",
            "tests/contrato.sh",
            "tests/stubs/docker.sh"
        ])
    );
}

#[test]
fn test_partition_preserves_order_and_accepts_empty() {
    let tree = tree_of(&[
        ("tests/z.sh", "#!/bin/sh\nexit 1\n"),
        ("tests/a.sh", "#!/bin/sh\nexit 1\n"),
    ]);
    assert_eq!(
        shell_proof_suites(&candidates(&["tests/z.sh", "tests/a.sh"]), &tree),
        candidates(&["tests/z.sh", "tests/a.sh"])
    );
    assert_eq!(
        shell_proof_suites(&candidates(&[]), &tree),
        candidates(&[])
    );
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

/// O dublê: morre standalone por desenho (a rede só existe quando a
/// suíte a monta) — é a forma dos stubs da bancada e2e.
const STUB_DOCKER: &str = "#!/bin/sh\n# dublê de docker: exige a rede que a suíte monta\nif [ -z \"$E2E_STUB_REDE\" ]; then\n  echo \"E2E_STUB_REDE é obrigatório\" >&2\n  exit 1\nfi\necho \"dublê ok\"\n";

/// Fixture: repositório shell mínimo (sem Cargo.toml) na branch de
/// ticket, com o commit inicial e a ph3 já gravada. Retorna o SHA da ph3.
fn shell_fixture(tag: &str) -> (tempfile::TempDir, String) {
    let tmp = tempfile::TempDir::with_prefix(format!("cccp_fixture_{}_", tag)).expect("tempdir");
    let dir = tmp.path();
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test Comrade"]);
    git(dir, &["config", "user.email", "comrade@gosplan.su"]);
    write_file(dir, "app.sh", "#!/bin/sh\necho app\n");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-prova-fixtures"]);
    write_file(dir, "docs/spec.md", "# Spec do ciclo com fixtures\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec do ciclo com fixtures"]);
    assert!(ok, "ph3 deve avançar: {}", out);
    let ph3_sha = git(dir, &["rev-parse", "HEAD"]);
    (tmp, ph3_sha)
}

#[test]
fn test_shell_cycle_with_stub_records_only_the_suite() {
    let (tmp, _ph3_sha) = shell_fixture("stub");
    let dir = tmp.path();

    // ph4: suíte nova que carrega o dublê + o dublê novo no mesmo stage
    // (o caso exato do e2e#130). A suíte está vermelha (o app ainda não
    // diz "lemmy no ar"); o dublê, executado sozinho, também sairia ≠ 0 —
    // mas ele não é prova.
    write_script(
        dir,
        "tests/lemmy.sh",
        "#!/bin/sh\nE2E_STUB_REDE=rede-do-ciclo\nexport E2E_STUB_REDE\nsh tests/stubs/docker.sh || exit 1\ngrep -q \"lemmy no ar\" app.sh\n",
    );
    write_script(dir, "tests/stubs/docker.sh", STUB_DOCKER);
    git(dir, &["add", "tests/lemmy.sh", "tests/stubs/docker.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "suite do lemmy com dublê"]);
    assert!(ok, "ph4 com suíte vermelha e stub deve avançar: {}", out);
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("failed=tests/lemmy.sh"),
        "trailer deve listar a suíte vermelha: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains("tests=1"),
        "trailer deve contar só a suíte (o stub não é prova): {}",
        ph4_msg
    );
    assert!(
        !ph4_msg.contains("stubs"),
        "o stub não pode entrar no registro: {}",
        ph4_msg
    );

    // ph5 ainda vermelha: barrada nomeando a suíte — e só a suíte.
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
        out.contains("'tests/lemmy.sh' AINDA falha"),
        "o erro deve nomear a suíte que falha: {}",
        out
    );
    assert!(
        !out.contains("'tests/stubs/docker.sh' AINDA falha"),
        "o stub não pode ser cobrado na ph5: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
    git(dir, &["reset", "-q"]);
    git(dir, &["checkout", "--", "app.sh"]);

    // ph5 verde: a suíte passa (com o dublê carregado por ela) → avança,
    // sem que o stub seja executado como prova em nenhum momento.
    write_file(dir, "app.sh", "#!/bin/sh\necho \"lemmy no ar\"\n");
    git(dir, &["add", "app.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa o lemmy"]);
    assert!(ok, "ph5 com suíte verde deve avançar: {}", out);
    assert_ne!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}

#[test]
fn test_shell_ph4_with_only_a_stub_changed_has_no_proof() {
    let tmp = tempfile::TempDir::with_prefix("cccp_fixture_so_stub_").expect("tempdir");
    let dir = tmp.path();
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test Comrade"]);
    git(dir, &["config", "user.email", "comrade@gosplan.su"]);
    // Suíte base commitada, já carregando o dublê.
    write_script(
        dir,
        "tests/base.sh",
        "#!/bin/sh\nE2E_STUB_REDE=rede-base\nexport E2E_STUB_REDE\nsh tests/stubs/docker.sh\n",
    );
    write_script(dir, "tests/stubs/docker.sh", STUB_DOCKER);
    write_file(dir, "app.sh", "#!/bin/sh\necho app\n");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-prova-fixtures"]);
    write_file(dir, "docs/spec.md", "# Spec\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec"]);
    assert!(ok, "ph3 deve avançar: {}", out);
    let head_before = git(dir, &["rev-parse", "HEAD"]);

    // O ciclo toca SÓ o dublê: sem suíte nova/alterada, não há prova —
    // a recusa é a de stage sem testes, não um vermelho de fixture.
    write_script(
        dir,
        "tests/stubs/docker.sh",
        "#!/bin/sh\n# dublê de docker (v2): exige a rede que a suíte monta\nif [ -z \"$E2E_STUB_REDE\" ]; then\n  echo \"E2E_STUB_REDE é obrigatório\" >&2\n  exit 1\nfi\necho \"dublê ok v2\"\n",
    );
    git(dir, &["add", "tests/stubs/docker.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "ajusta o dublê"]);
    assert!(!ok, "ph4 só com fixture deve ser barrado: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_NO_TESTS"),
        "a recusa deve ser a de stage sem testes: {}",
        out
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), head_before);
}

/// Fixture híbrida: Cargo.toml na raiz + suítes shell (o repo da bancada
/// é híbrido; a forma é a do conteúdo do ciclo, cccp#251).
fn hybrid_fixture(tag: &str) -> (tempfile::TempDir, String) {
    let tmp = tempfile::TempDir::with_prefix(format!("cccp_fixture_hib_{}_", tag)).expect("tempdir");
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
    write_file(dir, "app.txt", "app\n");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-prova-fixtures"]);
    write_file(dir, "docs/spec.md", "# Spec do ciclo híbrido com fixtures\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec do ciclo hibrido"]);
    assert!(ok, "ph3 deve avançar: {}", out);
    let ph3_sha = git(dir, &["rev-parse", "HEAD"]);
    (tmp, ph3_sha)
}

#[test]
fn test_hybrid_cycle_with_stub_records_only_the_suite() {
    let (tmp, _ph3_sha) = hybrid_fixture("stub");
    let dir = tmp.path();

    // A suíte carrega o dublê pelo caminho relativo ao próprio diretório
    // (`$(dirname $0)/stubs/...`): a referência é a forma relativa a
    // tests/ — o conjunto continua saindo do registro, não do caminho.
    write_script(
        dir,
        "tests/lemmy.sh",
        "#!/bin/sh\nE2E_STUB_REDE=rede-do-ciclo\nexport E2E_STUB_REDE\nsh \"$(dirname \"$0\")/stubs/docker.sh\" || exit 1\ngrep -q \"lemmy no ar\" app.txt\n",
    );
    write_script(dir, "tests/stubs/docker.sh", STUB_DOCKER);
    git(dir, &["add", "tests/lemmy.sh", "tests/stubs/docker.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "suite do lemmy com dublê"]);
    assert!(
        ok,
        "ph4 híbrida com suíte vermelha e stub deve avançar: {}",
        out
    );
    let ph4_sha = git(dir, &["rev-parse", "HEAD"]);
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("failed=tests/lemmy.sh"),
        "trailer deve listar a suíte vermelha: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains("tests=1"),
        "trailer deve contar só a suíte: {}",
        ph4_msg
    );
    assert!(
        !ph4_msg.contains("stubs"),
        "o stub não pode entrar no registro: {}",
        ph4_msg
    );

    // ph5 verde → avança; o stub nunca é executado como prova.
    write_file(dir, "app.txt", "lemmy no ar\n");
    git(dir, &["add", "app.txt"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa o lemmy"]);
    assert!(ok, "ph5 híbrida com suíte verde deve avançar: {}", out);
    assert_ne!(git(dir, &["rev-parse", "HEAD"]), ph4_sha);
}

#[test]
fn test_shell_cycle_note_referencing_suite_does_not_demote_it() {
    let (tmp, _ph3_sha) = shell_fixture("nota");
    let dir = tmp.path();

    // Uma nota NÃO executável sob tests/ menciona a suíte pelo caminho:
    // quem referencia, para a partição, é peça executável da árvore —
    // a suíte continua suíte e é registrada como prova.
    write_file(
        dir,
        "tests/README.md",
        "# Suítes\n\nRode tests/contrato.sh para o contrato.\n",
    );
    write_script(dir, "tests/contrato.sh", "#!/bin/sh\nexit 1\n");
    git(dir, &["add", "tests/README.md", "tests/contrato.sh"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "suite com nota"]);
    assert!(ok, "ph4 com suíte vermelha deve avançar: {}", out);
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("failed=tests/contrato.sh"),
        "a suíte mencionada pela nota continua sendo a prova: {}",
        ph4_msg
    );
    assert!(
        ph4_msg.contains("tests=1"),
        "o registro conta só a suíte: {}",
        ph4_msg
    );
}
