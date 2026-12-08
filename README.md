# central-duck-studing

Aplicação pessoal multiplataforma em **Rust** para organização acadêmica: gestão de semestres e disciplinas, calculadora hierárquica de notas e pesos, motor explicável de prioridade diária (**"O que fazer hoje"**) e cliente desktop nativo conectado a uma API REST na nuvem.

---

## Principais Funcionalidades

- **Semestres e Disciplinas:** cadastro de períodos letivos, disciplinas, códigos, cores e nota mínima de aprovação (padrão `6.0`, configurável por disciplina).
- **Calculadora Hierárquica de Notas e Pesos:** suporta árvores de avaliações (grupos e subavaliações com pesos relativos), incluindo presets prontos (SPTech com e sem Projeto) e modo totalmente customizado.
- **Motor de Prioridade ("O que fazer hoje"):** classifica tarefas e provas pendentes por urgência de prazo, impacto na nota, risco na disciplina, esforço e destaque manual, com explicação clara de cada pontuação.
- **Autenticação Segura & Sessões por Dispositivo:** registro/login com `Argon2id`, tokens de sessão opacos de 256 bits armazenados no cofre nativo do sistema operacional (`keyring`) e revogação individual por dispositivo.

---

## Arquitetura

```text
[Desktop Windows / Linux]          [Render - Docker Free]           [Neon - Free Tier]
  crates/desktop (iced)   --HTTPS-->  crates/server (Axum)  --TLS-->    PostgreSQL
    + OS keyring                        + SQLx 0.8                     (sslmode=require)
```

### Estrutura do Workspace

| Caminho | Responsabilidade |
| :--- | :--- |
| `crates/shared` | Modelos de domínio (`Semester`, `Subject`, `Assessment`, `Task`), DTOs da API, presets acadêmicos, motor de cálculo hierárquico de notas/pesos e motor de prioridade (`rank_tasks`). |
| `crates/server` | API REST em **Axum 0.8** + **SQLx 0.8**, migrations automáticas em SQL, autenticação `Argon2id` + SHA-256, rate limit, cabeçalhos de segurança e isolamento estrito por `user_id`. |
| `crates/desktop` | Cliente desktop nativo em **`iced` 0.13** para Windows e Linux, comunicação HTTPS com `reqwest` e persistência de token no cofre do SO via `keyring`. |
| `Dockerfile` / `.dockerignore` | Build multi-stage otimizado da API (`crates/server`) com imagem runtime `debian:bookworm-slim` rodando como usuário não-root (`appuser`). |
| `render.yaml` | Blueprint do **Render** para deploy gratuito da API com healthcheck em `/health`. |
| [`docs/SETUP_DEPLOY.md`](docs/SETUP_DEPLOY.md) | Guia passo a passo completo para Neon, Render, build no Linux/Windows, troubleshooting e checklist de segurança. |

---

## Variáveis de Ambiente

Use [`.env.example`](.env.example) como modelo (nunca commite o arquivo `.env` real).

| Variável | Componente | Padrão | Descrição |
| :--- | :--- | :--- | :--- |
| `DATABASE_URL` | `server` | *(obrigatória)* | Connection string do PostgreSQL no Neon com `?sslmode=require`. |
| `SERVER_HOST` | `server` | `0.0.0.0` | Endereço de bind do servidor HTTP. |
| `PORT` / `SERVER_PORT` | `server` | `8080` | Porta HTTP (`PORT`, injetada pelo Render, tem prioridade sobre `SERVER_PORT`). |
| `SESSION_TTL_DAYS` | `server` | `30` | Validade das sessões por dispositivo em dias (entre `1` e `365`). |
| `RUST_LOG` | `server` | `info,server=debug` | Filtro de logs (`tracing-subscriber`). |
| `API_BASE_URL` | `desktop` | `http://127.0.0.1:8080` | URL base da API (em produção, use `https://<seu-servico>.onrender.com`). |

---

## Comandos Rápidos

```bash
# 1. Executar todos os testes do workspace
cargo test --workspace

# 2. Subir a API localmente (requer .env configurado com DATABASE_URL)
cargo run -p server

# 3. Verificar saúde da API
curl http://127.0.0.1:8080/health

# 4. Rodar o cliente desktop (apontando para API local ou Render)
cargo run -p desktop

# 5. Build e execução local via Docker
docker build -t central-duck-studing-api .
docker run --rm -p 8080:8080 --env-file .env central-duck-studing-api
```

---

## Deploy na Nuvem e Instalação (Linux & Windows)

Consulte o guia operacional completo em **[`docs/SETUP_DEPLOY.md`](docs/SETUP_DEPLOY.md)** para:
- Criar o banco PostgreSQL gratuito no **Neon** e configurar `.env`;
- Subir a API no **Render** usando `render.yaml` e `Dockerfile`;
- Instalar as dependências de sistema no **Linux** (`apt` / `dnf`) e compilar no **Windows** (incluindo troubleshooting do Smart App Control `os error 4551` e WSL2);
- Conferir o **checklist de segurança** antes de colocar em uso diário.

---

## Princípios de Segurança

- O cliente desktop nunca acessa o banco de dados diretamente; somente o servidor lê `DATABASE_URL`.
- Tráfego protegido por HTTPS (cliente ↔ Render) e TLS obrigatório `sslmode=require` (Render ↔ Neon).
- Senhas armazenadas com hash **Argon2id**; tokens de sessão (256 bits) armazenados apenas como hash **SHA-256** no banco e guardados no cofre do SO (`keyring`) no desktop.
- Isolamento rigoroso por `user_id` em todas as consultas autenticadas, rate limit em autenticação, limite de corpo HTTP (256 KB), cabeçalhos de segurança (`X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`) e execução do container como usuário não-root (`appuser`).
