# Spec 249 — Classe de Isenção de Vermelho: Aceite sobre Comportamento já Entregue

> Ticket: cccp#249 (dependência de ferramenta do lumen/gost#112)
> Norma de origem: GOST §5.1, Cláusula 6 (terceira forma de exceção geral) e
> ressalva do Portão Mecânico da Fase 4 no §5.3.
> Guarda afetada: spec-207 (`docs/spec-207-prova-de-vermelho-fase-4.md`).

## Problema

A norma reconhece a classe **aceite sobre comportamento já entregue**: quando
o objeto do ciclo é aceite de degrau — a prova, por roteiro de aceite, de
comportamento **já mergeado** à `main` —, a prova de vermelho da Fase 4 é
estruturalmente impossível, porque o roteiro passa contra a árvore anterior
justamente por provar o que já está entregue. A guarda da spec-207 não
reconhece a classe: barra a Fase 4 com `ERR_RED_PROOF_BORN_GREEN` e, superada
a Fase 4, a Fase 5 cobra em cadeia o carimbo `Red-Proof:`, que só a guarda
grava quando mede um vermelho. Os ciclos burburinho#80 e burburinho#100 só
fecharam com `--force` nomeado, caso a caso — exatamente a trava que a norma
mandou identificar em vez de forçar ("a regra não pode forçar a gente a
inventar teste desnecessário").

## Mecanismo (o que esta spec implementa)

### 1. Declaração da classe

A classe é declarada por uma linha no **corpo** do commit, neste formato
canônico (o marcador espelha o nome da classe na SPEC):

```
Aceite-Classe: aceite-sobre-comportamento-entregue <identificação do comportamento>
```

- A declaração consta do corpo do commit da **Fase 3** e é **reafirmada** no
  corpo do commit da **Fase 4**, como manda a Cláusula 6.
- A identificação do comportamento já entregue é **obrigatória e não vazia**
  (texto livre após o token da classe); declaração sem identificação não
  enquadra.
- A guarda só reconhece a classe com as **duas** declarações: a da Fase 3,
  lida do histórico da branch, e a reafirmação, lida do corpo do commit da
  Fase 4 em curso.

### 2. Prova substituta na Fase 4

A guarda executa os testes novos contra a árvore anterior com a mesma
maquinaria da spec-207 (formas Rust e shell), e decide:

- **Algum teste falha** → há vermelho honesto: vale o caminho comum da
  spec-207 (`Red-Proof:`), e a declaração da classe é inerte.
- **Todos passam** (o "nasce verde" que hoje barra):
  - com a classe declarada (Fase 3 + reafirmação na Fase 4) → a guarda
    registra o registro substituto (item 3) e o commit **avança sem
    `--force`**;
  - sem a declaração completa → `ERR_RED_PROOF_BORN_GREEN`, como hoje.
- **Nenhum teste identificável** → `ERR_RED_PROOF_NO_TESTS`, como hoje: a
  classe não dispensa o roteiro de aceite.

### 3. Registro substituto

Trailer gravado **pela guarda** no commit da Fase 4 (nunca à mão), no mesmo
formato verificável do `Red-Proof:`:

```
Aceite-Proof: pre=<sha-curto-de-HEAD> tests=<total> passed=<nome1,nome2>
```

`passed=` lista **todos** os testes executados contra a árvore anterior
(todos verdes — é esse o fato provado); na forma shell, são os caminhos sob
`tests/`. `pre` é o SHA de HEAD no momento da prova (o pai do commit ph4),
conferível a partir do histórico.

### 4. Efeito em cadeia na Fase 5

O portão da Fase 5 localiza o commit ph4 mais recente da branch:

- com `Red-Proof:` → conferência atual da spec-207, inalterada;
- com `Aceite-Proof:` → confere `pre` contra o pai real do ph4 (divergência
  → `ERR_ACEITE_PROOF_DIVERGENT`) e **reexecuta os testes de `passed=` na
  árvore atual, exigindo todos verdes** (algum falhando →
  `ERR_ACEITE_PROOF_NOT_GREEN`, nomeando os que falham). Nenhum artefato
  derivado do vermelho é cobrado — é o efeito em cadeia da Cláusula 6;
- sem nenhum dos dois registros → `ERR_RED_PROOF_MISSING`, como hoje.

### 5. Verificação a partir do histórico

A função pública `verify_aceite_proof_from_history` valida estruturalmente a
prova da classe a partir dos commits da branch: existe commit ph4 com
`Aceite-Proof:` cujo `pre` bate com o pai real, a declaração da classe
consta do corpo desse ph4 e de um commit ph3 anterior do mesmo ciclo, e
existe commit ph5 posterior. `verify_red_proof_from_history` não muda.

### 6. Corpo do commit pela ferramenta

`cccp commit --body` passa a ser incluído na mensagem final do commit
(assunto, corpo e trailers, nessa ordem). Sem esse canal, a declaração
normativa no corpo é inexprimível pela ferramenta — hoje a opção é aceita e
descartada no caminho de commit com fase. Sem `--body`, a mensagem é
idêntica à atual.

## Fronteiras e decisões

- A classe **não é fast-track**: nenhuma fase é isentada além do portão do
  vermelho. Fases 6 a 9, portão da Fase 7 e hygiene seguem integrais.
- A classe **não é waiver** (§14.2 da SPEC): é identificação normativa de um
  caso, auditável no histórico pelas declarações e pelo trailer.
- `--force` permanece a válvula documentada, só com autorização nomeada,
  por uso — este ciclo não o usa.
- Commits `chore`/`ci`/`build` seguem isentos dos portões, como hoje.
- Múltiplos commits ph4: vale o mais recente, como na spec-207; cada ph4 da
  classe exige a sua reafirmação no próprio corpo.

## Leituras adotadas (pontos que a norma não mecaniza)

- **Marcador e trailer literais** (`Aceite-Classe:` / `Aceite-Proof:`) são
  definidos nesta spec, espelhando o nome da classe na SPEC e o formato do
  `Red-Proof:` — a norma prescreve a declaração e o registro, não a grafia.
- **Conferência mecânica da prova substituta:** a norma diz que a guarda
  confere "a presença e o registro" do roteiro verde. Mecanicamente, a
  guarda confere (a) as duas declarações e (b) o verde integral dos testes
  novos contra a árvore anterior — a evidência executável de que o
  comportamento já estava entregue. O roteiro contra o binário real é o
  conteúdo desses testes no projeto do ciclo; a Fase 5 o confere de novo,
  verde, na árvore atual.
- **Vermelho parcial** (algum teste novo falha na árvore anterior) segue o
  caminho comum: a classe só se aplica quando o vermelho é estruturalmente
  impossível, isto é, verde integral.

## Contrapartida de catálogo

A regra GOSPLAN-016 (auditoria `git-history` do `Red-Proof:`, avaliada pelo
lunokhod) precisa reconhecer a classe do mesmo jeito, senão o
`cccp check --strict` reprova o histórico que as guardas locais aprovaram.
Ticket irmão: **lunokhod#44**.

## Critério de aceite (do ticket)

- Ciclo de aceite sintético, dirigido pelo binário em repo de teste: Fase 3
  declara a classe, Fase 4 com roteiro nascido verde e reafirmação avança
  **sem `--force`** com o trailer `Aceite-Proof:` no commit; Fase 5 avança
  sem `Red-Proof:`.
- Ciclo comum intacto: teste nascido verde **sem** declaração continua
  barrado na Fase 4 (`ERR_RED_PROOF_BORN_GREEN`); Fase 5 sem nenhum registro
  continua barrada (`ERR_RED_PROOF_MISSING`); vermelho honesto e a
  conferência da Fase 5 seguem como na spec-207.
