# AGENTS.md — Memória Persistente do `central-duck-studing`

Este arquivo funciona como **pool de memória persistente entre chats** no Antigravity (carregado automaticamente como regra sempre ativa quando o workspace `C:\Users\albuq\Repositorios\central-duck-studing` está aberto).

---

## 1. Protocolo de Memória Contínua (Obrigatório em todo chat)

1. **Quando atualizar este arquivo:** Ao concluir qualquer alteração relevante de código, decisão de arquitetura, conclusão de fase ou resolução de erro/armadilha.
2. **Como manter compacto (limite técnico do Antigravity: 24 KB):**
   - Mantenha este arquivo **abaixo de 12 KB** (~150–250 linhas).
   - **Substitua/condense** o estado antigo em vez de acumular histórico infinito.
   - Mantenha no máximo as **últimas ~10 entradas** no Registro de Alterações (agrupando entradas antigas).
3. **Regra absoluta de segurança:** NUNCA escreva senhas, tokens, hashes reais de usuário ou `DATABASE_URL` neste arquivo.

---

## 1.5. Regra do Oráculo, Testes de Regressão e CI (Ciclo de Feedback Real)

1. **Todo erro vira um teste automatizado:** Sempre que encontrar um bug, regressão ou falha de compilação/lógica em runtime, **crie um teste automatizado que reproduza exatamente aquele erro** antes/junto com a correção — garantindo que o bug nunca volte silenciosamente.
2. **Oráculo objetivo obrigatório:** Nunca considere uma alteração "pronta" só por parecer certa; valide objetivamente rodando `cargo check --workspace --all-targets` e `cargo test --workspace` (0 erros e 0 warnings), além de validar endpoints/UI quando aplicável.
3. **Correção contínua com CI (GitHub Actions):** Quando um teste ou build falhar localmente ou no CI (`.github/workflows/ci.yml` ao dar `git push`), use o log real do erro para diagnosticar e corrigir a causa raiz iterativamente até tudo passar.
4. **Postura de direção iterativa:** A primeira versão é apenas ponto de partida — exija prova de funcionamento em cada ajuste antes de encerrar.

---

## 2. Resumo do Projeto & Preferências do Usuário

- **Projeto:** `central-duck-studing` — organizador acadêmico pessoal (disciplinas, tarefas/provas com prioridade automática "O que fazer hoje" e calculadora ponderada hierárquica de notas).
- **Idioma:** Português (Brasil) na UI, mensagens de erro amigáveis ao usuário e respostas no chat.
- **Perfil:** Estudante de Ciência da Computação (SPTech — 1º ano; regra de média ponderada pode mudar no 2º ano).
- **Repositório local:** `C:\Users\albuq\Repositorios\central-duck-studing` (Windows).
- **Repositório remoto privado:** `https://github.com/guilhermebalbuquerque/central-duck-studing.git` (branch `main`).
- **Alvos de execução:**
  - **v1:** Desktop nativo para **Windows** (PC principal) e **Linux** (notebook), conectado à API na nuvem.
  - **v2+:** App mobile (usando a mesma API REST) e bloco opcional de rotina diária/Pomodoro.

---

## 3. Arquitetura, Stack & Regras de Segurança

- **Cargo Workspace (3 crates):**
  - `crates/shared`: modelos de domínio (`Semester`, `Subject`, `Assessment`, `Task`), cálculo hierárquico de notas, presets acadêmicos, motor explicável de prioridade (`rank_tasks`) e DTOs.
  - `crates/server`: API REST em **Axum 0.8** + **SQLx 0.8** (queries em runtime `sqlx::query`; **não usar** macros `sqlx::query!` para permitir build sem banco vivo). Lê `PORT` -> `SERVER_PORT` -> `8080`.
  - `crates/desktop`: GUI nativa em **`iced` 0.13** + cofre do SO via **`keyring` 3** (`reqwest` usa `native-tls` no Windows e `rustls-tls` em `not(windows)`).
- **Infraestrutura Cloud (Free Tier sem cartão de crédito):**
  - **Banco:** PostgreSQL no **Neon** (TLS obrigatório `sslmode=require`).
  - **API Host:** **Render** (`render.yaml` + `Dockerfile` multi-stage rodando como usuário não-root `appuser`; tem cold start após 15 min de inatividade — tratado no cliente `iced`).
  - *Nota:* Koyeb foi descartado por exigir cartão + pré-autorização de \$29.
- **TLS por plataforma no `sqlx`:** Windows usa `tls-native-tls` (Schannel, sem depender de compilador C/`ring`); Linux/Docker usa `tls-rustls-ring-webpki`.
- **Regras obrigatórias de segurança:**
  - Cliente desktop/mobile **nunca** acessa o Postgres diretamente; `DATABASE_URL` existe só em `.env` local (ignorado no Git) e nas variáveis do servidor no Render.
  - Senhas com **Argon2id** (`password.len() >= 10`).
  - Sessões revogáveis por dispositivo: token aleatório de 256 bits (`OsRng`) enviado ao cliente; banco armazena apenas **hash SHA-256** (`sessions.token_hash`).
  - Rotas autenticadas extraem `user_id` via `AuthUser` e **toda query filtra estritamente por `user_id`**.
  - Rate limit no login/registro, limite de corpo HTTP (256 KB), headers de segurança (`nosniff`, `DENY`, `no-referrer`, `no-store`) e mensagens de erro genéricas (sem vazar SQL/stack trace).

---

