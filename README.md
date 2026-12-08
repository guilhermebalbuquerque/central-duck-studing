# central-duck-studing

Aplicação pessoal em Rust para organização acadêmica: disciplinas, tarefas e provas com prioridade automática ("O que fazer hoje") e calculadora hierárquica de notas e pesos.

## Estrutura do Workspace

- `crates/shared`: modelos de domínio, DTOs da API, presets de avaliação, motor de cálculo hierárquico de notas/pesos e motor de prioridade diária.
- `crates/server`: API REST em Rust (`Axum` + `SQLx`) conectada ao PostgreSQL remoto (Neon) via TLS.
- `crates/desktop`: cliente desktop nativo em `iced` para Windows e Linux, com armazenamento seguro de token de sessão no cofre do sistema (`keyring`).

## Princípios de Segurança

- O cliente desktop nunca se conecta diretamente ao banco de dados; apenas o servidor lê `DATABASE_URL`.
- Comunicação cliente-servidor via HTTPS e servidor-banco via TLS (`sslmode=require`).
- Senhas com hash `Argon2id` e tokens de sessão por dispositivo armazenados apenas como hash SHA-256 no banco.
- Arquivos `.env` locais ignorados pelo Git; use `.env.example` como referência.

## Próximos Passos

1. Instalar o toolchain Rust (`rustup`) se ainda não estiver instalado e rodar `cargo test --workspace`.
2. Configurar o banco remoto no Neon e preparar as migrations + autenticação na Fase 2.
