//! Tests for cccp#254 (spec docs/spec-207, seção "Nomes da prova: só
//! testes de verdade"). Uma raiz só, quatro casos reais: nome de função
//! ajudante entrava no registro da prova de vermelho — pela heurística do
//! cabeçalho de hunk, que nomeia a função que envolve a alteração, não um
//! teste — e o veredito booleano da execução carimbava o nome como
//! `failed=` (na fase 4, via erro de compilação da árvore anterior; na
//! fase 5, via filtro que não casa teste nenhum), condenando o ciclo a um
//! `ERR_RED_PROOF_STILL_RED` eterno. Casos: cccp#254 (trama#101,
//! `start_instance_at`), cccp#258 (fera-do-futebol#66, `level`),
//! cccp#271 (lauda#314, `memoria_com_mensagens`), cccp#274 (meirinha#27,
//! `unb64`, `servidor_falso_com_perfil`).
//!
//! Nota de forma: os conteúdos-fonte das fixtures vivem em literais de uma
//! linha com `\n` escapado — nunca em literais crus de várias linhas com
//! `#[test]`/`fn` no início da linha, porque a extração da prova do
//! próprio repo leria essas linhas como código de verdade (foi o que
//! envenenou a primeira tentativa de fase 4 deste ciclo).

use cccp::ddtdd::{
    classify_test_run, extract_test_names_from_diff, extract_verified_test_names_from_diff,
    test_fn_names_in_source, test_run_proves_pass, TestRunOutcome,
};

use std::fs;
use std::path::Path;
use std::process::Command;

// ---------------------------------------------------------------------------
// Conteúdo staged: só fn com atributo de teste é teste
// ---------------------------------------------------------------------------

#[test]
fn test_source_scan_so_marcadas() {
    let source = "fn memoria_com_mensagens() -> Vec<String> {\n    vec![]\n}\n\n#[test]\nfn previa_coleta_a_caixa_numa_chamada_so() {\n    assert!(!memoria_com_mensagens().is_empty());\n}\n\n#[tokio::test]\nasync fn sessao_publica_perfil_sem_avatar_ao_abrir() {}\n\nfn unb64(s: &str) -> Vec<u8> {\n    let _ = s;\n    vec![]\n}\n";
    let names = test_fn_names_in_source(source);
    assert_eq!(
        names,
        vec![
            "previa_coleta_a_caixa_numa_chamada_so".to_string(),
            "sessao_publica_perfil_sem_avatar_ao_abrir".to_string(),
        ]
    );
}

#[test]
fn test_source_scan_doc_e_empilhados() {
    let source = "#[test]\n/// doc do teste\nfn test_com_doc() {}\n\n#[cfg_attr(feature = \"x\", test)]\nfn nao_e_teste_direto() {}\n\n#[test]\n#[ignore]\nfn test_ignorado_mas_teste() {}\n";
    let names = test_fn_names_in_source(source);
    assert!(names.contains(&"test_com_doc".to_string()), "{:?}", names);
    assert!(
        names.contains(&"test_ignorado_mas_teste".to_string()),
        "{:?}",
        names
    );
    assert!(
        !names.contains(&"nao_e_teste_direto".to_string()),
        "{:?}",
        names
    );
}

// ---------------------------------------------------------------------------
// Extração verificada: o candidato precisa ser teste no mesmo arquivo
// ---------------------------------------------------------------------------

fn contents(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(p, c)| (p.to_string(), c.to_string()))
        .collect()
}

