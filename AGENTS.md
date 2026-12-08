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

- **Fases 0 a 5 concluídas (MVP v1):**
  - **Fase 0 & 1 (`crates/shared`):** Workspace Git/Cargo e domínio compartilhado com 9 testes unitários aprovados.
  - **Fase 2 & 3 (`crates/server`):** Migrations PostgreSQL, auth Argon2id/SHA-256, rate limit, CRUDs isolados por `user_id` e `/api/v1/today` com 5 testes unitários aprovados.
  - **Fase 4 (`crates/desktop`):** Interface nativa `iced` (Login/Registro, Hoje, Disciplinas & Notas, Todas as Tarefas) + armazenamento de token via `keyring`.
  - **Fase 5 (Deploy & Linux):** `Dockerfile`, `.dockerignore`, `render.yaml`, `docs/SETUP_DEPLOY.md` e `README.md`.
- **Verificação:** `cargo test --workspace` passou (14/14 testes: 9 em `shared`, 5 em `server`, 0 warnings) em Windows (`stable-x86_64-pc-windows-gnu`, `rustc 1.100.1`).
- **Pendências do usuário:** Criar projeto no Neon e configurar `.env` local com `DATABASE_URL`, rodar/testar localmente ou no Render, e fazer `git push` para o repositório privado quando quiser publicar.

---

## 6. Mapa de Arquivos & Registro de Alterações

- **Principais arquivos:** `Cargo.toml`, `.env.example`, `.gitignore`, `.dockerignore`, `Dockerfile`, `render.yaml`, `README.md`, `AGENTS.md`, `docs/SETUP_DEPLOY.md`, `crates/shared/src/{lib,models,grades,presets,priority,dto}.rs`, `crates/server/migrations/20260101000001_initial_schema.sql`, `crates/server/src/{main,config,error,security,rate_limit,state,auth}.rs`, `crates/server/src/routes/{mod,semesters,subjects,assessments,tasks,today}.rs`, `crates/desktop/src/{main,api,storage}.rs`, `crates/desktop/src/ui/{mod,login,today,subjects,tasks}.rs`.
- **Registro de alterações recentes:**
  - **2026-12-07:** Criação do workspace `central-duck-studing` e `crates/shared` (`72f386f`).
  - **2026-12-07:** Implementação e validação completa do MVP v1: `crates/server` (PostgreSQL + Argon2id + API REST), `crates/desktop` (`iced` + `keyring`), `Dockerfile`, `render.yaml`, `docs/SETUP_DEPLOY.md` e aprovação com 14/14 testes (`cargo test --workspace`, 0 warnings).
