# Spec 207 — Prova de Vermelho no Commit da Fase 4 e Registro Verificável

> Ticket: cccp#207 (pacote de revisão da norma, macro lumen/gost#50)
> Norma de origem: GOST §5.3 (ciclo DD-TDD), fase 4 = "teste comprovadamente falho".

## Problema

Hoje a fase 4 é declaratória: o commit `(ref #<id> - ph4)` afirma que os testes
novos falham contra a árvore anterior, mas nada executa essa prova nem deixa
registro conferível. Um teste que já nasce verde (não prova nada) atravessa o
ciclo sem barreira, e a fase 5 não confere que os mesmos testes ficaram verdes.

## Semântica por stack (cccp#236, forma definida em lunokhod#38)

A prova é executável **por tipo de projeto**, com detecção determinística,
nesta ordem, sem heurística de conteúdo:

1. **Rust** — existe `Cargo.toml` na raiz. Vale a forma original desta spec
   (extração de nomes de `#[test]`, execução via `cargo test`), inalterada.
2. **Shell** — não existe `Cargo.toml` na raiz **e** há arquivos executáveis
   sob `tests/` envolvidos no ciclo. Vale a forma shell:
   - **teste** é cada arquivo **executável** sob `tests/`, nomeado pelo seu
     caminho relativo à raiz (ex.: `tests/contrato.sh`; subdiretórios valem);
   - **fase 4**: os testes novos/alterados do stage são copiados (versão
     staged) para o worktree da árvore anterior e executados **diretamente
     pelo caminho**; **vermelho = código de saída ≠ 0**; pelo menos um
     vermelho é exigido, senão `ERR_RED_PROOF_BORN_GREEN`; nenhum teste
     identificável → `ERR_RED_PROOF_NO_TESTS`;
   - o trailer `Red-Proof:` é o mesmo da forma Rust, com `failed=` listando
     os **caminhos** que saíram ≠ 0;
   - **fase 5**: os testes de `failed=` são executados diretamente pelo
     caminho na árvore atual e devem sair **0**; algum ≠ 0 →
     `ERR_RED_PROOF_STILL_RED` nomeando os que falham. Nome de suíte shell
     **nunca** é reexecutado como filtro de `cargo test`.
3. **Não suportado** — nenhum dos dois: `ERR_RED_PROOF_UNSUPPORTED`
   nomeando a stack detectada (marcadores conhecidos: `package.json` →
   node, `go.mod` → go, `pyproject.toml` → python, `composer.json` → php;
   sem marcador, "desconhecida"). Nunca silêncio, nunca aprovação vazia.

A precedência é parte da forma: `Cargo.toml` na raiz decide por Rust mesmo
que existam scripts sob `tests/`.

## Desenho

### Fase 4 (commit `-p 4`) — prova executada

Antes de gravar o commit da fase 4, o cccp:

1. Lê o stage (`git diff --cached`) e extrai os **nomes dos testes novos ou
   alterados**:
   - linhas adicionadas com `#[test]` / `#[tokio::test]` seguidas de `fn <nome>`;
   - cabeçalhos de hunk do diff (`@@ ... @@ fn <nome>`) — função que envolve
     uma alteração (teste modificado).
2. Se nenhum teste for identificado → **recusa** com
   `ERR_RED_PROOF_NO_TESTS` (fail-fast, GOST §2.3).
3. Cria um **worktree temporário em HEAD** (a árvore anterior à mudança),
   copia para ele a versão staged dos arquivos de teste
   (arquivos sob `tests/` ou cujo conteúdo staged contém `#[test]`) e roda
   cada teste novo ali (`cargo test -- <nome>`, projeto Rust).
4. **Exige vermelho**: pelo menos um teste novo deve falhar na árvore anterior
   (falha de asserção **ou** erro de compilação por API ainda inexistente —
   os dois são vermelho legítimo). Se todos passarem, o teste nasceu verde e
   o commit é **barrado** com `ERR_RED_PROOF_BORN_GREEN`, sem gravar commit.
