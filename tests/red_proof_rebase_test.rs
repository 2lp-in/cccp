//! Tests for the red-proof lineage after history rewrite (cccp#276,
//! spec docs/spec-207, seção "Linhagem da prova após reescrita do
//! histórico"). A prova da fase 4 se valida pelo conteúdo/linhagem — a
//! impressão digital `fp=` do diff da mudança —, não pela identidade do
//! hash do pai: rebase pré-merge reescreve o commit ph4 (pai novo, mesmo
//! conteúdo) e não pode mais declarar ERR_RED_PROOF_DIVERGENT sobre uma
//! prova íntegra; conteúdo alterado depois da prova e trailer
//! transplantado continuam divergência nomeada.

use cccp::ddtdd::{
    format_red_proof_trailer, parse_red_proof_trailer, proof_diff_fingerprint,
    verify_red_proof_from_history, HistoryCommit, RedProofRecord,
};

use std::fs;
use std::path::Path;
use std::process::Command;

// ---------------------------------------------------------------------------
// Trailer: o token fp= no formato e no parse
// ---------------------------------------------------------------------------

#[test]
fn test_trailer_roundtrip_with_fingerprint() {
    let record = RedProofRecord {
        pre_sha: "2d40136abcde".to_string(),
        total: 3,
        failed: vec!["test_dobro".to_string(), "test_triplo".to_string()],
        fingerprint: Some("0123456789abcdef".to_string()),
    };
    let trailer = format_red_proof_trailer(&record);
    assert_eq!(
        trailer,
        "Red-Proof: pre=2d40136abcde tests=3 failed=test_dobro,test_triplo fp=0123456789abcdef"
    );

    let message = format!("test: add failing tests (ref #276 - ph4)\n\n{}", trailer);
    let parsed = parse_red_proof_trailer(&message).expect("trailer deve ser parseável");
    assert_eq!(parsed, record);
}

#[test]
fn test_trailer_without_fingerprint_keeps_legacy_format() {
    // Registro cunhado antes do cccp#276: sem fp, o trailer é exatamente o
    // formato histórico — e o parse devolve fingerprint ausente.
    let record = RedProofRecord {
        pre_sha: "2d40136abcde".to_string(),
        total: 1,
        failed: vec!["test_dobro".to_string()],
        fingerprint: None,
    };
    let trailer = format_red_proof_trailer(&record);
    assert_eq!(
        trailer,
        "Red-Proof: pre=2d40136abcde tests=1 failed=test_dobro"
    );

    let parsed = parse_red_proof_trailer(&trailer).expect("trailer legado deve ser parseável");
    assert_eq!(parsed, record);
    assert_eq!(parsed.fingerprint, None);
}

// ---------------------------------------------------------------------------
// Impressão digital do diff: canonização
// ---------------------------------------------------------------------------

/// A mudança da ph4 como nasce: arquivo de teste novo.
const DIFF_TESTE_NOVO: &str = "\
diff --git a/tests/dobro_test.rs b/tests/dobro_test.rs
new file mode 100644
index 0000000..1111111
--- /dev/null
+++ b/tests/dobro_test.rs
@@ -0,0 +1,4 @@
+#[test]
+fn test_dobro() {
+    assert_eq!(fixture::dobro(3), 6);
+}
";