## 4. Regras Acadêmicas Confirmadas

- **Nota mínima padrão de aprovação:** `DEFAULT_PASSING_GRADE = 6.0` (configurável por disciplina).
- **Árvore hierárquica de avaliações (`assessments.parent_id`):**
  - `TechnicalWithProject` (Slide 1): `Continuadas (40%)` -> `AC1 (25%)`, `AC2 (35%)`, `AC3 (40%)` -> cada AC com `Entregas (30%)`, `Integrada (30%)`, `Prática (40%)`; mais `Projeto Individual + Grupo (60%)`.
  - `TechnicalContinuadasOnly` (Slide 2): `AC1 (25%)`, `AC2 (35%)`, `AC3 (40%)` com as mesmas 3 subavaliações por AC (coluna "Integrada" repete a média das continuadas sem peso extra).
  - `Custom`: estrutura livre para qualquer nova regra no 2º ano.

---

## 5. Estado Atual das Fases, Ambiente & Pendências

- **MVP v1 + Redesign, Produção & Importador Moodle:**
  - **Domínio (`crates/shared`):** 16 testes unitários aprovados (notas hierárquicas, presets, prioridade e parser `moodle_import` multi-formato PT-BR com suporte a páginas `Ctrl+A` com/sem prazo, formatação estruturada sem `\t` e deduplicação).
  - **Backend (`crates/server`):** Migrations PostgreSQL, auth Argon2id/SHA-256, rate limit, CRUDs isolados por `user_id`, `/api/v1/today` (`tokio::try_join!`), `POST /api/v1/tasks/import` transacional em lote + utilitário `seed_moodle`.
  - **Desktop (`crates/desktop`):** Visual minimalista neutro (Claro/Escuro salvo no `keyring`), **farol semáforo**, ícone do pato (`duck-icon`), cache de disciplinas, UI otimista, renderização rica de instruções (seções, listas e tabelas alinhadas sem `□`) e painel recolhível **Importar do Moodle** (editor multi-linha + prévia com título/prazo editáveis).
  - **CI & Deploy:** `.github/workflows/ci.yml` (Ubuntu `cargo check` + `cargo test`), `Dockerfile`, `.dockerignore`, `render.yaml`, API **Live em produção no Render** (`https://central-duck-studing-api.onrender.com`, auto-deploy na `main`), `docs/SETUP_DEPLOY.md`, `README.md` profissional com galeria ativa (`docs/screenshots/{dark-mode,light-mode,subjects-grades}.png`).
- **Pendências do usuário:** Apontar o app desktop para `https://central-duck-studing-api.onrender.com`, testar o importador com texto real do Moodle SPTech e testar no notebook Linux quando estiver com ele.

---

## 6. Mapa de Arquivos & Registro de Alterações

- **Principais arquivos:** `Cargo.toml`, `LICENSE-MIT`, `LICENSE-APACHE`, `.env.example`, `.gitignore`, `.dockerignore`, `.github/workflows/ci.yml`, `Dockerfile`, `render.yaml`, `README.md`, `AGENTS.md`, `docs/{SETUP_DEPLOY.md,screenshots/*}`, `crates/shared/src/{lib,models,dto,grades,presets,priority,moodle_import}.rs`, `crates/server/{migrations/*,src/*,src/bin/seed_moodle.rs}`, `crates/desktop/{build.rs,assets/*,src/{main,api,storage}.rs,src/ui/{mod,theme,login,today,subjects,tasks}.rs}`.
- **Registro de alterações recentes:**
  - **2026-12-07:** MVP v1 completo aprovado com 14/14 testes (`b2b2acc`).
  - **2026-12-09 (1):** Seed das 6 disciplinas e 2 tarefas do Moodle (`2026/2`), ícone do pato, regra de Oráculo no `AGENTS.md` e CI no GitHub (`f95099b`).
  - **2026-12-10 (1):** Redesign minimalista neutro (Claro/Escuro), farol semáforo, correção de glifos + 20/20 testes e conclusão da tarefa `"Entrega imagens"` (prazo `23:59`, `status = 'done'`) no seed e no Neon (`6cbbbb0`).
  - **2026-12-10 (2):** Novo `README.md` profissional (`ee1ab2d`) e licença dupla `MIT OR Apache-2.0` (`c95a1b6`, `55b13dc`).
  - **2026-12-11 (1):** Deploy no Render (`https://central-duck-studing-api.onrender.com`, `200 OK`) + otimizações de desempenho (`tokio::try_join!`, validação de `DATABASE_URL`, cache de disciplinas, UI otimista, remoção do banner pulando no topo; `49ea9ba`, 23/23 testes).
  - **2026-12-11 (2):** Captura dos 3 prints pixel-perfect (`1280x840`) via `iced::window::screenshot` em `docs/screenshots/` (sem dados pessoais) e ativação da galeria no `README.md` (`cf8f17e`).
  - **2026-12-12 (1):** Importador **"Colar do Moodle"** completo (`shared::moodle_import`, `POST /api/v1/tasks/import` transacional com deduplicação, UI com `text_editor` e prévia revisável; `922c476`, `74bd922`). (SPTech bloqueia API e `.ics` -> `no export`.)
  - **2026-12-12 (2):** Formatação rica das instruções (`render_task_description` com seções, listas e tabelas alinhadas sem `□`/`\t`), âncora de curso em `Ctrl+A` eliminando `"SPTech"`/menu superior e título/prazo editáveis na prévia do importador (32/32 testes).