5. Registra a prova no corpo do commit da fase 4, em trailer verificável:

   ```
   Red-Proof: pre=<sha-curto-de-HEAD> tests=<total> failed=<nome1,nome2>
   ```

   `pre` é o SHA de HEAD no momento da prova — que é o pai do commit ph4,
   conferível depois a partir do histórico.

### Fase 5 (commit `-p 5`) — conferência

Antes de gravar o commit da fase 5, o cccp:

1. Localiza o commit ph4 mais recente da branch e lê o trailer `Red-Proof:`.
   Sem trailer → **recusa** com `ERR_RED_PROOF_MISSING` (a prova da fase 4
   não foi registrada).
2. Confere `pre` contra o pai real do commit ph4 (prefixo de SHA). Divergência
   → `ERR_RED_PROOF_DIVERGENT`.
3. Reexecuta, na árvore atual, cada teste listado em `failed=` e **exige que
   todos passem**. Qualquer um ainda vermelho → **recusa** com
   `ERR_RED_PROOF_STILL_RED`.

### Verificação a partir do histórico (CI)

A função pública `verify_red_proof_from_history` recebe a lista de commits da
branch `(sha, pai, mensagem)` e valida estruturalmente a prova: existe commit
ph4 com trailer, `pre` bate com o pai do ph4 e existe commit ph5 posterior.
É a repetição da prova que a CI faz a partir do histórico, sem reexecutar a
árvore antiga; a reexecução viva acontece no portão da fase 5.

## Classe de isenção — aceite sobre comportamento já entregue (cccp#249)

A GOST §5.1, Cláusula 6, reconhece a classe **aceite sobre comportamento já
entregue** (lumen/gost#112): em ciclo de aceite de degrau, o roteiro passa
contra a árvore anterior por provar comportamento já mergeado, e o vermelho
é estruturalmente impossível. Para um ciclo com a classe **declarada** no
corpo dos commits da Fase 3 e da Fase 4 (`Aceite-Classe:
aceite-sobre-comportamento-entregue <identificação>`), o verde integral na
árvore anterior deixa de ser `ERR_RED_PROOF_BORN_GREEN`: a guarda registra
o trailer substituto `Aceite-Proof: pre=<sha> tests=<n> passed=<nomes>` e a
Fase 5 o confere em cadeia, sem cobrar `Red-Proof:`. Sem a declaração
completa, esta spec vale integralmente. O mecanismo completo é a
`docs/spec-249-classe-aceite-comportamento-entregue.md`.

## Fronteiras e decisões

- **Executores suportados**: projetos Rust (`cargo test`) e projetos shell
  (execução direta dos arquivos executáveis sob `tests/`), conforme a
  semântica por stack acima. Projeto de stack sem forma definida é recusado
  com `ERR_RED_PROOF_UNSUPPORTED` nomeando a stack detectada — nunca
  silêncio.
- **`--force` continua sendo a válvula documentada** do ciclo: pula os
  portões de fase (inclusive este), como já faz com as demais travas.
- **Commits `chore`/`ci`/`build`** seguem isentos (não têm fase 4/5).
- Múltiplos commits ph4: vale o **mais recente** (cada commit ph4 prova os
  testes que ele próprio introduz; o portão da fase 5 confere o último).
- O worktree temporário é removido em todos os caminhos (sucesso, vermelho
  recusado, erro) — nenhum estado parcial fica no repositório.
- Bootstrap: ciclos abertos antes desta spec não têm trailer; o portão da
  fase 5 os recusa com `ERR_RED_PROOF_MISSING` e a saída é `--force`
  registrado ou novo commit ph4 com a prova. É o comportamento fail-fast
  deliberado da norma.

## Critério de aceite (do ticket)

- Ciclo demonstrado em repo de teste (teste de integração dirigindo o
  binário): teste que já nasce verde é barrado na fase 4; teste vermelho
  legítimo avança, com trailer no commit; fase 5 é barrada enquanto o teste
  segue vermelho e avança quando ele fica verde.
