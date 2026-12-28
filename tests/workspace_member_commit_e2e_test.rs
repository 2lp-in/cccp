//! Prova de ponta da spec-255 dirigindo o binário compilado: um workspace
//! sintético de dois membros com versões próprias atravessa um mini-ciclo
//! de commits via cccp (ph3, ph4, ph5) sem ter os manifestos dos membros
//! carimbados; um repo de pacote único segue com o sync como sempre.
//! Ver docs/spec-255-sync-manifestos-workspace.md.

use std::fs;
use std::path::Path;
use std::process::Command;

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

fn git_init(dir: &Path) {
    git(dir, &["init", "--initial-branch=main"]);
    git(dir, &["config", "user.name", "Test Comrade"]);
    git(dir, &["config", "user.email", "comrade@gosplan.su"]);
}

const ALFA_ORIGINAL: &str = "[package]\nname = \"alfa\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
const BETA_ORIGINAL: &str = "[package]\nname = \"beta\"\nversion = \"0.2.1\"\nedition = \"2021\"\n";

#[test]
fn test_workspace_members_traverse_cccp_commits_untouched() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path();
    git_init(dir);
    write(
        dir,
        "Cargo.toml",
        "[package]\nname = \"raiz-app\"\nversion = \"0.3.0\"\nedition = \"2021\"\n\n[workspace]\nmembers = [\"crates/alfa\", \"crates/beta\"]\n",
    );
    write(dir, "VERSION", "0.3.0\n");
    write(dir, "src/lib.rs", "pub fn canal() -> u32 {\n    1\n}\n");
    write(dir, "crates/alfa/Cargo.toml", ALFA_ORIGINAL);
    write(dir, "crates/alfa/src/lib.rs", "pub fn alfa() {}\n");
    write(dir, "crates/beta/Cargo.toml", BETA_ORIGINAL);
    write(dir, "crates/beta/src/lib.rs", "pub fn beta() {}\n");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-workspace"]);

    // Mini-ciclo via cccp: ph3 (spec), ph4 (teste vermelho), ph5 (verde).
    write(dir, "docs/spec.md", "# Spec da fixture\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec da fixture"]);
    assert!(ok, "commit ph3 via cccp deve avançar: {}", out);

    write(
        dir,
        "tests/canal_test.rs",
        "#[test]\nfn canal_eh_dois() {\n    assert_eq!(raiz_app::canal(), 2);\n}\n",
    );
    git(dir, &["add", "tests/canal_test.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "4", "teste do canal"]);
    assert!(ok, "commit ph4 via cccp deve avançar: {}", out);

    write(dir, "src/lib.rs", "pub fn canal() -> u32 {\n    2\n}\n");
    git(dir, &["add", "src/lib.rs"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "5", "canal vira dois"]);
    assert!(ok, "commit ph5 via cccp deve avançar: {}", out);

    // Membros byte a byte iguais após o ciclo inteiro de commits.
    assert_eq!(
        fs::read_to_string(dir.join("crates/alfa/Cargo.toml")).unwrap(),
        ALFA_ORIGINAL
    );
    assert_eq!(
        fs::read_to_string(dir.join("crates/beta/Cargo.toml")).unwrap(),
        BETA_ORIGINAL
    );

    // A raiz sincronizou com o VERSION avançado pelo cccp.
    let version = fs::read_to_string(dir.join("VERSION")).unwrap();
    let version = version.trim();
    assert!(
        !version.is_empty() && version != "0.3.0",
        "VERSION deve ter avançado: {}",
        version
    );
    let root_content = fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    assert!(
        root_content.contains(&format!("version = \"{}\"", version)),
        "raiz deve espelhar o VERSION {}: {}",
        version,
        root_content
    );
}

#[test]
fn test_single_package_commit_syncs_as_always() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path();
    git_init(dir);
    write(
        dir,
        "Cargo.toml",
        "[package]\nname = \"solo-app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(dir, "VERSION", "0.1.0\n");
    write(dir, "src/lib.rs", "pub fn solo() {}\n");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "chore: init fixture"]);
    git(dir, &["checkout", "-b", "feat/999-solo"]);

    write(dir, "docs/spec.md", "# Spec da fixture\n");
    git(dir, &["add", "docs/spec.md"]);
    let (ok, out) = cccp(dir, &["commit", "-p", "3", "spec da fixture"]);
    assert!(ok, "commit ph3 via cccp deve avançar: {}", out);

    let version = fs::read_to_string(dir.join("VERSION")).unwrap();
    let version = version.trim();
    assert!(
        !version.is_empty() && version != "0.1.0",
        "VERSION deve ter avançado: {}",
        version
    );
    let root_content = fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    assert!(
        root_content.contains(&format!("version = \"{}\"", version)),
        "pacote único deve espelhar o VERSION {}: {}",
        version,
        root_content
    );
}