/// A MESMA mudança depois do rebase sobre uma main que mexeu no entorno:
/// outro índice, outra posição de hunk, linhas de contexto em volta — as
/// linhas removidas/adicionadas do arquivo de teste são as mesmas.
const DIFF_TESTE_REBASEADO: &str = "\
diff --git a/tests/dobro_test.rs b/tests/dobro_test.rs
index 2222222..3333333 100644
--- a/tests/dobro_test.rs
+++ b/tests/dobro_test.rs
@@ -10,3 +10,7 @@ fn contexto_vizinho() {
 linha de contexto um
 outra linha de contexto
+#[test]
+fn test_dobro() {
+    assert_eq!(fixture::dobro(3), 6);
+}
 linha final de contexto
";

/// Só carimbos de versão que o próprio cccp aplica ao gravar o commit:
/// VERSION e Cargo.toml da raiz e de um membro de workspace.
const DIFF_SO_METADADOS_VERSAO: &str = "\
diff --git a/VERSION b/VERSION
index 1111111..2222222 100644
--- a/VERSION
+++ b/VERSION
@@ -1 +1 @@
-3.3.0
+3.3.1-dev.1
diff --git a/Cargo.toml b/Cargo.toml
index 1111111..2222222 100644
--- a/Cargo.toml
+++ b/Cargo.toml
@@ -2,7 +2,7 @@
 [package]
 name = \"cccp\"
-version = \"3.3.0\"
+version = \"3.3.1-dev.1\"
 edition = \"2021\"
diff --git a/crates/membro/Cargo.toml b/crates/membro/Cargo.toml
index 1111111..2222222 100644
--- a/crates/membro/Cargo.toml
+++ b/crates/membro/Cargo.toml
@@ -2,7 +2,7 @@
 [package]
 name = \"membro\"
-version = \"0.9.0\"
+version = \"0.9.1-dev.1\"
 edition = \"2021\"
diff --git a/Cargo.lock b/Cargo.lock
index 1111111..2222222 100644
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -100,7 +100,7 @@ dependencies = [
 [[package]]
 name = \"cccp\"
-version = \"3.3.0\"
+version = \"3.3.1-dev.1\"
 dependencies = [
";

#[test]
fn test_fingerprint_ignores_context_positions_and_indexes() {
    // O rebase muda contexto, posição de hunk e índices; o conteúdo da
    // mudança é o mesmo — a impressão tem que ser a mesma (é o caso do
    // mandu#129: ph4 rebaseada, prova íntegra).
    assert_eq!(
        proof_diff_fingerprint(DIFF_TESTE_NOVO),
        proof_diff_fingerprint(DIFF_TESTE_REBASEADO)
    );
}

#[test]
fn test_fingerprint_changes_when_test_content_changes() {
    // Conteúdo de teste alterado depois da prova: divergência real, a
    // impressão tem que mudar (o fail-fast continua de pé).
    let adulterado = DIFF_TESTE_NOVO.replace("dobro(3), 6", "dobro(3), 7");
    assert_ne!(
        proof_diff_fingerprint(DIFF_TESTE_NOVO),
        proof_diff_fingerprint(&adulterado)
    );
}

#[test]
fn test_fingerprint_ignores_version_metadata() {
    // Os carimbos de versão entram no diff commitado, mas não no diff do
    // stage conferido na cunhagem — fora da impressão, os dois lados
    // casam. Diff só de metadados equivale ao diff vazio.
    assert_eq!(
        proof_diff_fingerprint(DIFF_SO_METADADOS_VERSAO),
        proof_diff_fingerprint("")
    );
    let mut com_carimbo = String::from(DIFF_TESTE_NOVO);
    com_carimbo.push_str(DIFF_SO_METADADOS_VERSAO);
    assert_eq!(
        proof_diff_fingerprint(&com_carimbo),
        proof_diff_fingerprint(DIFF_TESTE_NOVO)
    );
}

#[test]
fn test_fingerprint_distinguishes_added_from_removed() {
    // O sinal faz parte da forma canônica: trocar adição por remoção é
    // outra mudança.
    let remocao = DIFF_TESTE_NOVO.replace("+#[test]", "-#[test]");
    assert_ne!(
        proof_diff_fingerprint(DIFF_TESTE_NOVO),
        proof_diff_fingerprint(&remocao)
    );
}

#[test]
fn test_fingerprint_binds_file_paths() {
    // O caminho do arquivo faz parte da forma canônica: o mesmo conteúdo
    // provado em outro arquivo é outra mudança — sem o marcador de
    // caminho, um trailer transplantado entre arquivos de mesmo conteúdo
    // conferiria.
    let outro_arquivo = DIFF_TESTE_NOVO.replace("tests/dobro_test.rs", "tests/outro_test.rs");
    assert_ne!(
        proof_diff_fingerprint(DIFF_TESTE_NOVO),
        proof_diff_fingerprint(&outro_arquivo)
    );
}

#[test]
fn test_fingerprint_shape_is_short_hex_and_deterministic() {
    let fp = proof_diff_fingerprint(DIFF_TESTE_NOVO);
    assert_eq!(fp.len(), 16, "impressão deve ter 16 hex: {}", fp);
    assert!(
        fp.chars().all(|c| c.is_ascii_hexdigit()),
        "impressão deve ser hexadecimal: {}",
        fp
    );
    assert_eq!(fp, proof_diff_fingerprint(DIFF_TESTE_NOVO));
    assert_ne!(fp, proof_diff_fingerprint(""));
}

// ---------------------------------------------------------------------------
// Verificação a partir do histórico: linhagem após rebase
// ---------------------------------------------------------------------------

fn history_rebased(fp_trailer: &str, fp_diff: &str) -> Vec<HistoryCommit> {
    vec![
        HistoryCommit {
            sha: "n5n5n5".to_string(),
            parent: "n4n4n4".to_string(),
            message: "feat: implementa dobro (ref #276 - ph5)".to_string(),
            diff_fingerprint: String::new(),
        },
        HistoryCommit {
            sha: "n4n4n4".to_string(),
            parent: "n3n3n3".to_string(),
            message: format!(
                "test: teste do dobro (ref #276 - ph4)\n\nRed-Proof: pre=aaa333 tests=1 failed=test_dobro fp={}",
                fp_trailer
            ),
            diff_fingerprint: fp_diff.to_string(),
        },
        HistoryCommit {
            sha: "n3n3n3".to_string(),
            parent: "000000".to_string(),
            message: "docs: spec (ref #276 - ph3)".to_string(),
            diff_fingerprint: String::new(),
        },
    ]
}

#[test]
fn test_verify_accepts_rebased_ph4_with_matching_fingerprint() {
    // pre=aaa333 é o pai PRÉ-rebase; o pai atual do ph4 é n3n3n3. A
    // impressão do conteúdo casa: a linhagem sobreviveu à reescrita.
    let h = history_rebased("0123456789abcdef", "0123456789abcdef");
    let record = verify_red_proof_from_history(&h)
        .expect("ph4 rebaseada com conteúdo idêntico deve verificar");
    assert_eq!(record.failed, vec!["test_dobro".to_string()]);
    assert_eq!(record.fingerprint.as_deref(), Some("0123456789abcdef"));
}

#[test]
fn test_verify_rejects_rebased_ph4_with_mismatched_fingerprint() {
    // pre diferente E conteúdo diferente: divergência real, nomeada.
    let h = history_rebased("0123456789abcdef", "ffffffffffffffff");
    let err = verify_red_proof_from_history(&h).unwrap_err();
    assert!(err.contains("ERR_RED_PROOF_DIVERGENT"), "erro: {}", err);
}

#[test]
fn test_verify_rejects_rebased_legacy_trailer_without_fingerprint() {
    // Trailer cunhado antes do cccp#276 (sem fp): rebaseado, diverge —
    // sem compatibilidade silenciosa.
    let mut h = history_rebased("0123456789abcdef", "0123456789abcdef");
    h[1].message =
        "test: teste do dobro (ref #276 - ph4)\n\nRed-Proof: pre=aaa333 tests=1 failed=test_dobro"
            .to_string();
    let err = verify_red_proof_from_history(&h).unwrap_err();
    assert!(err.contains("ERR_RED_PROOF_DIVERGENT"), "erro: {}", err);
}

#[test]
fn test_verify_accepts_unrebased_by_pre_even_without_diff_fingerprint() {
    // Caminho de sempre: pre casa com o pai — a impressão do diff nem
    // precisa existir (histórico sem diff calculável).
    let mut h = history_rebased("0123456789abcdef", "");
    h[1].message =
        "test: teste do dobro (ref #276 - ph4)\n\nRed-Proof: pre=n3n3n3 tests=1 failed=test_dobro fp=0123456789abcdef"
            .to_string();
    let record = verify_red_proof_from_history(&h)
        .expect("pre igual ao pai deve verificar pelo caminho original");
    assert_eq!(record.pre_sha, "n3n3n3");
}

// ---------------------------------------------------------------------------
// Ciclo vivo: a miniatura do mandu#129 — ph4 registrada, branch rebaseada
// sobre uma main que avançou, e a fase 5 conferindo a prova reescrita.
// ---------------------------------------------------------------------------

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

fn trailer_field(message: &str, field: &str) -> String {
    for line in message.lines() {
        if let Some(rest) = line.trim().strip_prefix("Red-Proof:") {
            for token in rest.split_whitespace() {
                if let Some(v) = token.strip_prefix(field) {
                    return v.to_string();
                }
            }
        }
    }
    panic!("campo {} ausente no trailer: {}", field, message);
}

#[test]
fn test_red_proof_cycle_survives_rebase_and_bars_tampered_content() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path();

    // --- Fixture: crate Rust mínimo com git ---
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
    git(dir, &["checkout", "-b", "feat/999-prova-rebase"]);

    // --- Fase 3 ---
    write(dir, "docs/spec.md", "# Spec do ciclo rebase\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec do ciclo rebase"]);
    assert!(ok, "ph3 deve avançar: {}", out);

    // --- Fase 4: teste vermelho legítimo, trailer com fp ---
    write(
        dir,
        "tests/dobro_test.rs",
        "#[test]\nfn test_dobro() {\n    assert_eq!(fixture::dobro(3), 6);\n}\n",
    );
    git(dir, &["add", "tests/dobro_test.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "teste do dobro"]);
    assert!(ok, "ph4 com teste vermelho deve avançar: {}", out);
    let ph4_msg = git(dir, &["log", "-1", "--format=%B"]);
    assert!(
        ph4_msg.contains("fp="),
        "o trailer da ph4 deve carregar a impressão digital: {}",
        ph4_msg
    );
    let pre_registrado = trailer_field(&ph4_msg, "pre=");
    let ph4_sha_original = git(dir, &["rev-parse", "HEAD"]);

    // --- A main avança (merge vizinho) e a branch rebaseia sobre ela ---
    git(dir, &["checkout", "main"]);
    write(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn triplo(x: i32) -> i32 {\n    3 * x\n}\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    git(dir, &["commit", "-m", "feat: avanço vizinho na main"]);
    git(dir, &["checkout", "feat/999-prova-rebase"]);
    git(dir, &["rebase", "main"]);

    let ph4_sha_rebaseada = git(dir, &["rev-parse", "HEAD"]);
    assert_ne!(
        ph4_sha_rebaseada, ph4_sha_original,
        "o rebase deve reescrever o commit ph4"
    );
    let pai_atual = git(dir, &["rev-parse", "HEAD~1"]);
    assert!(
        !pai_atual.starts_with(&pre_registrado),
        "o pai pós-rebase deve diferir do pre registrado (é o defeito do #276)"
    );
    let ph4_msg_rebaseada = git(dir, &["log", "-1", "--format=%B"]);
    assert_eq!(
        ph4_msg_rebaseada, ph4_msg,
        "o trailer sobrevive ao rebase verbatim"
    );

    // --- Fase 5 sobre a branch rebaseada: deve AVANÇAR ---
    write(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn triplo(x: i32) -> i32 {\n    3 * x\n}\n\npub fn dobro(x: i32) -> i32 {\n    2 * x\n}\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa o dobro"]);
    assert!(
        ok,
        "ph5 deve avançar sobre a prova rebaseada de conteúdo idêntico: {}",
        out
    );

    // --- Segundo ciclo, mesmo fixture: conteúdo adulterado após a prova ---
    // A branch nasce da main (não da branch do primeiro ciclo), pra o
    // rebase do segundo ato não repassar o ciclo inteiro anterior.
    git(dir, &["checkout", "main"]);
    git(dir, &["checkout", "-b", "feat/1000-prova-adulterada"]);
    write(dir, "docs/spec2.md", "# Spec do ciclo adulterado\n");
    git(dir, &["add", "docs/spec2.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec do ciclo adulterado"]);
    assert!(ok, "ph3 do segundo ciclo deve avançar: {}", out);
    write(
        dir,
        "tests/quadruplo_test.rs",
        "#[test]\nfn test_quadruplo() {\n    assert_eq!(fixture::quadruplo(3), 12);\n}\n",
    );
    git(dir, &["add", "tests/quadruplo_test.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "teste do quadruplo"]);
    assert!(ok, "ph4 do segundo ciclo deve avançar: {}", out);
    let ph4_msg_2 = git(dir, &["log", "-1", "--format=%B"]);

    // A main avança de novo e a branch rebaseia.
    git(dir, &["checkout", "main"]);
    write(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn triplo(x: i32) -> i32 {\n    3 * x\n}\n\npub fn quintuplo(x: i32) -> i32 {\n    5 * x\n}\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    git(dir, &["commit", "-m", "feat: outro avanço vizinho"]);
    git(dir, &["checkout", "feat/1000-prova-adulterada"]);
    git(dir, &["rebase", "main"]);

    // Adultera o conteúdo do teste mantendo o trailer verbatim: mesmo
    // pai novo do rebase, mas o diff da ph4 já não é o diff provado.
    let pai_ph4 = git(dir, &["rev-parse", "HEAD~1"]);
    git(dir, &["reset", "--soft", &pai_ph4]);
    write(
        dir,
        "tests/quadruplo_test.rs",
        "#[test]\nfn test_quadruplo() {\n    assert_eq!(fixture::quadruplo(3), 13);\n}\n",
    );
    git(dir, &["add", "tests/quadruplo_test.rs"]);
    git(dir, &["commit", "-m", &ph4_msg_2]);

    // Implementa o comportamento CORRETO (12) e tenta a fase 5: o portão
    // deve barrar por divergência de conteúdo, não por vermelho.
    write(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn triplo(x: i32) -> i32 {\n    3 * x\n}\n\npub fn quintuplo(x: i32) -> i32 {\n    5 * x\n}\n\npub fn quadruplo(x: i32) -> i32 {\n    4 * x\n}\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    let head_antes = git(dir, &["rev-parse", "HEAD"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa o quadruplo"]);
    assert!(
        !ok,
        "ph5 deve barrar conteúdo adulterado após a prova: {}",
        out
    );
    assert!(
        out.contains("ERR_RED_PROOF_DIVERGENT"),
        "a recusa deve nomear a divergência: {}",
        out
    );
    assert_eq!(
        git(dir, &["rev-parse", "HEAD"]),
        head_antes,
        "nenhum commit pode ser gravado quando a linhagem diverge"
    );
}
