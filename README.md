# Ubuntu Update Tray (Rust)

Notificador gráfico nativo e leve para Ubuntu (GNOME), escrito em Rust. Monitora atualizações de pacotes **APT**, **Snap** e **Flatpak**, exibindo um ícone persistente na barra superior (*AppIndicator*) e enviando notificações interativas via D-Bus.

## Funcionalidades

- **Monitoramento unificado:** Verifica pacotes `.deb` (APT), Snaps e Flatpaks em segundo plano a cada 2 horas sem exigir privilégios de `root`.
- **Ícone dinâmico na bandeja superior:** Muda automaticamente entre o estado atualizado e o alerta de atualizações pendentes.
- **Notificação interativa:** Exibe um pop-up nativo do GNOME com botão de ação **"Atualizar Agora"**.
- **Atualização automática de status:** Ao iniciar o upgrade pelo menu ou pela notificação, o aplicativo aguarda o fechamento do terminal e atualiza o ícone automaticamente.

---

## Pré-requisitos

### 1. Dependências do Sistema (Ubuntu)
Instale as bibliotecas de desenvolvimento do D-Bus (necessárias para compilação) e o suporte a AppIndicators no GNOME (já instalado por padrão na maioria das instalações do Ubuntu):

```bash
sudo apt update
sudo apt install build-essential pkg-config libdbus-1-dev gnome-shell-extension-appindicator
```

*(Nota: Caso tenha acabado de instalar a extensão `gnome-shell-extension-appindicator`, encerre a sessão e faça login novamente para ativá-la).*

### 2. Toolchain Rust
Caso ainda não tenha o compilador Rust instalado:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://rustup.rs | sh
source "\$HOME/.cargo/env"
```

---

## Compilação e Instalação

1. **Compile o binário em modo release:**
   ```bash
   cargo build --release
   ```

2. **Instale o binário no diretório local do usuário:**
   ```bash
   mkdir -p ~/.local/bin
   cp target/release/ubuntu-update-tray ~/.local/bin/
   ```

---

## Configuração para Inicialização Automática (`systemd`)

Para que o aplicativo inicie automaticamente junto com sua sessão gráfica do Ubuntu:

1. **Crie o diretório de serviços do usuário (se não existir):**
   ```bash
   mkdir -p ~/.config/systemd/user
   ```

2. **Crie o arquivo `~/.config/systemd/user/ubuntu-update-tray.service`:**
   ```ini
   [Unit]
   Description=Ícone e Notificador de Updates em Rust
   After=graphical-session.target

   [Service]
   ExecStart=%h/.local/bin/ubuntu-update-tray
   PassEnvironment=DISPLAY WAYLAND_DISPLAY XDG_CURRENT_DESKTOP
   Restart=on-failure
   RestartSec=5

   [Install]
   WantedBy=graphical-session.target
   ```

3. **Recarregue o daemon do systemd e ative o serviço:**
   ```bash
   systemctl --user daemon-reload
   systemctl --user enable --now ubuntu-update-tray.service
   ```

---

## Gerenciamento e Logs

- **Verificar status do serviço:**
  ```bash
  systemctl --user status ubuntu-update-tray.service
  ```

- **Reiniciar o serviço (após recompilar alterações no código):**
  ```bash
  cargo build --release && cp target/release/ubuntu-update-tray ~/.local/bin/
  systemctl --user restart ubuntu-update-tray.service
  ```

- **Visualizar logs de execução:**
  ```bash
  journalctl --user -u ubuntu-update-tray.service -f
  ```