#[test]
fn test_verified_sem_ajudante_cabecalho_271() {
    // lauda#314: o teste novo foi inserido logo depois da ajudante
    // `memoria_com_mensagens`; o cabeçalho do hunk nomeia a ajudante.
    let diff = "\
diff --git a/lauda-server/tests/rule_apply_test.rs b/lauda-server/tests/rule_apply_test.rs
--- a/lauda-server/tests/rule_apply_test.rs
+++ b/lauda-server/tests/rule_apply_test.rs
@@ -20,6 +20,11 @@ fn memoria_com_mensagens() -> Vec<String> {
     vec![]
 }
 
+#[test]
+fn previa_coleta_a_caixa_numa_chamada_so() {
+    assert!(!memoria_com_mensagens().is_empty());
+}
+
 fn visao_inicial_do_job_carrega_a_caixa() {
";
    let staged = contents(&[(
        "lauda-server/tests/rule_apply_test.rs",
        "fn memoria_com_mensagens() -> Vec<String> {\n    vec![]\n}\n\n#[test]\nfn previa_coleta_a_caixa_numa_chamada_so() {\n    assert!(!memoria_com_mensagens().is_empty());\n}\n\n#[test]\nfn visao_inicial_do_job_carrega_a_caixa() {}\n",
    )]);
    // A extração crua captura a ajudante (é o defeito):
    assert!(
        extract_test_names_from_diff(diff).contains(&"memoria_com_mensagens".to_string()),
        "a extração crua deve reproduzir o defeito do #271"
    );
    let names = extract_verified_test_names_from_diff(diff, &staged);
    assert_eq!(
        names,
        vec!["previa_coleta_a_caixa_numa_chamada_so".to_string()]
    );
}

#[test]
fn test_verified_resgata_teste_real_258() {
    // fera-do-futebol#66: a extração crua produziu só `level` (a ajudante
    // nomeada pelo cabeçalho); o teste real entra pela linha fn adicionada.
    let diff = "\
diff --git a/tests/entities.rs b/tests/entities.rs
--- a/tests/entities.rs
+++ b/tests/entities.rs
@@ -8,7 +8,12 @@ fn level() -> Level {
     Level::Um
 }
 
-fn cenario_padrao() {}
+fn tropecar_no_cone_tomba_e_freia_uma_unica_vez() {
+    let nivel = level();
+    assert!(tropeca(nivel));
+}
";
    let staged = contents(&[(
        "tests/entities.rs",
        "fn level() -> Level {\n    Level::Um\n}\n\n#[test]\nfn tropecar_no_cone_tomba_e_freia_uma_unica_vez() {\n    let nivel = level();\n    assert!(tropeca(nivel));\n}\n",
    )]);
    assert_eq!(
        extract_test_names_from_diff(diff),
        vec!["level".to_string()],
        "a extração crua deve reproduzir o defeito do #258"
    );
    let names = extract_verified_test_names_from_diff(diff, &staged);
    assert_eq!(
        names,
        vec!["tropecar_no_cone_tomba_e_freia_uma_unica_vez".to_string()]
    );
}

#[test]
fn test_verified_sem_ajudante_async_254() {
    // trama#101: o cabeçalho nomeia a ajudante async em cuja vizinhança os
    // testes novos nasceram; na árvore anterior eles nem compilavam, e o
    // veredito booleano carimbava a ajudante como failed=.
    let diff = "\
diff --git a/crates/trama-server/tests/release_e2e.rs b/crates/trama-server/tests/release_e2e.rs
--- a/crates/trama-server/tests/release_e2e.rs
+++ b/crates/trama-server/tests/release_e2e.rs
@@ -40,6 +40,10 @@ async fn start_instance_at(porta: u16) -> Instancia {
     sobe(porta).await
 }
 
+#[tokio::test]
+async fn test_sobe_e_responde_na_porta() {
+    let inst = start_instance_at(0).await;
+    assert!(inst.responde().await);
+}
+
";
    let staged = contents(&[(
        "crates/trama-server/tests/release_e2e.rs",
        "async fn start_instance_at(porta: u16) -> Instancia {\n    sobe(porta).await\n}\n\n#[tokio::test]\nasync fn test_sobe_e_responde_na_porta() {\n    let inst = start_instance_at(0).await;\n    assert!(inst.responde().await);\n}\n",
    )]);
    assert!(
        extract_test_names_from_diff(diff).contains(&"start_instance_at".to_string()),
        "a extração crua deve reproduzir o defeito do #254"
    );
    let names = extract_verified_test_names_from_diff(diff, &staged);
    assert_eq!(names, vec!["test_sobe_e_responde_na_porta".to_string()]);
}

#[test]
fn test_verified_sem_dois_ajudantes_274() {
    // meirinha#27: sete nomes no trailer, dois eram ajudantes do arquivo
    // (`unb64`, função de decodificação; `servidor_falso_com_perfil`,
    // função de roteiro do servidor falso).
    let diff = "\
diff --git a/tests/sessao.rs b/tests/sessao.rs
--- a/tests/sessao.rs
+++ b/tests/sessao.rs
@@ -12,6 +12,14 @@ fn unb64(s: &str) -> Vec<u8> {
     decodifica(s)
 }
 
+#[test]
+fn sessao_publica_perfil_sem_avatar_ao_abrir() {
+    let srv = servidor_falso();
+    assert!(srv.abre_sessao().is_ok());
+}
+
 fn servidor_falso() -> Servidor {
     Servidor::novo()
 }
@@ -30,6 +38,11 @@ fn servidor_falso_com_perfil() -> Servidor {
     srv
 }
 
+#[test]
+fn sessao_perfil_recusado_devolve_erro_nomeado() {
+    let srv = servidor_falso_com_perfil();
+    assert!(srv.reusa_perfil().is_err());
+}
+
";
    let staged = contents(&[(
        "tests/sessao.rs",
        "fn unb64(s: &str) -> Vec<u8> {\n    decodifica(s)\n}\n\n#[test]\nfn sessao_publica_perfil_sem_avatar_ao_abrir() {\n    let srv = servidor_falso();\n    assert!(srv.abre_sessao().is_ok());\n}\n\nfn servidor_falso() -> Servidor {\n    Servidor::novo()\n}\n\nfn servidor_falso_com_perfil() -> Servidor {\n    let mut srv = servidor_falso();\n    srv.com_perfil();\n    srv\n}\n\n#[test]\nfn sessao_perfil_recusado_devolve_erro_nomeado() {\n    let srv = servidor_falso_com_perfil();\n    assert!(srv.reusa_perfil().is_err());\n}\n",
    )]);
    let crua = extract_test_names_from_diff(diff);
    assert!(
        crua.contains(&"unb64".to_string())
            && crua.contains(&"servidor_falso_com_perfil".to_string()),
        "a extração crua deve reproduzir o defeito do #274: {:?}",
        crua
    );
    let names = extract_verified_test_names_from_diff(diff, &staged);
    assert_eq!(
        names,
        vec![
            "sessao_publica_perfil_sem_avatar_ao_abrir".to_string(),
            "sessao_perfil_recusado_devolve_erro_nomeado".to_string(),
        ]
    );
}

// ---------------------------------------------------------------------------
// Veredito classificado da execução
// ---------------------------------------------------------------------------

#[test]
fn test_classify_run_outcomes() {
    let pass = "running 1 test\ntest test_dobro ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n";
    assert_eq!(classify_test_run(pass, true), TestRunOutcome::ProvenPass);
    assert!(test_run_proves_pass(pass, true));

    let failed = "running 1 test\ntest test_dobro ... FAILED\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n";
    assert_eq!(
        classify_test_run(failed, false),
        TestRunOutcome::RanAndFailed
    );
    assert!(!test_run_proves_pass(failed, false));

    // Filtro que não casa teste nenhum: sucesso com tudo zero — não é
    // falha do teste, é ausência de teste (o nome não é um teste).
    let no_match = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out\n";
    assert_eq!(classify_test_run(no_match, true), TestRunOutcome::NoMatch);
    assert!(!test_run_proves_pass(no_match, true));

    // Casou só teste ignorado: sem verde provado (território do cccp#275,
    // comportamento preservado), mas não é "nenhum teste".
    let ignored = "running 1 test\ntest test_lento ... ignored\n\ntest result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out\n";
    assert_eq!(
        classify_test_run(ignored, true),
        TestRunOutcome::MatchedNotRun
    );
    assert!(!test_run_proves_pass(ignored, true));

    // Erro de compilação: nenhuma linha de resultado — a execução nem
    // aconteceu; na fase 4 é o vermelho legítimo dos testes de verdade.
    let compile_error = "error[E0432]: unresolved import `fixture::triplo`\nerror: could not compile `fixture` (test \"dobro_test\") due to 1 previous error\n";
    assert_eq!(
        classify_test_run(compile_error, false),
        TestRunOutcome::NoRun
    );
    assert!(!test_run_proves_pass(compile_error, false));

    // Várias suítes no mesmo run: zeros de um alvo não apagam o verde de
    // outro, e o zero-match exige zero em TODAS as linhas de resultado.
    let multi = "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out\n\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out\n";
    assert_eq!(classify_test_run(multi, true), TestRunOutcome::ProvenPass);
}

// ---------------------------------------------------------------------------
// Ciclo vivo no binário: a ajudante nunca entra no trailer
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

fn trailer_of(dir: &Path, rev: &str) -> String {
    let msg = git(dir, &["log", "-1", "--format=%B", rev]);
    msg.lines()
        .find(|l| l.trim_start().starts_with("Red-Proof:"))
        .unwrap_or("")
        .trim()
        .to_string()
}

fn fixture_base(dir: &Path) {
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
    // Arquivo de teste com ajudante ANTES dos testes — a vizinhança que
    // envenenou os ciclos reais (#271/#274).
    write(
        dir,
        "tests/regra_test.rs",
        "fn memoria_com_mensagens() -> Vec<i32> {\n    vec![1, 2, 3]\n}\n\n#[test]\nfn test_soma_basica() {\n    assert_eq!(fixture::somar(1, 2), 3);\n    assert_eq!(memoria_com_mensagens().len(), 3);\n}\n",
    );
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-nomes-da-prova"]);
    write(dir, "docs/spec.md", "# Spec do ciclo\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec do ciclo"]);
    assert!(ok, "ph3 deve avançar: {}", out);
}

