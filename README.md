<div align="center">

<img src="crates/desktop/assets/duck-icon.png" alt="Logo Central Duck Studing" width="112" />

# Central Duck Studing

**Organizador acadêmico multiplataforma escrito 100% em Rust — com cliente desktop nativo, calculadora hierárquica de notas e motor explicável de prioridade diária.**

[![CI](https://github.com/guilhermebalbuquerque/central-duck-studing/actions/workflows/ci.yml/badge.svg)](https://github.com/guilhermebalbuquerque/central-duck-studing/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/guilhermebalbuquerque/central-duck-studing?style=flat-square&label=Release)](https://github.com/guilhermebalbuquerque/central-duck-studing/releases/latest)
![Rust](https://img.shields.io/badge/Rust-2021-18181B?style=flat-square&logo=rust&logoColor=white)
![Axum](https://img.shields.io/badge/Axum-0.8-18181B?style=flat-square&logo=rust&logoColor=white)
![SQLx](https://img.shields.io/badge/SQLx-0.8-18181B?style=flat-square&logo=postgresql&logoColor=white)
![Iced](https://img.shields.io/badge/Iced-0.13-18181B?style=flat-square&logo=rust&logoColor=white)
![PostgreSQL](https://img.shields.io/badge/PostgreSQL-Neon_TLS-16A34A?style=flat-square&logo=postgresql&logoColor=white)
![Plataformas](https://img.shields.io/badge/Desktop-Windows_%7C_Linux-2563EB?style=flat-square)
[![Licença](https://img.shields.io/badge/Licença-MIT_OR_Apache--2.0-52525B?style=flat-square)](#licença)

[Funcionalidades](#funcionalidades) •
[Interface](#interface--sistema-de-farol) •
[Arquitetura](#arquitetura) •
[API REST](#referência-rápida-da-api-rest) •
[Início Rápido](#início-rápido) •
[Segurança](#segurança-por-design) •
[Roadmap](#roadmap) •
[Licença](#licença)

</div>

<details>
<summary><strong>🇬🇧 English Summary (for international visitors &amp; recruiters)</strong></summary>

<br />

**Central Duck Studing** is a full-stack cross-platform academic organizer written **100% in Rust** (no Electron):

- **Shared Domain (`crates/shared`):** Hierarchical weighted grade tree calculator with what-if simulator & excellence targets (`7.5` / `8.5` / `9.5`), explainable daily priority engine (`rank_tasks`), and a multi-format Moodle paste parser with transactional deduplication.
- **REST API (`crates/server`):** Built with **Axum 0.8 + SQLx 0.8** and deployed on **Render** (non-root Docker) backed by **Neon PostgreSQL** (mandatory TLS). Features **Argon2id** password hashing, 256-bit opaque revocable sessions (stored as SHA-256 hashes), strict `user_id` scoping, rate limiting, and `ALLOW_REGISTRATION` lock.
- **Native Desktop (`crates/desktop`):** Built with **`iced` 0.13** for **Windows & Linux**, featuring OS keyring storage, Dark Graphite / Light Paper themes, traffic-light urgency indicators, inline task editing, and multi-device session management.
- **Engineering Standards:** All Git commit messages follow **English Conventional Commits**, automated CI runs `cargo check` + 34 tests across all 3 crates, and GitHub Releases publish pre-built Windows `.zip`, Linux `.tar.gz`, and `SHA256SUMS.txt`.

See [`CONTRIBUTING.md`](CONTRIBUTING.md) and [`SECURITY.md`](SECURITY.md) for guidelines.

</details>

---

## Visão Geral

O **Central Duck Studing** nasceu para substituir planilhas frágeis e apps pesados por uma ferramenta rápida, clara e confiável para acompanhar o dia a dia da graduação.

Em vez de empacotar um navegador inteiro com Electron, toda a stack — **domínio compartilhado, API REST e interface desktop** — é escrita em **Rust**, garantindo baixo consumo de memória, segurança de ponta a ponta e regras acadêmicas idênticas entre cliente e servidor.

| Pilar | Como funciona |
| :--- | :--- |
| **Foco no que importa hoje** | Motor explicável (`rank_tasks`) ordena provas, projetos e entregas por prazo, peso na nota, risco na disciplina, esforço e destaque manual. |
| **Cálculo hierárquico real** | Suporta árvores de avaliações com grupos e subavaliações ponderadas (presets SPTech e modo totalmente livre). |
| **Desktop nativo leve** | Interface minimalista em **`iced` 0.13** para **Windows** e **Linux**, com temas **Escuro Grafite** e **Claro Papel** salvos no cofre do SO. |
| **Nuvem gratuita e segura** | API **Axum + SQLx** em container Docker não-root no **Render**, conectada via TLS obrigatório ao **PostgreSQL no Neon**. |

---

## Interface & Sistema de Farol

A interface foi desenhada com estética **minimalista neutra** para leitura rápida sem ruído visual, destacando urgências apenas por meio do **Farol Semáforo**:

- **Vermelho** — prazo atrasado/crítico ou disciplina abaixo da média com risco alto.
- **Amarelo** — entrega próxima ou disciplina em faixa de atenção.
- **Verde** — situação confortável, tarefa em dia ou aprovação encaminhada.
- **Alternância de Tema** — **Modo Escuro Grafite** e **Modo Claro Papel** persistidos automaticamente no cofre do sistema operacional (`keyring`).

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/dark-mode.png" alt="Painel Hoje - Modo Escuro Grafite" />
      <br />
      <sub><b>Modo Escuro Grafite</b> — Painel "O que fazer hoje" com farol semáforo</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/light-mode.png" alt="Painel Hoje - Modo Claro Papel" />
      <br />
      <sub><b>Modo Claro Papel</b> — Alternância instantânea salva no cofre do SO</sub>
    </td>
  </tr>
  <tr>
    <td align="center" colspan="2">
      <img src="docs/screenshots/subjects-grades.png" alt="Disciplinas e Calculadora Hierárquica de Notas" />
      <br />
      <sub><b>Disciplinas & Notas</b> — Árvore ponderada hierárquica e média necessária</sub>
    </td>
  </tr>
</table>

---

## Funcionalidades

### 1. Painel "O que fazer hoje" (Prioridade Explicável)
- Ranking automático de tarefas e provas pendentes baseado em **5 critérios transparentes**:
  1. **Urgência de prazo** (atrasadas, vence hoje, próximos 7 dias, longo prazo)
  2. **Impacto na nota** (peso da avaliação vinculada)
  3. **Risco na disciplina** (distância em relação à nota mínima de aprovação)
  4. **Esforço estimado** (`1` a `5`)
  5. **Destaque manual** (`manual_boost`) para priorização pontual
- Cada item explica por que está no topo da fila, exibindo prazos convertidos para o **fuso horário local**.

### 2. Calculadora Hierárquica de Notas, Simulador ("E se?") & Metas de Excelência
- Modela regras acadêmicas em árvore (`assessments.parent_id`), calculando média atual, projeção máxima, status de aprovação e **nota necessária nas avaliações restantes** (nota mínima padrão `6.0`, configurável por disciplina).
- **Simulador de Notas ("E se?"):** teste notas hipotéticas em tempo real (sem alterar dados salvos), visualize quanto precisa para alcançar metas acima do mínimo (**`7.5`**, **`8.5`** e **`9.5`**) e acompanhe o lembrete contínuo para nunca se acomodar apenas com a nota mínima.
- Inclui presets prontos e suporte a regras futuras:
  - **`TechnicalWithProject`**: `Continuadas (40%)` → `AC1 (25%)`, `AC2 (35%)`, `AC3 (40%)` (cada uma com `Entregas 30%`, `Integrada 30%`, `Prática 40%`) + `Projeto Individual + Grupo (60%)`.
  - **`TechnicalContinuadasOnly`**: `AC1 (25%)`, `AC2 (35%)`, `AC3 (40%)` com as mesmas subavaliações ponderadas.
  - **`Custom`**: estrutura totalmente flexível para novas grades curriculares.

### 3. Gestão Acadêmica, Importador do Moodle & Sessões Multi-Dispositivo
- CRUD completo de **semestres**, **disciplinas** (com código, cor e nota mínima), **avaliações** e **tarefas** (incluindo criação, edição inline, busca rápida e renderização rica de instruções com seções, listas e tabelas alinhadas).
- **Importador "Colar do Moodle":** cole o texto da *Linha do tempo*, *Próximos eventos* ou de uma página de tarefa do Moodle para extrair automaticamente títulos, prazos em horário local, tipos e disciplinas, com prévia editável e deduplicação transacional (`POST /api/v1/tasks/import`).
- **Gestão de Sessões & Dispositivos:** aba dedicada no desktop para visualizar todos os dispositivos conectados e revogar sessões individualmente em 1 clique, além de tratamento amigável de *cold start* da API no plano gratuito do Render.

---

## Arquitetura

```mermaid
flowchart LR
    Desktop["Cliente Desktop Nativo<br/>Windows & Linux<br/>iced 0.13 + OS keyring"]
    API["API REST (Render Free)<br/>Rust + Axum 0.8 + SQLx 0.8<br/>Docker non-root (appuser)"]
    DB[("PostgreSQL (Neon Free)<br/>TLS obrigatório<br/>sslmode=require")]

    Desktop -- "HTTPS + Bearer Token (256-bit)" --> API
    API -- "SQLx Runtime Queries (TLS)" --> DB
```

### Estrutura do Cargo Workspace

| Caminho | Responsabilidade |
| :--- | :--- |
| [`crates/shared`](crates/shared) | Modelos de domínio (`Semester`, `Subject`, `Assessment`, `Task`), DTOs, presets acadêmicos, motor de cálculo hierárquico de notas e motor de prioridade (`rank_tasks`). |
| [`crates/server`](crates/server) | API REST em **Axum 0.8** + **SQLx 0.8**, migrations automáticas em SQL, autenticação `Argon2id` + SHA-256, rate limit, headers de segurança, isolamento por `user_id` e utilitário `seed_moodle`. |
| [`crates/desktop`](crates/desktop) | Cliente desktop nativo em **`iced` 0.13** (Windows/Linux), ícone embutido (`build.rs` + `duck-icon`), cliente HTTPS (`reqwest`) e persistência segura no cofre do SO (`keyring`). |
| [`Dockerfile`](Dockerfile) / [`.dockerignore`](.dockerignore) | Build multi-stage otimizado da API com imagem runtime `debian:bookworm-slim` rodando como usuário não-root (`appuser`). |
| [`render.yaml`](render.yaml) | Blueprint do **Render** para deploy gratuito da API com healthcheck automático em `/health`. |
| [`.github/workflows/ci.yml`](.github/workflows/ci.yml) | Pipeline de CI no GitHub Actions validando `cargo check --workspace --all-targets` e `cargo test --workspace` em Ubuntu. |
| [`docs/SETUP_DEPLOY.md`](docs/SETUP_DEPLOY.md) | Guia operacional completo: Neon, Render, dependências Linux/Windows, troubleshooting e checklist de segurança. |

---

## Referência Rápida da API REST

<details>
<summary><strong>Clique para expandir todos os endpoints da API (<code>/health</code> e <code>/api/v1/*</code>)</strong></summary>

<br />

| Grupo | Método | Rota | Descrição |
| :--- | :--- | :--- | :--- |
| **Saúde** | `GET` | `/health` | Healthcheck da API (`{"status":"ok"}`) usado pelo Render. |
| **Auth** | `POST` | `/api/v1/auth/register` | Cria conta (`Argon2id`, senha >= 10 caracteres, rate limited). |
| **Auth** | `POST` | `/api/v1/auth/login` | Autentica usuário e emite token de sessão por dispositivo. |
| **Auth** | `POST` | `/api/v1/auth/logout` | Revoga a sessão atual. |
| **Auth** | `GET` | `/api/v1/auth/me` | Retorna dados do usuário autenticado. |
| **Sessões** | `GET` | `/api/v1/auth/sessions` | Lista sessões ativas do usuário autenticado. |
| **Sessões** | `DELETE` | `/api/v1/auth/sessions/{id}` | Revoga uma sessão específica por ID. |
| **Semestres** | `GET` / `POST` | `/api/v1/semesters` | Lista ou cria semestres letivos. |
| **Semestres** | `PATCH` / `DELETE` | `/api/v1/semesters/{id}` | Atualiza (incluindo semestre ativo) ou remove semestre. |
| **Disciplinas** | `GET` / `POST` | `/api/v1/subjects` | Lista ou cria disciplinas (com suporte a presets de avaliação). |
| **Disciplinas** | `PATCH` / `DELETE` | `/api/v1/subjects/{id}` | Atualiza ou remove disciplina. |
| **Avaliações** | `GET` | `/api/v1/subjects/{subject_id}/assessments` | Lista árvore de avaliações e cálculo consolidado de notas. |
| **Avaliações** | `POST` | `/api/v1/assessments` | Adiciona avaliação ou grupo na hierarquia. |
| **Avaliações** | `PATCH` | `/api/v1/assessments/{id}/score` | Lança ou atualiza a nota de uma avaliação. |
| **Avaliações** | `PATCH` / `DELETE` | `/api/v1/assessments/{id}` | Edita metadados/peso ou remove avaliação. |
| **Tarefas** | `GET` / `POST` | `/api/v1/tasks` | Lista ou cria tarefas/provas/entregas. |
| **Tarefas** | `POST` | `/api/v1/tasks/import` | Importa tarefas em lote em transação única com deduplicação idempotente. |
| **Tarefas** | `PATCH` / `DELETE` | `/api/v1/tasks/{id}` | Atualiza status, prazo, descrição, esforço ou remove tarefa. |
| **Painel Hoje** | `GET` | `/api/v1/today` | Retorna resumo das disciplinas e fila priorizada do dia. |

</details>

---

## Início Rápido

### Download Pronto (Windows & Linux)
Baixe o executável pré-compilado na aba **[Releases](https://github.com/guilhermebalbuquerque/central-duck-studing/releases/latest)**:
- **Windows (`x86_64`):** `central-duck-studing-windows-x86_64.zip` — extraia e execute `central-duck-studing.exe` *(como é um binário open-source sem certificado pago de assinatura, o Windows SmartScreen pode exibir um aviso na primeira abertura)*.
- **Linux (`x86_64`):** `central-duck-studing-linux-x86_64.tar.gz` — extraia e execute `./central-duck-studing`.
- **Verificação de integridade:** valide o download comparando o hash com `SHA256SUMS.txt`.

### Compilar localmente (Pré-requisitos)
- **Rust toolchain** estável (`rustup` / `cargo`)
- Banco **PostgreSQL** (recomendado: [Neon Free Tier](https://neon.tech) com `sslmode=require`)
- No **Linux**, bibliotecas de sistema para `iced` e `keyring` (veja os comandos prontos para `apt` / `dnf` em [`docs/SETUP_DEPLOY.md`](docs/SETUP_DEPLOY.md))

### 1. Configurar variáveis de ambiente

Copie [`.env.example`](.env.example) para `.env` na raiz do projeto e preencha sua `DATABASE_URL`:

```bash
cp .env.example .env
```

| Variável | Componente | Padrão | Descrição |
| :--- | :--- | :--- | :--- |
| `DATABASE_URL` | `server` | *(obrigatória)* | Connection string do PostgreSQL no Neon com `?sslmode=require`. |
| `SERVER_HOST` | `server` | `0.0.0.0` | Endereço de bind do servidor HTTP. |
| `PORT` / `SERVER_PORT` | `server` | `8080` | Porta HTTP (`PORT`, injetada pelo Render, tem prioridade). |
| `SESSION_TTL_DAYS` | `server` | `30` | Validade das sessões por dispositivo em dias (`1` a `365`). |
| `ALLOW_REGISTRATION` | `server` | `true` | Habilita/bloqueia novos cadastros (`false` recomendado em produção pessoal após criar sua conta). |
| `RUST_LOG` | `server` | `info,server=debug` | Filtro de logs (`tracing-subscriber`). |
| `API_BASE_URL` | `desktop` | `http://127.0.0.1:8080` | URL base da API (em produção: `https://<seu-servico>.onrender.com`). |

> [!CAUTION]
> **Nunca** commite o arquivo `.env` real nem exponha `DATABASE_URL` em logs, prints ou variáveis do cliente desktop. Somente o servidor (`crates/server`) se conecta ao banco.

### 2. Testar e executar localmente

```bash
# 1. Validar compilação e rodar toda a suíte de testes
cargo check --workspace --all-targets
cargo test --workspace

# 2. Subir a API REST localmente (executa migrations automaticamente)
cargo run -p server

# 3. Verificar saúde da API
curl http://127.0.0.1:8080/health

# 4. Abrir o cliente desktop nativo
cargo run -p desktop
```

### 3. Executar via Docker

```bash
docker build -t central-duck-studing-api .
docker run --rm -p 8080:8080 --env-file .env central-duck-studing-api
```

Para deploy completo no **Neon + Render** e troubleshooting no Windows/Linux, consulte **[`docs/SETUP_DEPLOY.md`](docs/SETUP_DEPLOY.md)**.

---

## Segurança por Design

| Camada | Mecanismo Implementado |
| :--- | :--- |
| **Isolamento de Banco** | O cliente desktop nunca acessa o PostgreSQL diretamente; apenas a API possui `DATABASE_URL`. |
| **Transporte** | HTTPS entre cliente e Render; TLS obrigatório (`sslmode=require`) entre Render e Neon (`native-tls` no Windows, `rustls` no Linux/Docker). |
| **Senhas** | Hash **Argon2id** com validação mínima de 10 caracteres. |
| **Sessões** | Tokens opacos aleatórios de **256 bits** (`OsRng`) armazenados apenas como hash **SHA-256** no banco e guardados no cofre nativo do SO (`keyring`). |
| **Autorização** | Extrator `AuthUser` obrigatório em todas as rotas privadas com filtragem estrita por `user_id` em cada query SQL e trava opcional `ALLOW_REGISTRATION=false` para instâncias pessoais. |
| **Proteção HTTP** | Rate limit em login/registro (`10 req / 15 min`), limite de corpo (`256 KB`), mensagens genéricas (sem vazar SQL/stack trace) e headers `nosniff`, `DENY`, `no-referrer` e `no-store`. |
| **Container** | Execução em runtime `debian:bookworm-slim` com usuário sem privilégios (`appuser`). |

Consulte também nossa política de divulgação responsável em [`SECURITY.md`](SECURITY.md).

---

## Testes & Integração Contínua

O workspace possui testes automatizados em todos os 3 crates, executados automaticamente a cada push/PR via [GitHub Actions](.github/workflows/ci.yml):

- **`crates/shared` (17 testes):** matemática exata dos presets SPTech, metas de excelência (`needed_average_for_target`), proteção contra ciclos na árvore de avaliações, casos extremos de aprovação/reprovação, ranking explicável de prioridades e parser do importador "Colar do Moodle" (datas PT-BR, páginas `Ctrl+A` com ou sem prazo, formatação estruturada sem `TAB`, casamento de disciplinas e deduplicação).
- **`crates/server` (7 testes):** Argon2id, determinismo de tokens/hashes SHA-256, validação de credenciais e `DATABASE_URL`, flag `ALLOW_REGISTRATION`, rate limiter isolado por chave e precedência de `PORT`.
- **`crates/desktop` (10 testes):** decodificação do ícone embutido, estados do farol semáforo, parsing seguro de cores/decimais/prazos BR+ISO, renderização estruturada de instruções (seções, listas e tabelas), atualizações locais otimistas de notas/tarefas e **teste de regressão de glifos Unicode** para garantir renderização limpa sem caixas quebradas (`□`).

> [!NOTE]
> **Convenção de commits:** embora a interface e a documentação principal estejam em Português (Brasil), todo o histórico de commits é mantido em **inglês** (padrão *Conventional Commits*: `feat`, `fix`, `perf`, `docs`, `chore`) para facilitar a compreensão internacional e o acompanhamento por qualquer desenvolvedor.

---

## Roadmap

### v1 — Fundação & Desktop Nativo (Concluído)
- [x] Domínio compartilhado em Rust (`shared`) com calculadora hierárquica de notas, simulador "E se?" e motor explicável de prioridade
- [x] API REST segura (`Axum 0.8` + `SQLx 0.8`) com Argon2id, sessões revogáveis, trava `ALLOW_REGISTRATION` e deploy gratuito (Neon + Render)
- [x] Cliente desktop nativo (`iced 0.13`) para Windows e Linux com cofre do SO (`keyring`), edição inline de tarefas e gestão de sessões/dispositivos
- [x] Importador **"Colar do Moodle"** com prévia editável, deduplicação transacional e renderização rica de instruções (seções, listas e tabelas)
- [x] Redesign minimalista com **Modo Escuro Grafite / Modo Claro Papel**, **Farol Semáforo** e ícone próprio
- [x] Pipeline de CI no GitHub Actions com suíte automatizada nos 3 crates e galeria de capturas em `docs/screenshots/`

### v2+ — Expansão Planejada
- [ ] Aplicativo mobile consumindo a mesma API REST
- [ ] Bloco opcional de rotina diária e temporizador Pomodoro integrado às tarefas
- [ ] Exportação de resumo do semestre e alertas/lembretes configuráveis

---

## Licença

Este projeto é duplamente licenciado sob sua escolha entre:

- **MIT License** — consulte [`LICENSE-MIT`](LICENSE-MIT)
- **Apache License, Version 2.0** — consulte [`LICENSE-APACHE`](LICENSE-APACHE)

Salvo indicação explícita em contrário, qualquer contribuição enviada intencionalmente para inclusão neste projeto será licenciada duplamente conforme acima, sem termos ou condições adicionais.
