# Política de Segurança (`SECURITY.md`)

## Versões Suportadas

Este projeto recebe correções de segurança na branch principal (`main`).

| Versão / Branch | Suporte de Segurança |
| :--- | :--- |
| `main` (v0.1.x) | Ativo |

## Controles de Segurança Implementados

- **Isolamento de banco:** o cliente desktop nunca se conecta ao PostgreSQL diretamente; apenas a API (`crates/server`) lê `DATABASE_URL`.
- **Transporte criptografado:** HTTPS entre cliente e API; TLS obrigatório (`sslmode=require`) entre API e PostgreSQL.
- **Autenticação e sessões:** senhas com hash **Argon2id** (`>= 10` caracteres), tokens de sessão aleatórios de **256 bits** armazenados apenas como hash **SHA-256** no banco e guardados no cofre nativo do SO (`keyring`) no cliente desktop, com revogação individual por dispositivo.
- **Autorização e endurecimento HTTP:** filtragem estrita por `user_id` em todas as queries autenticadas, trava opcional `ALLOW_REGISTRATION=false` para instâncias pessoais, rate limit em autenticação (`10 req / 15 min`), limite de corpo HTTP (`256 KB`), headers de segurança (`nosniff`, `DENY`, `no-referrer`, `no-store`) e container Docker não-root (`appuser`).

## Como Reportar uma Vulnerabilidade

Por favor, **não** abra uma Issue pública contendo detalhes exploráveis ou provas de conceito de vulnerabilidades.

1. Utilize o recurso **Security Advisories** (*Report a vulnerability*) na aba **Security** deste repositório no GitHub, **ou** entre em contato de forma privada com o mantenedor.
2. Inclua descrição clara do problema, passos de reprodução e impacto estimado.
3. Evite testar contra instâncias de produção de terceiros; reproduza sempre em ambiente local.
