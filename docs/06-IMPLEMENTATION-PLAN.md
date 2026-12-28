# 06 — Plano de Implementação (DockView)

> Cada fase possui **Definition of Done (DoD)** verificável. Cumprir os portões de qualidade de `clean-execution-gate` ao final de cada fase (checagem estática, testes, verificação de encoding UTF-8 e commit atômico).

---

## Fase 0 — Bootstrap & Higiene do Repositório
**Objetivo:** Estrutura Cargo limpa, manifesto `PerMonitorV2`, Git ativo e primeiro build verde.

### Tarefas
- [ ] Inicializar repositório Git (`git init`) com `.gitignore` adequado para Rust (`/target`, `*.pdb`, `*.log`).
- [ ] Criar `Cargo.toml` com crate `windows` (apenas as features listadas em `docs/02-TRD.md`), `serde`, `serde_json`, `embed-resource` (ou `winres`).
- [ ] Criar `assets/app.manifest` (`PerMonitorV2`, Common Controls v6, Windows 10/11) e `assets/dockview.ico` (ícone válido multi-resolução ou gerado via script).
- [ ] Criar `build.rs` para embutir o manifesto e ícone no executável.
- [ ] Criar stubs de módulos em `src/` (`main.rs`, `appbar.rs`, `dwm.rs`, `window_enum.rs`, `layout.rs`, `ui.rs`, `config.rs`).

### Verificação & DoD
- `cargo check && cargo clippy --all-targets` passam sem erros.
- Commit base: `chore(init): bootstrap cargo project and PerMonitorV2 manifest`.

---

## Fase 1 — Fundação Segura (AppBar RAII + DPI + Tray)
**Objetivo:** Sidebar escura nativa Windows 11 que reserva espaço no monitor com proteção total **Zero Ghost-Space**.

### Tarefas
- [ ] Implementar single-instance mutex (`Local\DockView_SingleInstance_Mutex`) em `src/main.rs`.
- [ ] Aplicar `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` no início de `main()`.
- [ ] Implementar `src/appbar.rs` com `AppBarGuard` (`ABM_NEW`, `ABM_QUERYPOS`, `ABM_SETPOS`, `ABM_REMOVE`, `Drop` e `emergency_remove_appbar()`).
- [ ] Registrar `std::panic::set_hook` chamando `emergency_remove_appbar()` antes de propagar o panic.
- [ ] Criar `MainWindow` escura (`#18181B`, `DWMWA_USE_IMMERSIVE_DARK_MODE` + tentativa de backdrop Mica/Acrylic) com handlers para `WM_CLOSE`, `WM_DESTROY`, `WM_QUERYENDSESSION`, `WM_ENDSESSION`, `WM_DISPLAYCHANGE`, `WM_DPICHANGED` e `ABN_POSCHANGED`.
- [ ] Implementar ícone no System Tray (`Shell_NotifyIconW`) com menu de contexto: *Ocultar/Mostrar Sidebar*, *Lado (Esquerda / Direita)*, *Monitor (submenu multi-tela)* e *Sair*.

### Critério de Aceite & DoD
- Maximizar o Chrome ou VS Code no mesmo monitor respeita exatamente o limite da sidebar (sem sobreposição).
- Clicar em **Ocultar**, **Sair** ou simular encerramento libera 100% da área de trabalho.
- `cargo clippy --all-targets && cargo build` sem erros.
- Commit: `feat(appbar): safe RAII AppBar, PerMonitorV2 window and system tray`.

---

## Fase 2 — Redimensionamento Dinâmico & Persistência Atômica
**Objetivo:** Borda arrastável em tempo real (`ABM_SETPOS`) com limites e persistência em `%APPDATA%\DockView\config.json`.

### Tarefas
- [ ] Implementar `src/config.rs` (leitura tolerante + escrita atômica `.tmp` → `rename`, versão 1, lado, largura lógica `@96 DPI`, `monitor_device`).
- [ ] Escrever testes unitários para `config.rs` (defaults, round-trip JSON, fallback de arquivo corrompido).
- [ ] Criar `SplitterHandle` na borda interna (oposta à borda ancorada do monitor) com cursor `IDC_SIZEWE` e feedback visual no hover/drag.
- [ ] Implementar drag com `SetCapture` / `ReleaseCapture`, clamp (`180px` lógico até `45%` da largura do monitor) e debounce de `~16ms` chamando `appbar.set_pos(...)`.
- [ ] Ao soltar o mouse (`WM_LBUTTONUP`), aplicar posição final exata e salvar `config.json`.
- [ ] Trocar lado ou monitor pelo Tray move corretamente o splitter e persiste a mudança.

