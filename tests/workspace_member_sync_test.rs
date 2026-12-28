//! Spec 255 — o sync de manifestos respeita o versionamento independente
//! dos membros do workspace: a raiz é dona da versão do repo; membro de
//! workspace é dono da própria versão e não é tocado.
//! Ver docs/spec-255-sync-manifestos-workspace.md.

use cccp::semver_calc::sync_project_manifests;
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;

fn write(path: &std::path::Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

#[test]
fn test_workspace_members_with_own_versions_are_not_stamped() {
    // Aceite 1 do ticket: raiz 0.3.0-dev.N + membros 0.1.0 e 0.2.1.
    // Após o sync, só o manifesto da raiz muda; membros byte a byte iguais.
    let dir = tempdir().unwrap();
    let root = dir.path().join("Cargo.toml");
    write(
        &root,
        r#"[package]
name = "raiz-app"
version = "0.3.0-dev.1"
edition = "2021"

[workspace]
members = ["crates/alfa", "crates/beta"]
"#,
    );
    let alfa = dir.path().join("crates/alfa/Cargo.toml");
    let alfa_original = r#"[package]
name = "alfa"
version = "0.1.0"
edition = "2021"
"#;
    write(&alfa, alfa_original);
    let beta = dir.path().join("crates/beta/Cargo.toml");
    let beta_original = r#"[package]
name = "beta"
version = "0.2.1"
edition = "2021"
"#;
    write(&beta, beta_original);

    let updated = sync_project_manifests(dir.path(), "0.3.0-dev.99").unwrap();
    assert_eq!(updated, vec![PathBuf::from("Cargo.toml")]);

    let root_content = fs::read_to_string(&root).unwrap();
    assert!(root_content.contains("version = \"0.3.0-dev.99\""));
    assert_eq!(fs::read_to_string(&alfa).unwrap(), alfa_original);
    assert_eq!(fs::read_to_string(&beta).unwrap(), beta_original);
}

#[test]
fn test_workspace_package_syncs_and_inheriting_member_untouched() {
    // Aceite 3 do ticket: [workspace.package] da raiz sincroniza; membro que
    // herda (version.workspace = true) segue herdando, sem escrita nele.
    let dir = tempdir().unwrap();
    let root = dir.path().join("Cargo.toml");
    write(
        &root,
        r#"[workspace]
members = ["crates/*"]
resolver = "2"

[workspace.package]
version = "0.1.0-dev.1"
edition = "2021"
"#,
    );
    let herdeiro = dir.path().join("crates/herdeiro/Cargo.toml");
    let herdeiro_original = r#"[package]
name = "herdeiro"
version.workspace = true
edition.workspace = true
"#;
    write(&herdeiro, herdeiro_original);

    let updated = sync_project_manifests(dir.path(), "0.2.0").unwrap();
    assert_eq!(updated, vec![PathBuf::from("Cargo.toml")]);

    let root_content = fs::read_to_string(&root).unwrap();
    assert!(root_content.contains("version = \"0.2.0\""));
    assert_eq!(fs::read_to_string(&herdeiro).unwrap(), herdeiro_original);
}

#[test]
fn test_workspace_glob_members_with_own_versions_are_protected() {
    // Membros declarados por glob também são donos das próprias versões.
    let dir = tempdir().unwrap();
    write(
        &dir.path().join("Cargo.toml"),
        r#"[package]
name = "raiz-app"
version = "1.0.0-dev.1"

[workspace]
members = ["crates/*"]
"#,
    );
    let um = dir.path().join("crates/um/Cargo.toml");
    let um_original = "[package]\nname = \"um\"\nversion = \"0.5.0\"\n";
    write(&um, um_original);
    let dois = dir.path().join("crates/dois/Cargo.toml");
    let dois_original = "[package]\nname = \"dois\"\nversion = \"0.6.3\"\n";
    write(&dois, dois_original);

    let updated = sync_project_manifests(dir.path(), "1.0.0-dev.7").unwrap();
    assert_eq!(updated, vec![PathBuf::from("Cargo.toml")]);
    assert_eq!(fs::read_to_string(&um).unwrap(), um_original);
    assert_eq!(fs::read_to_string(&dois).unwrap(), dois_original);
}

#[test]
fn test_virtual_root_without_workspace_package_stamps_nothing() {
    // Aceite 4 / leitura registrada na spec: raiz virtual sem [package] e
    // sem [workspace.package] — nenhum manifesto Cargo é dono da versão do
    // repo, então nada é carimbado.
    let dir = tempdir().unwrap();
    write(
        &dir.path().join("Cargo.toml"),
        r#"[workspace]
members = ["crates/alfa"]
resolver = "2"
"#,
    );
    let alfa = dir.path().join("crates/alfa/Cargo.toml");
    let alfa_original = "[package]\nname = \"alfa\"\nversion = \"0.1.0\"\n";
    write(&alfa, alfa_original);

    let updated = sync_project_manifests(dir.path(), "0.9.0").unwrap();
    assert!(updated.is_empty());
    assert_eq!(fs::read_to_string(&alfa).unwrap(), alfa_original);
}

#[test]
fn test_workspace_excluded_dir_is_not_a_member_and_still_syncs() {
    // Diretório em [workspace].exclude não é membro: segue a regra de hoje.
    let dir = tempdir().unwrap();
    write(
        &dir.path().join("Cargo.toml"),
        r#"[package]
name = "raiz-app"
version = "1.0.0-dev.1"

[workspace]
members = ["crates/*"]
exclude = ["crates/externo"]
"#,
    );
    let membro = dir.path().join("crates/membro/Cargo.toml");
    let membro_original = "[package]\nname = \"membro\"\nversion = \"0.1.0\"\n";
    write(&membro, membro_original);
    let externo = dir.path().join("crates/externo/Cargo.toml");
    write(
        &externo,
        "[package]\nname = \"externo\"\nversion = \"0.1.0\"\n",
    );

    let updated = sync_project_manifests(dir.path(), "1.0.0-dev.3").unwrap();
    assert!(updated.contains(&PathBuf::from("Cargo.toml")));
    assert!(updated.contains(&PathBuf::from("crates/externo/Cargo.toml")));
    assert!(!updated.contains(&PathBuf::from("crates/membro/Cargo.toml")));
    assert_eq!(fs::read_to_string(&membro).unwrap(), membro_original);
    let externo_content = fs::read_to_string(&externo).unwrap();
    assert!(externo_content.contains("version = \"1.0.0-dev.3\""));
}

#[test]
fn test_root_package_listed_as_member_still_syncs() {
    // O pacote raiz nunca é membro de si mesmo pra efeito da regra: mesmo
    // listado em members ("."), a raiz sincroniza; o outro membro, não.
    let dir = tempdir().unwrap();
    let root = dir.path().join("Cargo.toml");
    write(
        &root,
        r#"[package]
name = "raiz-app"
version = "2.0.0-dev.1"

[workspace]
members = [".", "crates/alfa"]
"#,
    );
    let alfa = dir.path().join("crates/alfa/Cargo.toml");
    let alfa_original = "[package]\nname = \"alfa\"\nversion = \"0.1.0\"\n";
    write(&alfa, alfa_original);

    let updated = sync_project_manifests(dir.path(), "2.0.0-dev.5").unwrap();
    assert_eq!(updated, vec![PathBuf::from("Cargo.toml")]);
    let root_content = fs::read_to_string(&root).unwrap();
    assert!(root_content.contains("version = \"2.0.0-dev.5\""));
    assert_eq!(fs::read_to_string(&alfa).unwrap(), alfa_original);
}

#[test]
fn test_workspace_partial_glob_protects_only_matches() {
    // Glob parcial ("crates/a*"): só quem casa com o padrão é membro.
    // A crate vizinha fora do padrão não é membro e segue sincronizando.
    let dir = tempdir().unwrap();
    write(
        &dir.path().join("Cargo.toml"),
        r#"[package]
name = "raiz-app"
version = "1.0.0-dev.1"

[workspace]
members = ["crates/a*"]
"#,
    );
    let alfa = dir.path().join("crates/alfa/Cargo.toml");
    let alfa_original = "[package]\nname = \"alfa\"\nversion = \"0.1.0\"\n";
    write(&alfa, alfa_original);
    let beta = dir.path().join("crates/beta/Cargo.toml");
    write(&beta, "[package]\nname = \"beta\"\nversion = \"0.2.1\"\n");

    let updated = sync_project_manifests(dir.path(), "1.0.0-dev.4").unwrap();
    assert!(updated.contains(&PathBuf::from("Cargo.toml")));
    assert!(updated.contains(&PathBuf::from("crates/beta/Cargo.toml")));
    assert!(!updated.contains(&PathBuf::from("crates/alfa/Cargo.toml")));
    assert_eq!(fs::read_to_string(&alfa).unwrap(), alfa_original);
    let beta_content = fs::read_to_string(&beta).unwrap();
    assert!(beta_content.contains("version = \"1.0.0-dev.4\""));
}

#[test]
fn test_workspace_question_mark_glob_matches_single_char() {
    // "?" casa exatamente um caractere: membro-1 é membro; membro-12, não.
    let dir = tempdir().unwrap();
    write(
        &dir.path().join("Cargo.toml"),
        r#"[package]
name = "raiz-app"
version = "1.0.0-dev.1"

[workspace]
members = ["crates/membro-?"]
"#,
    );
    let um = dir.path().join("crates/membro-1/Cargo.toml");
    let um_original = "[package]\nname = \"membro-1\"\nversion = \"0.1.0\"\n";
    write(&um, um_original);
    let doze = dir.path().join("crates/membro-12/Cargo.toml");
    write(
        &doze,
        "[package]\nname = \"membro-12\"\nversion = \"0.1.0\"\n",
    );

    let updated = sync_project_manifests(dir.path(), "1.0.0-dev.6").unwrap();
    assert!(updated.contains(&PathBuf::from("crates/membro-12/Cargo.toml")));
    assert!(!updated.contains(&PathBuf::from("crates/membro-1/Cargo.toml")));
    assert_eq!(fs::read_to_string(&um).unwrap(), um_original);
    let doze_content = fs::read_to_string(&doze).unwrap();
    assert!(doze_content.contains("version = \"1.0.0-dev.6\""));
}

#[test]
fn test_workspace_trailing_star_glob_matches_empty_suffix() {
    // "crates/alfa*": a estrela final precisa ser consumida mesmo quando o
    // texto casa exatamente com o prefixo literal (sufixo vazio) — e também
    // quando casa com sufixo não vazio ("alfa2"). "beta" fica fora.
    let dir = tempdir().unwrap();
    write(
        &dir.path().join("Cargo.toml"),
        r#"[package]
name = "raiz-app"
version = "1.0.0-dev.1"

[workspace]
members = ["crates/alfa*"]
"#,
    );
    let alfa = dir.path().join("crates/alfa/Cargo.toml");
    let alfa_original = "[package]\nname = \"alfa\"\nversion = \"0.1.0\"\n";
    write(&alfa, alfa_original);
    let alfa2 = dir.path().join("crates/alfa2/Cargo.toml");
    let alfa2_original = "[package]\nname = \"alfa2\"\nversion = \"0.2.0\"\n";
    write(&alfa2, alfa2_original);
    let beta = dir.path().join("crates/beta/Cargo.toml");
    write(&beta, "[package]\nname = \"beta\"\nversion = \"0.2.1\"\n");

    let updated = sync_project_manifests(dir.path(), "1.0.0-dev.8").unwrap();
    assert!(!updated.contains(&PathBuf::from("crates/alfa/Cargo.toml")));
    assert!(!updated.contains(&PathBuf::from("crates/alfa2/Cargo.toml")));
    assert!(updated.contains(&PathBuf::from("crates/beta/Cargo.toml")));
    assert_eq!(fs::read_to_string(&alfa).unwrap(), alfa_original);
    assert_eq!(fs::read_to_string(&alfa2).unwrap(), alfa2_original);
}

#[test]
fn test_no_workspace_declaration_nested_cargo_still_syncs() {
    // Sem [workspace] na raiz, nada muda: um Cargo.toml aninhado que não é
    // membro declarado de workspace nenhum segue sincronizando como hoje.
    let dir = tempdir().unwrap();
    write(
        &dir.path().join("Cargo.toml"),
        "[package]\nname = \"raiz-app\"\nversion = \"1.0.0-dev.1\"\n",
    );
    let interna = dir.path().join("libs/interna/Cargo.toml");
    write(
        &interna,
        "[package]\nname = \"interna\"\nversion = \"0.1.0\"\n",
    );

    let updated = sync_project_manifests(dir.path(), "1.0.0-dev.9").unwrap();
    assert!(updated.contains(&PathBuf::from("Cargo.toml")));
    assert!(updated.contains(&PathBuf::from("libs/interna/Cargo.toml")));
    let interna_content = fs::read_to_string(&interna).unwrap();
    assert!(interna_content.contains("version = \"1.0.0-dev.9\""));
}