#[test]
fn test_cycle_helper_name_never_enters_trailer() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path();
    fixture_base(dir);

    // Fase 4: teste novo inserido LOGO DEPOIS da ajudante (o hunk nomeia a
    // ajudante no cabeçalho), exigindo API que ainda não existe — na árvore
    // anterior nem compila (a forma do #254).
    write(
        dir,
        "tests/regra_test.rs",
        "fn memoria_com_mensagens() -> Vec<i32> {\n    vec![1, 2, 3]\n}\n\n#[test]\nfn test_triplo_da_soma_das_mensagens() {\n    let total: i32 = memoria_com_mensagens().iter().sum();\n    assert_eq!(fixture::triplo(total), 18);\n}\n\n#[test]\nfn test_soma_basica() {\n    assert_eq!(fixture::somar(1, 2), 3);\n    assert_eq!(memoria_com_mensagens().len(), 3);\n}\n",
    );
    git(dir, &["add", "tests/regra_test.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "teste do triplo"]);
    assert!(ok, "ph4 deve avançar com o vermelho legítimo: {}", out);
    let trailer = trailer_of(dir, "HEAD");
    // O teste real está no registro; a ajudante, nunca. (O teste vizinho
    // preexistente pode aparecer: o alvo inteiro não compila na árvore
    // anterior, então ele também está vermelho — é teste de verdade.)
    assert!(
        trailer.contains("test_triplo_da_soma_das_mensagens"),
        "o trailer deve registrar o teste real: {}",
        trailer
    );
    assert!(
        !trailer.contains("memoria_com_mensagens"),
        "a ajudante NÃO pode entrar no trailer: {}",
        trailer
    );

    // Fase 5: implementa a API; a conferência exige o teste real verde.
    write(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn triplo(x: i32) -> i32 {\n    x * 3\n}\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa o triplo"]);
    assert!(ok, "ph5 deve avançar com a suíte verde: {}", out);
}

#[test]
fn test_ph5_barra_nome_desconhecido() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path();
    fixture_base(dir);
    let pre = git(dir, &["rev-parse", "HEAD"]);

    // Commit ph4 montado à mão com o registro defeituoso que as versões
    // antigas cunhavam: failed= nomeia a ajudante, que não é teste.
    write(dir, "docs/fase4.md", "# fase 4\n");
    git(dir, &["add", "docs/fase4.md"]);
    let msg = format!(
        "test: teste da regra (ref #999 - ph4)\n\nRed-Proof: pre={} tests=1 failed=memoria_com_mensagens",
        &pre[..12]
    );
    git(dir, &["commit", "-m", &msg]);

    // Fase 5: a conferência deve recusar nomeando o REGISTRO defeituoso —
    // nunca o vermelho eterno de um "teste" que não existe.
    write(
        dir,
        "src/lib.rs",
        "pub fn somar(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn dobro(x: i32) -> i32 {\n    x * 2\n}\n",
    );
    git(dir, &["add", "src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "implementa o dobro"]);
    assert!(!ok, "ph5 deve barrar registro defeituoso: {}", out);
    assert!(
        out.contains("ERR_RED_PROOF_UNKNOWN_TEST"),
        "o erro deve nomear o registro defeituoso: {}",
        out
    );
    assert!(
        !out.contains("ERR_RED_PROOF_STILL_RED"),
        "nome que não é teste não é 'ainda vermelho': {}",
        out
    );
}

#[test]
fn test_ph4_exclui_nome_sem_teste_executavel() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path();
    fixture_base(dir);

    // Fase 4: um teste real que falha por asserção na árvore anterior e um
    // teste atrás de feature inexistente — é teste de verdade no conteúdo,
    // mas o filtro não casa nada (0 testes): não é vermelho, é ausência.
    // Ele sai do registro com aviso nomeado; nunca vira failed=.
    write(
        dir,
        "tests/regra_test.rs",
        "fn memoria_com_mensagens() -> Vec<i32> {\n    vec![1, 2, 3]\n}\n\n#[test]\nfn test_soma_basica() {\n    assert_eq!(fixture::somar(1, 2), 3);\n    assert_eq!(memoria_com_mensagens().len(), 3);\n}\n\n#[test]\nfn test_somar_tres_mais_tres() {\n    assert_eq!(fixture::somar(3, 3), 7);\n}\n\n#[test]\n#[cfg(feature = \"nunca\")]\nfn test_sob_feature_inexistente() {\n}\n",
    );
    git(dir, &["add", "tests/regra_test.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "teste da soma errada"]);
    assert!(ok, "ph4 deve avançar com o vermelho legítimo: {}", out);
    assert!(
        out.contains("test_sob_feature_inexistente"),
        "a exclusão deve ser avisada nomeando o teste: {}",
        out
    );
    let trailer = trailer_of(dir, "HEAD");
    assert!(
        trailer.contains("failed=test_somar_tres_mais_tres"),
        "o trailer registra o vermelho real: {}",
        trailer
    );
    assert!(
        !trailer.contains("test_sob_feature_inexistente"),
        "nome sem teste executável NÃO entra no trailer: {}",
        trailer
    );
}
