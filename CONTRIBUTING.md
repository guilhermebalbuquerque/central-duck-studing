# Contribuindo com o Central Duck Studing

Obrigado pelo interesse em contribuir com o **Central Duck Studing**! Este guia resume o fluxo de desenvolvimento, padrões de código e validações obrigatórias do workspace.

---

## Ambiente Local

### Pré-requisitos
- **Rust stable** (`1.80+`) com `cargo`
- **PostgreSQL 15+** (local ou instância gratuita no [Neon](https://neon.tech)) apenas se for rodar a API (`crates/server`)

### Rodando o workspace
```bash
# Verificar compilação de todos os crates e targets (0 warnings)
cargo check --workspace --all-targets

# Executar toda a suíte de testes automatizados
cargo test --workspace

# Rodar a API localmente (requer .env com DATABASE_URL)
cargo run -p server

# Rodar o cliente desktop nativo
cargo run -p desktop
```

Consulte [`docs/SETUP_DEPLOY.md`](docs/SETUP_DEPLOY.md) para detalhes de configuração de `.env`, Docker e deploy.

---

## Padrões de Código e Commits

1. **Commits em inglês (*Conventional Commits*):**
   - Mantemos todo o histórico de commits em inglês para clareza internacional:
     - `feat(desktop): add keyboard shortcut for quick task creation`
     - `fix(shared): handle midnight timezone edge case in Moodle parser`
     - `perf(server): parallelize today endpoint queries`
     - `docs: update API reference`
     - `chore(ci): bump GitHub Actions versions`
2. **UI em Português (Brasil) e glifos seguros no `iced`:**
   - Textos da interface desktop ficam em Português (Brasil).
   - Evite emojis ou símbolos Unicode fora do bloco ASCII + Latin-1 (`<= U+00FF`) nos arquivos de UI em `crates/desktop/src/` — o teste de regressão `ui_sources_contain_no_unsupported_unicode_glyphs` valida isso automaticamente.
3. **Sem macros `sqlx::query!`:**
   - Em `crates/server`, utilize queries em runtime (`sqlx::query` / `sqlx::query_as`) para manter o build desacoplado de um banco ativo em tempo de compilação.
4. **Todo bug vira teste de regressão:**
   - Ao corrigir um erro de regra de negócio, parsing ou segurança, adicione um teste automatizado que reproduza o cenário corrigido.

---

## Segurança e Privacidade

- **Nunca** inclua credenciais, tokens, `.env` ou `DATABASE_URL` em commits, prints ou issues.
- Toda rota autenticada em `crates/server` deve extrair `AuthUser` e filtrar estritamente por `user_id`.
- Para vulnerabilidades de segurança, siga o processo em [`SECURITY.md`](SECURITY.md) em vez de abrir uma issue pública.

---

## Checklist Antes de Abrir um Pull Request

- [ ] `cargo check --workspace --all-targets` passa com **0 erros e 0 warnings**
- [ ] `cargo test --workspace` passa integralmente
- [ ] Novos comportamentos ou correções possuem testes automatizados
- [ ] Mensagens de commit seguem *Conventional Commits* em inglês
- [ ] Nenhum dado pessoal ou segredo foi incluído no diff

---

## Licença das Contribuições

Conforme o [`README.md`](README.md), toda contribuição enviada intencionalmente para este projeto será licenciada duplamente sob **MIT OR Apache-2.0** ([`LICENSE-MIT`](LICENSE-MIT) / [`LICENSE-APACHE`](LICENSE-APACHE)).
