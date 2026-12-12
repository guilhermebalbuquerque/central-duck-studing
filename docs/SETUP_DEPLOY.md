# Guia de Setup, Deploy na Nuvem e Execução Desktop (`central-duck-studing`)

Este documento descreve como configurar o banco PostgreSQL gratuito no **Neon**, publicar a API Rust no **Render** (sem cartão de crédito) e compilar/executar o aplicativo desktop nativo (`iced` + `keyring`) no **Linux** e no **Windows**.

---

## Visão Geral da Arquitetura em Produção

```text
[Desktop Windows / Linux (iced + keyring)]
                 |
                 | HTTPS (Authorization: Bearer <token>)
                 v
[API REST Rust (Axum + SQLx) no Render - Docker Free]
                 |
                 | PostgreSQL sobre TLS (sslmode=require)
                 v
[PostgreSQL Gerenciado no Neon - Free Tier]
```

> **Regra fundamental de segurança:** o cliente desktop **nunca** se conecta diretamente ao PostgreSQL e **nunca** deve receber a `DATABASE_URL`. Apenas a API (`crates/server`) acessa o banco.

---

## 1. Criar o Banco PostgreSQL Gratuito no Neon

1. Acesse [neon.tech](https://neon.tech) e crie uma conta gratuita (não exige cartão de crédito).
2. Clique em **New Project**:
   - **Project name:** `central-duck-studing` (ou o nome de sua preferência).
   - **Region:** escolha a região mais próxima da região que você usará no Render (por exemplo, `US East (Ohio) - us-east-2` ou `US West (Oregon) - us-west-2`) para reduzir a latência entre a API e o banco.
3. Na tela de **Connection Details**, selecione o banco `neondb` e copie a **Connection String** no formato:
   ```text
   postgres://<usuario>:<senha>@<endpoint>.aws.neon.tech/neondb?sslmode=require
   ```
   - Garanta que `?sslmode=require` esteja presente na URL.
   - As migrations do banco (`crates/server/migrations/`) são executadas automaticamente na inicialização do servidor via `sqlx::migrate!`.

---

## 2. Configurar o `.env` Local (Desenvolvimento)

Na raiz do repositório, copie o arquivo de exemplo e preencha suas credenciais locais:

**Linux / macOS:**
```bash
cp .env.example .env
```

**Windows (PowerShell):**
```powershell
Copy-Item .env.example .env
```

Edite `.env` com a string do Neon:
```dotenv
DATABASE_URL=postgres://<usuario>:<senha>@<endpoint>.aws.neon.tech/neondb?sslmode=require
SERVER_HOST=0.0.0.0
SERVER_PORT=8080
SESSION_TTL_DAYS=30
API_BASE_URL=http://127.0.0.1:8080
RUST_LOG=info,server=debug
```

> **ATENÇÃO:** o arquivo `.env` já está listado no `.gitignore`. **Nunca** faça `git add -f .env` nem cole sua `DATABASE_URL` em commits, issues, prints ou código-fonte.

### Rodar e validar a API localmente

```bash
cargo run -p server
```

Em outro terminal, verifique o endpoint de saúde:
```bash
curl http://127.0.0.1:8080/health
# Resposta esperada: {"status":"ok"}
```

---

## 3. Deploy Gratuito da API no Render (via Docker)

O repositório já inclui [`Dockerfile`](../Dockerfile), [`.dockerignore`](../.dockerignore) e [`render.yaml`](../render.yaml) prontos para o **Render Blueprint**.

### Opção A — Deploy via Blueprint (`render.yaml`) [Recomendado]

1. Envie seu repositório para o GitHub (pode permanecer **privado**).
2. Acesse [render.com](https://render.com) e crie uma conta gratuita (conectada ao GitHub).
3. No painel do Render, clique em **New +** -> **Blueprint**.
4. Selecione o repositório `central-duck-studing` (branch `main`).
5. O Render detectará automaticamente o `render.yaml` (`central-duck-studing-api`, plano `free`, runtime `docker`, healthcheck `/health`).
6. Quando o Render solicitar o valor da variável **`DATABASE_URL`** (marcada com `sync: false` para nunca ficar no Git), cole a connection string do Neon com `?sslmode=require`.
7. Clique em **Apply** para iniciar o build Docker multi-stage e o deploy.

### Opção B — Deploy manual (Web Service Docker)

Caso prefira criar o serviço manualmente no Render:
- **Type:** Web Service
- **Runtime:** Docker
- **Instance Type:** Free
- **Dockerfile Path:** `./Dockerfile`
- **Health Check Path:** `/health`
- **Environment Variables:**
  - `DATABASE_URL`: `<sua connection string do Neon com ?sslmode=require>`
  - `SERVER_HOST`: `0.0.0.0`
  - `SESSION_TTL_DAYS`: `30`
  - `ALLOW_REGISTRATION`: `false` *(deixe `true` até criar sua conta pessoal e depois altere para `false` para bloquear cadastros públicos)*
  - `RUST_LOG`: `info,server=info`

> **Nota sobre a porta (`PORT`):** o Render injeta automaticamente a variável `PORT` no container em tempo de execução (normalmente `10000`) e roteia o tráfego HTTPS público para essa porta. O servidor respeita `PORT` com prioridade sobre `SERVER_PORT` (`8080` local).

### Validar o deploy e entender o Cold Start

Após o deploy ficar `Live`, teste o healthcheck:
```bash
curl https://<seu-servico>.onrender.com/health
# Resposta esperada: {"status":"ok"}
```

- **Cold Start no plano gratuito:** o Render coloca serviços Free em suspensão após ~15 minutos sem tráfego. A primeira requisição depois de um período ocioso pode levar entre **30 e 60 segundos** enquanto o container acorda. Depois disso, as respostas são imediatas.
- **Testar o container Docker localmente (opcional):**
  ```bash
  docker build -t central-duck-studing-api .
  docker run --rm -p 8080:8080 --env-file .env central-duck-studing-api
  ```

---

## 4. Compilar e Rodar o App Desktop (`crates/desktop`)

O cliente desktop é escrito em Rust usando `iced` (interface gráfica nativa) e `keyring` (cofre seguro de credenciais do sistema operacional).

### 4.1. Linux (Ubuntu / Debian e Fedora)

#### 1. Instalar o toolchain Rust

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

#### 2. Instalar dependências de sistema (`iced` + Wayland/X11/Vulkan + `keyring`/libsecret)

**Ubuntu / Debian (`apt`):**
```bash
sudo apt update
sudo apt install -y \
  build-essential pkg-config \
  libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
  libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libgl1-mesa-dev libvulkan-dev libfontconfig1-dev \
  libssl-dev libdbus-1-dev libsecret-1-dev gnome-keyring
```

**Fedora (`dnf`):**
```bash
sudo dnf install -y \
  gcc gcc-c++ pkg-config \
  libX11-devel libXcursor-devel libXrandr-devel libXi-devel \
  libxkbcommon-devel libxkbcommon-x11-devel \
  wayland-devel mesa-libGL-devel vulkan-loader-devel fontconfig-devel \
  openssl-devel dbus-devel libsecret-devel gnome-keyring
```

> **Nota sobre o cofre de senhas (`keyring`) no Linux:** o crate `keyring` usa a API D-Bus *Secret Service*. Em ambientes como GNOME ou KDE Plasma ela já funciona automaticamente (`gnome-keyring` / `KWallet`). Em gerenciadores de janela minimalistas (i3, Sway, Hyprland), garanta que o serviço `gnome-keyring-daemon` (ou KeePassXC com Secret Service ativado) esteja em execução na sessão do usuário para persistir o token de login.

#### 3. Compilar e executar no Linux

```bash
# Build otimizado (release)
cargo build --release -p desktop

# Executar apontando para a API publicada no Render (HTTPS)
API_BASE_URL="https://<seu-servico>.onrender.com" ./target/release/desktop
```

Você também pode executar diretamente com `cargo run -p desktop` e editar a URL da API na tela de login do aplicativo.

---

### 4.2. Windows (10 / 11)

#### 1. Pré-requisitos

- Instale o Rust pelo [rustup.rs](https://rustup.rs/).
  - Para o alvo padrão `x86_64-pc-windows-msvc`, instale o **Visual Studio Build Tools** (carga de trabalho *Desenvolvimento para desktop com C++*).
  - Alternativamente, pode-se usar o alvo `x86_64-pc-windows-gnu` (GCC/MinGW), já compatível com o `Cargo.toml` do projeto (no Windows o projeto utiliza TLS nativo do sistema / Schannel, evitando compilar OpenSSL ou `ring`).
- O `keyring` integra-se nativamente ao **Gerenciador de Credenciais do Windows** (sem pacotes extras).

#### 2. Compilar e executar no Windows (PowerShell)

```powershell
# Build otimizado (release)
cargo build --release -p desktop

# Definir a URL da API no Render e executar
$env:API_BASE_URL = "https://<seu-servico>.onrender.com"
.\target\release\desktop.exe
```

#### 3. Troubleshooting no Windows: Smart App Control (`os error 4551`)

Em instalações recentes do Windows 11 com o **Controle Inteligente de Aplicativos (Smart App Control)** ativo, o Cargo pode falhar durante a compilação com um erro semelhante a:

```text
error: failed to run custom build command for `<crate>`
Caused by:
  Uma política de Controle de Aplicativos bloqueou este arquivo. (os error 4551)
```

**Por que isso acontece:** o Cargo compila e executa scripts de build locais (`build-script-build.exe`) e proc-macros sem assinatura digital confiável, que o Smart App Control pode bloquear por política padrão.

**Opções oficiais e seguras (Microsoft):**
1. **Usar WSL2 (Linux no Windows) — Recomendado para desenvolvimento e testes:**
   - Instale o WSL2 (`wsl --install`) e compile/execute `cargo test --workspace` e o servidor dentro do Ubuntu no WSL2 (onde o Smart App Control do Win32 não bloqueia builds do Cargo). No Windows 11 com WSLg, inclusive o app desktop Linux pode abrir janelas gráficas.
2. **Usar um Dev Drive (Unidade de Desenvolvimento do Windows 11):**
   - O Windows 11 oferece o recurso oficial **Dev Drive** (em *Configurações -> Sistema -> Armazenamento -> Armazenamento avançado -> Discos e volumes*), um volume ReFS projetado para fluxos de desenvolvimento (repositórios, `CARGO_HOME` e `CARGO_TARGET_DIR`). Verifique a documentação oficial da Microsoft sobre compatibilidade com o nível atual do Smart App Control no seu dispositivo.
3. **Ajuste manual pelo próprio usuário em Segurança do Windows:**
   - Caso decida alterar o modo do Smart App Control, faça isso exclusivamente pela interface oficial: *Segurança do Windows -> Controle de aplicativos e do navegador -> Configurações do Controle Inteligente de Aplicativos*.
   - **Aviso importante da Microsoft:** desativar o Smart App Control é uma ação permanente até uma reinstalação limpa do Windows. Avalie cuidadosamente antes de mudar essa configuração; preferir WSL2 mantém a proteção do Windows intacta.
4. **Build da API via Docker / Render:**
   - Para testar ou publicar a API (`crates/server`), o build dentro do container Linux (`Dockerfile` ou direto no Render) não sofre interferência do Smart App Control do Windows.

---

## 5. Checklist de Segurança (Pré-Produção e Operação)

Antes de usar o sistema diariamente em produção, confirme cada item abaixo:

- [ ] **Segredos fora do Git:** `.env` não está rastreado pelo Git (`git status` limpo) e `DATABASE_URL` no `render.yaml` permanece com `sync: false`.
- [ ] **HTTPS obrigatório:** o cliente desktop em produção aponta sempre para `https://<seu-servico>.onrender.com` (nunca `http://` em redes públicas).
- [ ] **TLS obrigatório no banco:** `DATABASE_URL` no Neon contém `sslmode=require`.
- [ ] **Cofre nativo do SO ativo:** o token de sessão é salvo via `keyring` (Gerenciador de Credenciais do Windows / Secret Service no Linux), e não em arquivos de texto no repositório.
- [ ] **Revogação de sessões por dispositivo:** para encerrar a sessão na máquina atual, use o botão **Sair** no app desktop (`POST /api/v1/auth/logout`, que também limpa o token do `keyring`). Em caso de perda, troca ou suspeita em outro computador, liste as sessões ativas pela API (`GET /api/v1/auth/sessions`) e revogue imediatamente o dispositivo desejado via `DELETE /api/v1/auth/sessions/{id}`.
- [ ] **Senhas fortes:** use senha única com no mínimo 10 caracteres (o servidor aplica hash `Argon2id` e limita tentativas de login/registro por rate limit).
- [ ] **Container endurecido:** o `Dockerfile` roda o binário como usuário sem privilégios (`appuser`), sem toolchain Rust ou código-fonte na imagem final.
- [ ] **Rotação de credenciais:** caso a `DATABASE_URL` vaze acidentalmente, rotacione imediatamente a senha do banco no painel do Neon e atualize a variável no Render.