### Critério de Aceite & DoD
- Arrastar o splitter ajusta imediatamente janelas maximizadas sem travar.
- Fechar e reabrir restaura exatamente a largura, o lado e o monitor salvos.
- `cargo test && cargo clippy --all-targets` passando.
- Commit: `feat(resize): interactive splitter with debounced ABM_SETPOS and atomic config`.

---

## Fase 3 — Motor DWM + Enumeração + Layout Responsivo
**Objetivo:** Miniaturas ao vivo em `HWND`s isolados, seletor `+` e motor matemático `layout.rs`.

### Tarefas
- [ ] Implementar `src/layout.rs` (100% puro, sem `unsafe`) cobrindo os 3 regimes (fit 100%, compressão proporcional, piso `90px` + scroll suave).
- [ ] Escrever testes unitários completos para `layout.rs` (vazio, fit, compressão, scroll, retratos/paisagens, tamanho zero).
- [ ] Implementar `src/window_enum.rs`: `list_eligible_windows` (filtros: visível, sem `WS_EX_TOOLWINDOW`, sem título vazio, sem `DWMWA_CLOAKED`, sem própria sidebar) e `enum_monitors`.
- [ ] Implementar `src/dwm.rs`: `DwmThumbnail` RAII (`register`, `query_source_size`, `update` com `fSourceClientAreaOnly = true`, `Drop` chamando `DwmUnregisterThumbnail`).
- [ ] Implementar `HeaderBar` com título, contador e botão `+` que abre popup nativo listando janelas elegíveis (com checkmark nas já fixadas).
- [ ] Implementar `ScrollContainer` com `WM_MOUSEWHEEL` suave e `SlotWindow` isolando o `rcDestination` do DWM abaixo da barra de título (`22px`).

### Critério de Aceite & DoD
- Fixar múltiplas janelas exibe miniaturas fluidas em tempo real sem cobrir o botão `+` ou os títulos dos slots.
- Redimensionar a sidebar ou adicionar janelas recalcula o aspect ratio sem distorção.
- `cargo test && cargo clippy --all-targets` passando.
- Commit: `feat(dwm): live thumbnails, window picker and proportional layout engine`.

---

## Fase 4 — Interação, Foco, Ciclo de Vida & Polimento Release
**Objetivo:** Clique para focar confiável, detecção de fechamento/minimização, destaque de janela ativa e build final leve.

### Tarefas
- [ ] Implementar `focus_window(target_hwnd)` em `src/window_enum.rs` (restaura se minimizada com `SW_RESTORE` + bypass seguro `AllowSetForegroundWindow` / `AttachThreadInput` / fallback `VK_MENU`).
- [ ] Conectar clique esquerdo no `SlotWindow` → `focus_window`; clique no botão `×` → remover slot e `DwmUnregisterThumbnail`.
- [ ] Implementar hover state (`TrackMouseEvent`) nos slots destacando borda e botão `×` (vermelho no hover direto no `×`).
- [ ] Implementar timer leve (`500ms`) para detectar:
  - `!IsWindow(hwnd)` → remove slot automaticamente.
  - `IsIconic(hwnd)` → opacidade DWM reduzida + badge/label `"Minimizada"` fora da área DWM opaca.
  - Mudança em `DwmQueryThumbnailSourceSize` → recalcula layout.
  - Mudança em `GetForegroundWindow()` → borda `2px` `ACCENT_ACTIVE` (`#3B82F6`) no slot ativo.
- [ ] Exibir estado vazio elegante (`"Nenhuma janela fixada"` / `"Clique em + para monitorar janelas ao vivo."`).
- [ ] Compilar e validar build final `cargo build --release` (verificar tamanho do `.exe`, ausência de console em release, uso de CPU/RAM).

### Critério de Aceite & DoD
- Clicar em janela minimizada ou em segundo plano traz para frente com foco imediato.
- Fechar uma janela monitorada remove o slot automaticamente sem crash.
- CPU idle < 1% e RAM < 40 MB com 4 miniaturas abertas.
- `cargo test && cargo clippy --all-targets && cargo build --release` passando 100%.
- Commit final: `feat(ux): focus bypass, lifecycle sync, minimized badge and release polish`.
