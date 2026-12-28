# 05 — Especificação de Módulos, Contratos e Motor Interno (DockView)

> Como o DockView não possui servidor HTTP ou banco SQL, este documento define a **arquitetura de módulos Rust, estruturas de dados, contratos Win32/DWM, algoritmo de layout e persistência local**.

---

## 1. Estrutura de Diretórios do Repositório Executor

```text
DockView/
├── assets/
│   ├── app.manifest           # Manifesto PerMonitorV2 + Common Controls v6 + Win10/11
│   └── dockview.ico           # Ícone do app e System Tray (gerado ou placeholder mínimo)
├── docs/                      # Documentação técnica do projeto
├── src/
│   ├── main.rs                # Entry point, single-instance mutex, DPI awareness, panic hook, message loop
│   ├── appbar.rs              # Wrapper seguro RAII de SHAppBarMessage (Drop + ABM_REMOVE idempotente)
│   ├── dwm.rs                 # Wrapper RAII de DwmRegisterThumbnail, Update, QuerySourceSize, dark mode/backdrop
│   ├── window_enum.rs         # EnumWindows filtrado, DWMWA_CLOAKED, ícones, monitor enum, bypass SetForegroundWindow
│   ├── layout.rs              # Motor puro (testável sem Win32!) de cálculo de rects, aspect ratio e scroll
│   ├── ui.rs                  # MainWindow, HeaderBar, SplitterHandle, ScrollContainer, SlotWindow, Tray e menus
│   └── config.rs              # Leitura/escrita atômica de %APPDATA%\DockView\config.json (serde)
├── build.rs                   # Embute assets/app.manifest e assets/dockview.ico via embed-resource/winres
├── Cargo.toml                 # Dependências enxutas + perfil release otimizado
├── .gitignore                 # /target, *.pdb, *.log, etc.
└── .agents/
    ├── rules/rust-win32.md    # Regras focadas exclusivamente em Rust/Win32 (zero contaminação web)
    └── skills.json            # Herança de clean-execution-gate
```

> **Testabilidade:** `layout.rs` e `config.rs` devem conter **zero código `unsafe` / Win32**, permitindo cobertura completa de testes unitários com `cargo test` em qualquer ambiente.

---

## 2. Contratos de Dados Principais

