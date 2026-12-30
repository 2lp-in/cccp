# Spec 207 — Prova de Vermelho no Commit da Fase 4 e Registro Verificável

> Ticket: cccp#207 (pacote de revisão da norma, macro lumen/gost#50)
> Norma de origem: GOST §5.3 (ciclo DD-TDD), fase 4 = "teste comprovadamente falho".

## Problema

Hoje a fase 4 é declaratória: o commit `(ref #<id> - ph4)` afirma que os testes
novos falham contra a árvore anterior, mas nada executa essa prova nem deixa
registro conferível. Um teste que já nasce verde (não prova nada) atravessa o
ciclo sem barreira, e a fase 5 não confere que os mesmos testes ficaram verdes.

## Semântica por stack (cccp#236, forma definida em lunokhod#38; precedência pelo conteúdo do ciclo em cccp#251, forma em lunokhod#43)

A prova é executável **por família de testes**, e a forma se decide **pelo
conteúdo do ciclo** — os testes novos/alterados que o stage da fase 4
carrega —, não pela raiz do repo. A extração é determinística, por família,
sem heurística:

- **Família Rust** — nomes extraídos de `#[test]`/`#[tokio::test]` no diff
  do stage, como na forma original desta spec.
- **Família shell** — arquivos **executáveis** sob `tests/` novos/alterados
  no stage, nomeados pelo caminho relativo à raiz (ex.:
  `tests/contrato.sh`; subdiretórios valem). O conjunto da prova é o das
  **suítes** entre eles: executável que outra peça da árvore de testes
  carrega é massa de teste (fixture), não prova — ver "Conjunto da prova
  da família shell (cccp#267)".

A decisão é a tabela:

| Conteúdo do stage da ph4 | Forma |
|---|---|
| só família Rust | Rust (a forma original, inalterada) |
| só família shell | shell — **também com `Cargo.toml` na raiz** (repo híbrido) |
| as duas famílias | mista: cada família provada no seu caminho |
| nenhuma família | recusa nomeada (abaixo) |

Formas:

1. **Rust** — vale a forma original desta spec (extração de nomes de
   `#[test]`, execução via `cargo test`), inalterada.
2. **Shell** — vale a forma shell:
   - **fase 4**: os testes novos/alterados do stage são copiados (versão
     staged) para o worktree da árvore anterior e executados **diretamente
     pelo caminho**; **vermelho = código de saída ≠ 0**; pelo menos um
     vermelho é exigido, senão `ERR_RED_PROOF_BORN_GREEN`; nenhum teste
     identificável → `ERR_RED_PROOF_NO_TESTS`;
   - o trailer `Red-Proof:` é o mesmo da forma Rust, com `failed=` listando
     os **caminhos** que saíram ≠ 0;
   - **fase 5**: cada nome de `failed=` é reexecutado **no caminho da sua
     família** (ver forma mista) e deve passar; algum falhando →
     `ERR_RED_PROOF_STILL_RED` nomeando os que falham. Nome de suíte shell
     **nunca** é reexecutado como filtro de `cargo test`.
3. **Mista** — as duas famílias são provadas, cada uma no seu caminho,
   contra a mesma árvore anterior, e o registro é **único**: `tests=` soma
   as famílias e `failed=` une os vermelhos das duas. Cada família presente
   precisa de ao menos um vermelho: família inteira verde ao lado de outra
   vermelha → `ERR_RED_PROOF_BORN_GREEN` nomeando a família que nasceu
   verde. As duas famílias inteiras verdes são o nascido-verde comum (e a
   classe de isenção do gost#112 se aplica como nas formas puras). Na fase
   5, o espelho é **por nome**: caminho sob `tests/` executa direto pelo
   caminho; nome sem `/` executa via `cargo test` — a presença de
   `Cargo.toml` na raiz não desvia caminho shell para o cargo, e nome de
   família Rust em repo sem `Cargo.toml` é recusado com
   `ERR_RED_PROOF_UNSUPPORTED` nomeando a stack detectada.
4. **Sem prova possível** — nenhuma família no stage: `ERR_RED_PROOF_NO_TESTS`;
   exceção nomeada: repo sem `Cargo.toml`, sem executáveis sob `tests/` e
   com marcador de stack sem forma → `ERR_RED_PROOF_UNSUPPORTED` nomeando
   a stack detectada (marcadores conhecidos: `package.json` → node,
   `go.mod` → go, `pyproject.toml` → python, `composer.json` → php; sem
   marcador, "desconhecida"). Nunca silêncio, nunca aprovação vazia.

A versão anterior desta semântica (cccp#236) decidia pela raiz —
`Cargo.toml` na raiz decidia por Rust mesmo com suítes shell sob `tests/` —
e deixou de fora o repo híbrido que motivou a forma shell (bancada
e2e_ap_federation, e2e#118): é a precedência que este ticket substitui.

## Desenho

### Fase 4 (commit `-p 4`) — prova executada

Antes de gravar o commit da fase 4, o cccp:

1. Lê o stage (`git diff --cached`) e extrai os **nomes dos testes novos ou
   alterados**:
   - linhas adicionadas com `#[test]` / `#[tokio::test]` seguidas de `fn <nome>`;
   - cabeçalhos de hunk do diff (`@@ ... @@ fn <nome>`) — função que envolve
     uma alteração (teste modificado);
   - linhas `fn <nome>` adicionadas.
   Os nomes extraídos são **candidatos**: só entra no registro o nome que
   for teste de verdade no conteúdo staged do mesmo arquivo — ver
   "Nomes da prova: só testes de verdade (cccp#254)".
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
   Red-Proof: pre=<sha-curto-de-HEAD> tests=<total> failed=<nome1,nome2> fp=<impressão-digital>
   ```

   `pre` é o SHA de HEAD no momento da prova — que é o pai do commit ph4,
   conferível depois a partir do histórico. `fp` é a impressão digital do
   conteúdo da mudança da fase 4 (ver "Linhagem da prova após reescrita do
   histórico"), cunhada no mesmo ato, sobre o diff do stage.

### Fase 5 (commit `-p 5`) — conferência

Antes de gravar o commit da fase 5, o cccp:

1. Localiza o commit ph4 mais recente da branch e lê o trailer `Red-Proof:`.
   Sem trailer → **recusa** com `ERR_RED_PROOF_MISSING` (a prova da fase 4
   não foi registrada).
2. Confere a linhagem da prova contra o commit ph4 atual: `pre` igual ao
   pai real (prefixo de SHA) confere; `pre` diferente só confere pela
   impressão digital `fp`, como define "Linhagem da prova após reescrita
   do histórico". Sem nenhuma das duas conferências → recusa com
   `ERR_RED_PROOF_DIVERGENT`.
3. Reexecuta, na árvore atual, cada teste listado em `failed=` e **exige que
   todos passem**. Qualquer um ainda vermelho → **recusa** com
   `ERR_RED_PROOF_STILL_RED`. Nome registrado que não casa nenhum teste da
   árvore atual é **registro defeituoso** → **recusa** com
   `ERR_RED_PROOF_UNKNOWN_TEST`, nomeando o registro — ver "Nomes da prova:
   só testes de verdade (cccp#254)".

### Universo de execução da família Rust (cccp#260)

A execução via `cargo test` — na prova da fase 4 e no espelho da fase 5 —
cobre **o mesmo universo em que os testes foram registrados**: quando o
`Cargo.toml` da raiz declara a tabela `[workspace]`, a execução é
`cargo test --workspace -- <nome>`; sem `[workspace]` na raiz (pacote
único), é `cargo test -- <nome>`, inalterado. A detecção é determinística,
a partir do manifesto da raiz, sem heurística.

Sem isso, num workspace cuja raiz é um pacote, o `cargo test` puro (mesmo
com `--all-targets`) só coleta os alvos do pacote raiz e os testes de
crates membros nunca executam: na fase 5 eles seriam reportados como ainda
vermelhos para sempre (`ERR_RED_PROOF_STILL_RED` sem causa real na árvore),
e na fase 4 o vermelho deles seria por ausência de coleta, não por
execução. Os dois lados da prova usam o mesmo executor, então o universo é
um só: o do registro.

### Verificação a partir do histórico (CI)

A função pública `verify_red_proof_from_history` recebe a lista de commits da
branch `(sha, pai, mensagem, impressão digital do diff)` e valida
estruturalmente a prova: existe commit ph4 com trailer, a linhagem confere
(`pre` igual ao pai do ph4, ou `fp` igual à impressão digital do diff atual
do ph4) e existe commit ph5 posterior. A impressão digital de cada commit é
calculada por quem monta o histórico, a partir do git (`git diff <pai>
<commit>` canonizado como na cunhagem); commit sem diff calculável carrega
impressão vazia e só confere por `pre`. É a repetição da prova que a CI faz
a partir do histórico, sem reexecutar a árvore antiga; a reexecução viva
acontece no portão da fase 5.

## Linhagem da prova após reescrita do histórico (cccp#276)

A conferência original amarrava a prova à identidade do pai: `pre` tinha
que ser o pai do commit ph4. Mas o rebase pré-merge é fluxo normal da
fábrica — a branch rebaseia sobre a main a cada merge vizinho — e o rebase
reescreve o commit ph4: pai novo, hash novo, **o mesmo conteúdo**. A guarda
declarava `ERR_RED_PROOF_DIVERGENT` sobre uma prova íntegra, sem caminho
sem `--force` (caso real: mandu#129, 2026-12-30 — a ph4 rebaseada tinha o
mesmo conteúdo da registrada e a fase 5 barrou mesmo assim). A assimetria:
a prova é **da branch**, mas a guarda a tratava como se fosse **do commit
exato**.

A prova passa a se validar pelo **conteúdo/linhagem**, não pela identidade
do hash do pai:

- **Impressão digital (`fp`)**: no ato da fase 4, o cccp canoniza o diff do
  stage e grava o hash no trailer. A canonização é determinística: para
  cada arquivo do diff, na ordem do diff, entram só as linhas removidas e
  adicionadas (com o sinal), precedidas do caminho do arquivo. Ficam fora:
  linhas de contexto, cabeçalhos de hunk e números de linha (é o que o
  rebase muda sem mudar o conteúdo) e os arquivos de metadado de versão —
  `VERSION`, `Cargo.toml` e `Cargo.lock`, por nome, em qualquer diretório —
  cujos carimbos de versão o próprio cccp aplica ao gravar o commit, depois
  da prova. O hash é SHA-256 sobre essa forma canônica, truncado nos
  primeiros 16 hexadecimais.
- **Conferência**: vale a primeira que casar —
  1. `pre` igual ao pai real do commit ph4 (prefixo de SHA): o caminho de
     sempre, para histórico não reescrito;
  2. `pre` diferente, mas o trailer carrega `fp` e a impressão digital
     recalculada sobre o diff atual do commit ph4 (`git diff <pai> <ph4>`,
     mesma canonização) é igual: a linhagem sobreviveu à reescrita — o
     conteúdo provado é o mesmo, só o pai mudou.
  Sem nenhuma das duas → `ERR_RED_PROOF_DIVERGENT`, como antes.
- **O fail-fast fica de pé**: o que a conferência por conteúdo barra é
  exatamente a divergência real — conteúdo de teste alterado depois da
  prova (o diff do ph4 muda, `fp` não casa) e trailer transplantado de
  outro ciclo (o diff de destino é outro, `fp` não casa). E a conferência
  de conteúdo da fase 5 não muda: os nomes de `failed=` são reexecutados e
  exigidos verdes, como sempre.
- **Trailers sem `fp`** (cunhados antes desta mudança): só conferem por
  `pre`; rebaseados, divergem — sem compatibilidade silenciosa (fail-fast
  anti-legado, GOST §2.3). Ciclo em voo nessa situação sai por novo commit
  ph4 com a guarda nova ou pelo `--force` nomeado daquele ciclo, como já
  era o rito dos registros anteriores a esta spec.
- O trailer `Aceite-Proof:` (spec-249) compartilha o mecanismo do `pre` e,
  por construção, o mesmo defeito após rebase; ele **não** é alterado por
  este ticket — a extensão da impressão digital à classe de isenção fica
  registrada como decisão pendente, fora deste escopo.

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

## Conjunto da prova da família shell (cccp#267)

Nem todo executável sob `tests/` é uma suíte. Repositórios shell organizam
**massa de teste** — dublês de comandos externos (`curl`, `docker`, …) e
ajudantes que as suítes carregam ao montar o ambiente. Executado sozinho, o
dublê morre por desenho (o ambiente que a suíte monta não existe), então
tratá-lo como prova grava no trailer um "vermelho" que nunca fica verde: a
fase 5 barra com `ERR_RED_PROOF_STILL_RED` sem causa real na árvore
(medido ao vivo na bancada e2e_ap_federation, ciclo do e2e#130, com o
cccp 3.3.0: a ph4 passou sem `--force`, mas a ph5 cobrou os stubs
`tests/stubs/docker.sh` e `tests/stubs/lemmy-curl.sh` como se fossem
suítes).

O conjunto da prova é o das **suítes**, definido estruturalmente a partir
do stage e da árvore de testes indexada, sem heurística de nome ou de
diretório:

- **fixture** — executável sob `tests/` **referenciado por outro arquivo
  executável** da árvore de testes: pelo caminho relativo à raiz
  (`tests/stubs/docker.sh`), pelo caminho relativo a `tests/`
  (`stubs/docker.sh`) ou, quando o nome é único entre os candidatos, pelo
  nome do arquivo (`docker.sh`). É a peça que outra peça carrega.
- **suíte** — executável sob `tests/` que nenhuma outra peça referencia:
  é o ponto de entrada que a prova executa.

Consequências:

- a fase 4 executa e registra **só as suítes**; as fixtures staged são
  copiadas para o worktree da árvore anterior como suporte (as suítes as
  carregam durante a prova), mas não são executadas como prova nem entram
  no trailer — `tests=` e `failed=` contam suítes;
- um stage que carrega **só fixtures** não carrega família shell: sem
  suíte (e sem família Rust), a recusa é `ERR_RED_PROOF_NO_TESTS`, como
  qualquer stage sem teste identificável;
- a fase 5 não muda: ela confere o **registro** — reexecuta os nomes de
  `failed=` e exige todos verdes. O conjunto certo nasce na fase 4, e o
  espelho segue sendo o trailer.

## Nomes da prova: só testes de verdade (cccp#254)

A extração de nomes a partir do diff produz **candidatos**, não testes. O
cabeçalho de hunk nomeia a função que envolve o início do hunk segundo a
heurística de contexto do git — dentro de um arquivo de teste, essa função
é rotineiramente uma **ajudante** (`fn` comum, sem `#[test]`: `level` no
fera-do-futebol#66, `memoria_com_mensagens` no lauda#314, `unb64` e
`servidor_falso_com_perfil` no meirinha#27) ou a ajudante em cuja vizinhança
o teste novo foi inserido (`start_instance_at` no trama#101). Registrar um
desses nomes no trailer condena o ciclo: o filtro `cargo test -- <nome>`
não executa teste nenhum para ele, e a conferência da fase 5 o declara
vermelho para sempre (`ERR_RED_PROOF_STILL_RED` sem causa real na árvore).
Os quatro tickets — cccp#254, cccp#258, cccp#271, cccp#274 — são **uma raiz
só**: nome que não é teste entra na prova e não consegue mais sair.

Regras da captura e da conferência:

1. **Nome só entra se for teste de verdade no conteúdo staged**: o nome
   candidato (das linhas adicionadas com atributo, dos cabeçalhos de hunk
   ou das linhas `fn` adicionadas) precisa corresponder, **no mesmo
   arquivo**, a uma `fn` marcada com `#[test]` / `#[tokio::test]` no
   conteúdo staged daquele arquivo. Função ajudante nunca entra, venha de
   onde vier o candidato. O teste modificado continua coberto: o cabeçalho
   de hunk o nomeia e o conteúdo staged confirma o atributo.
2. **O veredito da execução é classificado, não booleano**: cada execução
   `cargo test -- <nome>` se classifica em — **passou** (≥ 1 teste
   executado e verde); **executou e falhou**; **casou só teste ignorado**
   (sem verde provado, como hoje); **não casou teste nenhum** (processo com
   sucesso e todas as linhas `test result:` em zero); ou **não executou**
   (nenhuma linha `test result:` — erro de compilação ou falha do próprio
   cargo). "Não provou verde" não é sinônimo de "falhou": sem a distinção,
   o erro de compilação da árvore anterior carimbava `failed=` até com o
   nome da ajudante (cccp#254).
3. **Na fase 4, nome que não casa teste nenhum sai do registro**, com aviso
   nomeado no ato: ele não é um teste executável naquela árvore, e
   registrá-lo como vermelho fabricaria prova. Se todos os candidatos
   saírem, a fase 4 recusa com `ERR_RED_PROOF_NO_TESTS` nomeando a causa.
   O erro de compilação na árvore anterior continua vermelho legítimo
   **para os testes de verdade** (a API ainda não existe — é o vermelho
   clássico do DD-TDD).
4. **Na fase 5, nome registrado que não casa teste nenhum é registro
   defeituoso**, não teste vermelho: a conferência recusa com
   `ERR_RED_PROOF_UNKNOWN_TEST` (na família do aceite,
   `ERR_ACEITE_PROOF_UNKNOWN_TEST`), nomeando o registro defeituoso e o
   remédio — refazer a fase 4 com a captura corrigida. Registro cunhado por
   versão anterior, com nome de ajudante no trailer, ganha diagnóstico
   honesto em vez de vermelho eterno; os nomes que são testes de verdade
   continuam exigidos verdes, um a um.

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
- Rebase da branch entre a fase 4 e a fase 5 **não** invalida a prova: a
  linhagem confere pela impressão digital do conteúdo (cccp#276). Alterar
  o conteúdo dos testes depois da fase 4 continua divergência nomeada.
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
