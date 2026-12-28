# DockView

Sidebar nativa ultra-leve para **Windows 11** (compatível com Windows 10 21H2+) escrita em **Rust + Win32 + DWM**. Reserva uma barra lateral fixa no monitor (sem sobrepor janelas maximizadas) e exibe miniaturas **ao vivo** das janelas que você escolher usando a **DWM Thumbnail API**.

> Sem Electron, sem WebView2, sem telemetria e sem conexões de rede. Binário único em release com cerca de **260 KB**.

## Recursos

- **Reserva real de espaço (AppBar):** usa `SHAppBarMessage` (`ABM_NEW`, `ABM_QUERYPOS`, `ABM_SETPOS`, `ABM_REMOVE`) para que janelas maximizadas respeitem automaticamente o limite da sidebar.
- **Proteção Zero Ghost-Space:** liberação idempotente da AppBar via `Drop` RAII, `WM_CLOSE`, `WM_DESTROY`, `WM_ENDSESSION` e `std::panic::set_hook`.
- **Miniaturas ao vivo (DWM):** composição feita na GPU pelo Desktop Window Manager, com registro na janela principal top-level e recorte proporcional (`rcSource`) para nunca cobrir botões ou títulos.
- **Layout proporcional com scroll:** preserva o *aspect ratio* das janelas de origem, comprime proporcionalmente até o piso de `90px` e ativa rolagem vertical suave com a roda do mouse.
- **Redimensionamento dinâmico:** arraste a borda interna (splitter) entre `180px` e `45%` da largura útil do monitor; largura, lado, monitor e auto-esconder são salvos de forma atômica em `%APPDATA%\DockView\config.json`.
- **Auto-esconder opcional:** recolhe a sidebar para uma faixa fina de `5px` na borda do monitor (liberando 100% da tela para janelas maximizadas) e expande automaticamente ao passar o mouse.
- **Foco rápido:** clique esquerdo em qualquer miniatura restaura (se minimizada) e traz a janela à frente.
- **Bandeja do sistema (System Tray):** clique esquerdo oculta/mostra; clique direito abre menu com *Auto-esconder*, *Lado (Direita/Esquerda)*, *Monitor* (multi-tela) e *Sair*.
- **DPI PerMonitorV2:** manifesto embutido para nitidez em monitores com escalas diferentes.

## Requisitos

- Windows 10 (21H2+) ou Windows 11 (`x86_64`)
- [Rust](https://rustup.rs/) toolchain MSVC (`x86_64-pc-windows-msvc`) para compilar do código-fonte

## Como compilar e executar

```powershell
# Verificar código, lints e testes unitários
cargo check
cargo clippy --all-targets
cargo test

# Gerar executável portátil de release
cargo build --release
.\target\release\dockview.exe
```

## Configuração

As preferências são persistidas automaticamente em:

```text
%APPDATA%\DockView\config.json
```

Exemplo:

```json
{
  "version": 1,
  "edge": "right",
  "width_logical_px": 260,
  "monitor_device": null,
  "auto_hide": false
}
```

## Estrutura do Projeto

```text
assets/         Manifesto PerMonitorV2, script .rc e ícone multi-resolução
docs/           Especificações técnicas (PRD, TRD, fluxo, UX e módulos)
src/
  main.rs       Entry point, single-instance mutex, DPI e panic hook
  appbar.rs     Wrapper RAII para SHAppBarMessage (Zero Ghost-Space)
  config.rs     Persistência atômica JSON (sem unsafe, testado)
  dwm.rs        Wrapper RAII para DWM Thumbnail API e atributos Windows 11
  layout.rs     Motor puro de layout responsivo e scroll (sem unsafe, testado)
  ui.rs         Janelas Win32, splitter, auto-hide, slots e System Tray
  window_enum.rs Enumeração de janelas/monitores, ícones e bypass de foco
```

## Nota sobre Antivírus

Executáveis Rust recém-compilados localmente (sem assinatura digital e com `strip = true`) podem ocasionalmente disparar falsos positivos heurísticos (`HEUR:...`) em alguns antivírus. Caso prefira, compile a partir deste código-fonte aberto ou ajuste `strip = false` no `Cargo.toml`.

## Licença

Distribuído sob a licença [MIT](LICENSE).