### `src/config.rs`
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockEdge {
    Left,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DockConfig {
    pub version: u32,                    // sempre 1 no MVP
    pub edge: DockEdge,                  // default: Right
    pub width_logical_px: i32,           // default: 260 (@96 DPI)
    pub monitor_device: Option<String>,  // ex: "\\\\.\\DISPLAY2"
}
```
- **Defaults:** `version = 1`, `edge = Right`, `width_logical_px = 260`, `monitor_device = None`.
- **Gravação Atômica:**
  1. Garantir diretório `%APPDATA%\DockView\` via `fs::create_dir_all`.
  2. Escrever JSON bonito em `config.json.tmp`.
  3. `fs::rename("config.json.tmp", "config.json")` (substituição segura).
- **Leitura Tolerante:** Se arquivo ausente ou JSON inválido, logar `warn` e retornar `DockConfig::default()`.

---

### `src/appbar.rs` (Zero Ghost-Space RAII)
```rust
pub static GLOBAL_APPBAR_HWND: AtomicIsize = AtomicIsize::new(0);

pub struct AppBarGuard {
    hwnd: HWND,
    edge: DockEdge,
    registered: bool,
    current_rect: RECT,
}
```
**Métodos:**
- `new(hwnd: HWND, edge: DockEdge) -> Self`
- `register(&mut self, monitor_rect: RECT, width_px: i32) -> Result<RECT>`
  1. Montar `APPBARDATA` com `cbSize = size_of::<APPBARDATA>() as u32`, `hWnd = hwnd`, `uCallbackMessage = WM_APPBAR_CALLBACK`.
  2. Se `!self.registered`, chamar `SHAppBarMessage(ABM_NEW, &mut abd)`. Em sucesso, `self.registered = true` e `GLOBAL_APPBAR_HWND.store(hwnd.0 as isize, Ordering::SeqCst)`.
  3. Chamar `set_pos(monitor_rect, width_px)`.
- `set_pos(&mut self, monitor_rect: RECT, width_px: i32) -> Result<RECT>`
  1. Preencher `abd.uEdge = ABE_LEFT | ABE_RIGHT` e `abd.rc` proposto.
  2. Chamar `SHAppBarMessage(ABM_QUERYPOS, &mut abd)`.
  3. **Ajustar largura preservando a borda retornada pelo Windows** (regra clássica de AppBar!):
     - Se `Right`: `abd.rc.left = abd.rc.right - width_px;`
     - Se `Left`: `abd.rc.right = abd.rc.left + width_px;`
  4. Chamar `SHAppBarMessage(ABM_SETPOS, &mut abd)`.
  5. Aplicar `SetWindowPos(hwnd, HWND_TOP, abd.rc.left, abd.rc.top, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW)`.
- `remove(&mut self)` (idempotente):
  - Se `self.registered`, chamar `SHAppBarMessage(ABM_REMOVE, &mut abd)`, marcar `self.registered = false` e `GLOBAL_APPBAR_HWND.store(0, Ordering::SeqCst)`.
- `impl Drop for AppBarGuard { fn drop(&mut self) { self.remove(); } }`
- Função livre `emergency_remove_appbar()`: lê `GLOBAL_APPBAR_HWND.swap(0, Ordering::SeqCst)` e, se `!= 0`, chama `SHAppBarMessage(ABM_REMOVE, ...)`. Chamada pelo `std::panic::set_hook`.

---

### `src/dwm.rs` (Thumbnails RAII + Tema Windows 11)
```rust
pub struct DwmThumbnail {
    handle: isize, // HTHUMBNAIL
}
```
**Métodos:**
- `register(dest_hwnd: HWND, src_hwnd: HWND) -> Result<Self>` → `DwmRegisterThumbnail`
- `query_source_size(&self) -> Result<(i32, i32)>` → `DwmQueryThumbnailSourceSize`
- `update(&self, dest_rect: RECT, opacity: u8, visible: bool) -> Result<()>` → `DwmUpdateThumbnailProperties` com:
  - `dwFlags = DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY | DWM_TNP_OPACITY`
  - `fSourceClientAreaOnly = TRUE`
  - `fVisible = visible`
  - `opacity = opacity` (`255` normal, `95` minimizada)
- `impl Drop for DwmThumbnail` → chama `DwmUnregisterThumbnail` automaticamente ao remover slot ou encerrar app.
- Helpers de estética Windows 11:
  - `apply_window_dark_mode(hwnd: HWND)` (`DWMWA_USE_IMMERSIVE_DARK_MODE`)
  - `try_apply_backdrop(hwnd: HWND)` (`DWMWA_SYSTEMBACKDROP_TYPE` = `DWMSBT_MAINWINDOW` / Mica, fallback silencioso)
  - `try_disable_rounding(hwnd: HWND)` (`DWMWA_WINDOW_CORNER_PREFERENCE` = `DWMWCP_DONOTROUND`)

---

### `src/window_enum.rs` (Descoberta, Monitores e Foco)
```rust
#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,
    pub is_minimized: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone)]
