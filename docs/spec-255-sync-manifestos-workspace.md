# Spec 255 — Sync de Manifestos Respeita o Versionamento Independente dos Membros do Workspace

> Ticket: cccp#255.
> Origem: frente de extração de crates do `lumen/burburinho` (sabatina de
> 2026-12-28), decisão de versionamento independente por crate registrada na
> norma GOST §10.10 (gost#127).
> Código afetado: `sync_project_manifests` em `src/semver_calc.rs`, chamado
> pelo fluxo de commit (`src/hook_runner.rs`), pelo release
> (`src/release.rs`) e por `write_version_file`.

## Problema

O cccp calcula uma única versão pro repositório e `sync_project_manifests`
varre o repo recursivamente (até 5 níveis) coletando todo `Cargo.toml`. Para
cada um, `update_cargo_toml_file` reescreve o `version = "..."` sob
`[package]` ou `[workspace.package]` **com a mesma versão calculada**.

Num workspace Cargo com versionamento independente por crate, qualquer
membro com versão literal própria tem a versão reescrita pra versão do repo a
cada commit via cccp — em silêncio. O versionamento independente vira ficção.

## A regra (quem é dono de qual versão)

- **O manifesto da raiz é o dono da versão do repo.** O sync continua
  escrevendo nele, como hoje: o `version` do `[package]` da raiz e, havendo
  `[workspace.package]`, o `version` dessa seção na raiz.
- **Membro de workspace é dono da própria versão.** Os `Cargo.toml` de
  membros do workspace — os diretórios declarados em `[workspace].members`
  da raiz (com globs expandidos) e não listados em `[workspace].exclude` —
  **não são tocados** pelo sync. Vale pro membro com versão literal própria
  e pro membro que herda (`version.workspace = true`): nenhum dos dois
  recebe escrita.
- **O pacote raiz nunca é membro de si mesmo pra efeito desta regra.** Se a
  raiz tem `[package]` e `[workspace]`, o manifesto da raiz sincroniza
  normalmente, ainda que o diretório raiz apareça (explícita ou
  implicitamente) entre os membros.
- **Sem workspace, nada muda.** Se não há `Cargo.toml` na raiz, ou a raiz
  não declara `[workspace]`, o sync se comporta exatamente como hoje: todo
  `Cargo.toml` encontrado na varredura sincroniza. Isso preserva o repo de
  pacote único e o repo cujo manifesto mora num subdiretório sem raiz
  (ex.: `libs/helper`), que seguem donos da versão do repo por ausência de
  declaração em contrário.
- **`package.json` está fora desta regra.** A sincronização de todos os
  `package.json` encontrados (monorepos JS) é comportamento deliberado e
  permanece inalterada; esta spec trata só de membros de workspace Cargo.

## Ambiguidade registrada: raiz virtual

Numa raiz **virtual** (só `[workspace]`, sem `[package]`), "pacote raiz" é
ambíguo. A leitura adotada, registrada aqui em vez de resolvida em silêncio:

- Havendo `[workspace.package]` na raiz, o `version` dessa seção é o dono da
  versão do repo e sincroniza — é dele que os membros herdeiros derivam.
- Não havendo `[package]` nem `[workspace.package]` na raiz, **nenhum**
  manifesto Cargo é dono da versão do repo: o sync não carimba nenhum
  `Cargo.toml` desse repo (os membros são donos das próprias versões, e o
  `VERSION` do repo segue existindo sem espelho em manifesto Cargo).

## Mecanismo

1. `sync_project_manifests` lê o `Cargo.toml` da raiz (se existir) com o
   parser TOML já usado pela ferramenta e extrai `[workspace].members` e
   `[workspace].exclude`.
2. Cada padrão de `members` vira um diretório-membro:
   - caminho literal → o próprio diretório;
   - padrão com `*` num segmento (ex.: `crates/*`) → os subdiretórios do
     prefixo literal cujo nome casa com o segmento e que contêm um
     `Cargo.toml`.
   Diretórios casados por `exclude` (mesma expansão) saem do conjunto.
3. O conjunto de manifestos protegidos é `{dir-membro}/Cargo.toml` pra cada
   diretório-membro, **menos** o manifesto da raiz. Na varredura, um
   `Cargo.toml` protegido é pulado — sem leitura de versão, sem escrita.
4. Todo o resto do fluxo (varredura, `package.json`, retorno da lista de
   modificados) permanece idêntico.

Falha de leitura/parse da raiz não é erro do sync: sem declaração de
workspace legível, vale o comportamento atual (item "Sem workspace, nada
muda") — a ferramenta nunca trava um commit por causa desta regra.

## Aceite (espelho do ticket)

1. Workspace com raiz (`0.3.0-dev.N`) + dois membros (`0.1.0`, `0.2.1`):
   após o sync, **só** o manifesto da raiz muda; os membros ficam byte a
   byte iguais.
2. Pacote único: sync idêntico ao atual (regressão sobre a suíte existente
   de `semver_calc`).
3. `[workspace.package]` na raiz sincroniza; membro que herda
   (`version.workspace = true`) segue herdando, sem escrita nele.
4. Raiz virtual sem `[workspace.package]`: nenhum `Cargo.toml` é carimbado
   (leitura adotada, item "Ambiguidade registrada").

## Mutação (fase 7)

Campanha sobre o diff (54 mutantes listados pelo cargo-mutants contra o
diff da branch): **50 mortos, 4 equivalentes documentados, 0 escapados**.
A campanha automatizada era inviável na taxa deste ambiente (precedente do
ciclo #249); foi concluída manualmente, mutante a mutante, sempre a partir
do backup íntegro de `src/semver_calc.rs`, rodando os alvos de sync
(`workspace_member_sync_test`, `cargo_toml_sync_test`,
`multi_manifest_sync_test`) — cada morte reconferida por construção.
Dois mutantes da cauda do glob (operadores do laço de estrelas finais de
`glob_segment_match`) escaparam da suíte inicial e foram mortos com o
teste novo `test_workspace_trailing_star_glob_matches_empty_suffix`.

Equivalentes (sobrevivem porque o comportamento observável é idêntico):

- `contains_glob` → `true` constante: sem curingas, o casamento glob
  degenera em igualdade exata de nome, e a porta `is_file` que o mutante
  passa a exigir também de membros literais é vazia — o alvo da proteção é
  o próprio manifesto cuja existência a porta testaria.
- `pi = star + 1` → `pi = star * 1` no retrocesso de `glob_segment_match`:
  o mutante reentra no ramo da estrela e chega ao mesmo estado
  (`pi = star + 1`, `retry`/`ti` inalterados) em um passo extra; diverge
  só com nome de diretório contendo `*` literal, patologia fora do
  contrato de membros de workspace.
- Filtro de segmentos com `&&` → `||` em `expand_workspace_pattern`: o
  mutante só manteria segmentos `""` ou `"."` a mais, e ambos são
  absorvidos — `join("")` é identidade e `normalize_path` remove
  componentes `.`.
- Porta do membro sem o `!` (`has_glob || is_file`): difere do original
  só onde o manifesto do membro não existe — caso em que proteger ou não
  é igualmente vazio, pois não há manifesto a carimbar.

## Mudança de comportamento registrada

O teste pré-existente `test_sync_workspace_members_cargo_toml`
(`tests/cargo_toml_sync_test.rs`) codificava o comportamento defeituoso
(membros carimbados com a versão do repo). Ele é reescrito neste ciclo pra
afirmar a regra desta spec — membros intactos. Os demais testes de sync
(pacote único, `[workspace.package]`, `libs/`, `package.json`, blacklist)
seguem como estão e funcionam como regressão do item "nada muda".