pub struct MonitorInfo {
    pub hmonitor: isize,
    pub device_name: String,
    pub rc_monitor: RECT,
    pub rc_work: RECT,
    pub is_primary: bool,
    pub dpi_x: u32,
}
```
**Regras de filtragem em `list_eligible_windows(self_hwnd: HWND)`:**
1. Ignorar `hwnd == self_hwnd` e janelas filhas pertencentes ao mesmo processo (`GetWindowThreadProcessId`).
2. Exigir `IsWindowVisible(hwnd) == true`.
3. Ignorar janelas com `WS_EX_TOOLWINDOW` (toolbars, tooltips, popups flutuantes).
4. Ignorar janelas com título vazio (`GetWindowTextLengthW(hwnd) == 0`).
5. Ignorar janelas *cloaked* (`DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, ...)` → `cloaked != 0`), eliminando apps UWP suspensos e janelas de outros desktops virtuais.
6. Ordenar alfabeticamente pelo título (case-insensitive) para facilitar seleção no menu `+`.

**Função `focus_window(target_hwnd: HWND) -> bool`:**
1. Validar `IsWindow(target_hwnd)`.
2. Se `IsIconic(target_hwnd)`, chamar `ShowWindow(target_hwnd, SW_RESTORE)`.
3. Aplicar `AllowSetForegroundWindow(ASFW_ANY)` + `AttachThreadInput` temporário (sempre desfazendo em todos os caminhos de saída) + `BringWindowToTop` + `SetForegroundWindow`.
4. Se ainda não for foreground, fallback único enviando `VK_MENU` (Alt) down/up via `SendInput` + `SetForegroundWindow`.

---

### `src/layout.rs` (Motor Puro de Layout Responsivo)
```rust
#[derive(Debug, Clone, Copy)]
pub struct LayoutInput {
    pub container_width: i32,
    pub container_height: i32,
    pub padding: i32,          // 8px * dpi_scale
    pub gap: i32,              // 8px * dpi_scale
    pub slot_header_h: i32,    // 22px * dpi_scale
    pub min_thumb_h: i32,      // 90px * dpi_scale (RF04)
    pub scroll_offset: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotRect {
    pub slot_x: i32,
    pub slot_y: i32,
    pub slot_w: i32,
    pub slot_h: i32,
    pub thumb_x: i32,
    pub thumb_y: i32,
    pub thumb_w: i32,
    pub thumb_h: i32,
}

#[derive(Debug, Clone)]
pub struct LayoutOutput {
    pub slots: Vec<SlotRect>,
    pub total_content_height: i32,
    pub max_scroll: i32,
    pub needs_scroll: bool,
}
```
**Algoritmo exato (`RF04`):**
1. Largura útil de cada slot: `avail_w = max(1, container_width - 2 * padding)`.
2. Para cada miniatura com `source_size = (src_w, src_h)` (se `<= 0`, assumir `16:9`):
   - Aspect ratio: `ratio = src_h / src_w`.
   - Altura ideal em 100% da largura útil: `ideal_thumb_h = clamp((avail_w * ratio).round(), 36, avail_w * 2)`.
3. Soma das alturas ideais:
   - `fixed_overhead = padding * 2 + n * slot_header_h + (n - 1).max(0) * gap`.
   - `total_ideal_thumb_h = sum(ideal_thumb_h)`.
   - `avail_thumb_h = container_height - fixed_overhead`.
4. **Regra de escala em 3 regimes:**
   - **Regime A (Cabe tudo):** `total_ideal_thumb_h <= avail_thumb_h` → cada slot usa `thumb_h = ideal_thumb_h`, `thumb_w = avail_w`, `needs_scroll = false`.
   - **Regime B (Comprime proporcionalmente):** `total_ideal_thumb_h > avail_thumb_h` → fator `scale = avail_thumb_h / total_ideal_thumb_h`. Cada miniatura recebe `scaled_h = max(min_thumb_h, (ideal_thumb_h * scale).round())` e `scaled_w = min(avail_w, (scaled_h / ratio).round())` centralizada horizontalmente dentro do slot (mantendo **aspect ratio sem distorção!**).
   - **Regime C (Abaixo de 90px → Scroll suave):** Quando mesmo no limite `min_thumb_h` a altura total ultrapassa `container_height`, manter `thumb_h = min_thumb_h` (e `thumb_w` proporcional centralizado), `needs_scroll = true` e `max_scroll = total_content_height - container_height`.
5. **Clamp de scroll:** `effective_scroll = scroll_offset.clamp(0, max_scroll)`.
6. **Testes unitários obrigatórios em `layout.rs`:**
   - Lista vazia (`0` slots).
   - 2 janelas 16:9 cabendo com folga (Regime A).
   - 4 janelas comprimindo proporcionalmente sem distorcer aspect ratio (Regime B).
   - 10 janelas ativando scroll com piso exato de `min_thumb_h` (Regime C).
   - Mudança de aspect ratio (ex.: janela retrato vs paisagem).
   - Proteção contra divisão por zero quando `src_w == 0` ou `src_h == 0`.
