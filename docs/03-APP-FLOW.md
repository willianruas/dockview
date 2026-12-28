# 03 — App Flow: Fluxos de Execução e Ciclo de Vida (DockView)

> Como o DockView é um app desktop nativo Win32 (sem rotas web), este documento descreve os **fluxos de eventos, mensagens Win32, estados e transições operacionais**.

---

## 1. Fluxo de Inicialização (Startup)

```mermaid
flowchart TD
    A["Executar dockview.exe"] --> B{"Mutex Local\\DockView já existe?"}
    B -- Sim --> C["Encerrar silenciosamente (0)"]
    B -- Não --> D["SetProcessDpiAwarenessContext(PerMonitorV2)"]
    D --> E["Carregar config.json (%APPDATA%\\DockView\\)"]
    E --> F{"Arquivo existe e é válido?"}
    F -- Não --> G["Usar defaults (Direita, 260px, monitor primário)"]
    F -- Sim --> H["Aplicar preferências e clamp de largura (180px .. 45%)"]
    G --> I["Registrar Panic Hook global (ABM_REMOVE via AtomicIsize)"]
    H --> I
    I --> J["Criar MainWindow (WS_POPUP | WS_CLIPCHILDREN) + Filhos (Header, Splitter, Scroll)"]
    J --> K["Aplicar tema escuro Windows 11 (Immersive Dark Mode + Mica/Acrylic)"]
    K --> L["Registrar AppBar (ABM_NEW → ABM_QUERYPOS → ABM_SETPOS)"]
    L --> M["Registrar ícone no System Tray (Shell_NotifyIconW)"]
    M --> N["Iniciar Timer leve (~500ms) para monitorar ciclo de vida/foco/minimização"]
    N --> O["Loop de mensagens GetMessageW / DispatchMessageW"]
```

---

## 2. Fluxo de Redimensionamento Dinâmico (Splitter Resize)

```mermaid
flowchart TD
    A["Mouse entra no SplitterHandle"] --> B["Cursor muda para IDC_SIZEWE"]
    B --> C["WM_LBUTTONDOWN: SetCapture(splitter_hwnd)"]
    C --> D["WM_MOUSEMOVE: calcula nova largura conforme borda (Direita ou Esquerda)"]
    D --> E["Clamp: max(180px_dpi, min(nova_largura, 45% monitor_width))"]
    E --> F{"Passaram ≥ 16ms desde último ABM_SETPOS?"}
    F -- Não --> G["Agendar atualização pendente"]
    F -- Sim --> H["Executar AppBar.set_pos(nova_largura)"]
    H --> I["Reposicionar Header, Splitter, ScrollContainer"]
    I --> J["Recalcular layout.rs e atualizar DwmUpdateThumbnailProperties"]
    G --> K["WM_LBUTTONUP: ReleaseCapture()"]
    J --> K
    K --> L["Aplicar posição final exata (sem debounce pendente)"]
    L --> M["Persistir width_px em config.json (gravação atômica)"]
```

**Cálculo da largura conforme o lado:**
- **Ancorada à Direita (`Edge::Right`):** `new_width = monitor_rect.right - cursor_x_screen`
- **Ancorada à Esquerda (`Edge::Left`):** `new_width = cursor_x_screen - monitor_rect.left`

---

## 3. Fluxo de Adicionar / Remover Janelas (Seletor `+`)

```mermaid
flowchart TD
    A["Clique no botão '+' no HeaderBar"] --> B["Executar window_enum::list_eligible_windows(self_hwnd)"]
    B --> C["Filtrar: !IsWindowVisible, WS_EX_TOOLWINDOW, título vazio, DWMWA_CLOAKED, já fixada ou própria sidebar"]
    C --> D["Exibir Popup Menu nativo estilizado / lista rápida com título (e checkmark nas já fixadas)"]
    D --> E{"Usuário escolheu uma janela?"}
    E -- Cancelou --> F["Fechar popup sem alterações"]
    E -- Janela não fixada --> G["DwmRegisterThumbnail(slot_hwnd, target_hwnd)"]
    E -- Janela já fixada --> H["DwmUnregisterThumbnail + destruir slot_hwnd"]
    G --> I["Consultar DwmQueryThumbnailSourceSize"]
    I --> J["Recalcular layout.rs e aplicar DwmUpdateThumbnailProperties"]
    H --> J
```

---

## 4. Fluxo de Clique e Foco na Miniatura (`RF05`)

```mermaid
flowchart TD
    A["WM_LBUTTONDOWN na miniatura (SlotWindow[i])"] --> B{"IsWindow(target_hwnd)?"}
    B -- Não --> C["Remover slot automaticamente + DwmUnregisterThumbnail + recalcular layout"]
    B -- Sim --> D{"IsIconic(target_hwnd) (minimizada)?"}
    D -- Sim --> E["ShowWindow(target_hwnd, SW_RESTORE)"]
    D -- Não --> F["Manter estado atual (normal/maximizada)"]
    E --> G["Aplicar bypass seguro de SetForegroundWindow"]
    F --> G
    G --> H["Atualizar destaque visual de janela ativa"]
```

**Sequência segura de bypass de foco:**
1. Obter `fg_hwnd = GetForegroundWindow()`.
2. Obter `fg_thread = GetWindowThreadProcessId(fg_hwnd)` e `current_thread = GetCurrentThreadId()`.
3. Chamar `AllowSetForegroundWindow(ASFW_ANY)`.
4. Se `fg_thread != current_thread`, chamar `AttachThreadInput(current_thread, fg_thread, true)`.
5. Executar `BringWindowToTop(target_hwnd)` e `SetForegroundWindow(target_hwnd)`.
6. Se houve attach, **obrigatoriamente** desfazer com `AttachThreadInput(current_thread, fg_thread, false)`.
7. *Fallback caso `SetForegroundWindow` ainda retorne falso:* simular toque nulo em `VK_MENU` (`Alt` down/up via `SendInput`) apenas se necessário e tentar `SetForegroundWindow` novamente.

---

## 5. Fluxo de Sincronização em Background (Timer ~500ms)

Para manter CPU `< 1%`, **não** há loop ativo. Um timer Win32 (`SetTimer`, intervalo `500ms`) dispara `WM_TIMER` apenas quando a sidebar está visível e executa checagens ultra-rápidas:
1. Para cada slot fixado:
   - Se `!IsWindow(source_hwnd)`: remover slot, chamar `DwmUnregisterThumbnail`, marcar `layout_dirty = true`.
   - Checar `IsIconic(source_hwnd)`: se mudou estado, atualizar badge `"Minimizada"` e opacidade do thumbnail.
   - Checar `DwmQueryThumbnailSourceSize`: se mudou `(cx, cy)`, marcar `layout_dirty = true`.
   - Checar `GetWindowTextW`: se título mudou, atualizar header do slot.
2. Checar `GetForegroundWindow()`: se mudou a janela ativa, repintar apenas os slots que perderam ou ganharam foco (borda de destaque).
3. Se `layout_dirty == true`, recalcular `layout.rs` e atualizar `SetWindowPos` / `DwmUpdateThumbnailProperties`.

---

## 6. Fluxo de System Tray e Menus

| Ação do Menu | Efeito |
| :--- | :--- |
| **Ocultar Sidebar** | Chama `appbar.remove()` (`ABM_REMOVE`) e `ShowWindow(main_hwnd, SW_HIDE)`. Monitor fica 100% livre. |
| **Mostrar Sidebar** | Chama `ShowWindow(main_hwnd, SW_SHOW)` e `appbar.register_and_set_pos(...)` (`ABM_NEW` + `ABM_QUERYPOS` + `ABM_SETPOS`). |
| **Lado: Direita / Esquerda** | Atualiza `config.edge`, chama `appbar.set_edge(...)`, reposiciona splitter na borda interna oposta, recalcula layout e salva `config.json`. |
| **Monitor: Monitor 1 / 2 / ...** | Lista monitores via `EnumDisplayMonitors`; ao selecionar, move AppBar para o `HMONITOR` escolhido, ajusta DPI/clamp e salva `config.json`. |
| **Sair** | Executa `appbar.remove()`, remove ícone do tray (`NIM_DELETE`), destrói thumbnails DWM, salva config se sujo e chama `PostQuitMessage(0)`. |

*(Clique esquerdo simples no ícone do System Tray alterna Ocultar/Mostrar rapidamente.)*

---

## 7. Fluxo de Encerramento Seguro (Zero Ghost-Space)

- **`WM_CLOSE` / Botão Sair:** Chama `cleanup_all()` → `DwmUnregisterThumbnail` em todos os slots → `appbar.remove()` → `tray.remove()` → `DestroyWindow`.
- **`WM_QUERYENDSESSION`:** Retorna `TRUE` (permite shutdown/logoff sem travar o Windows).
- **`WM_ENDSESSION` (`wParam != 0`):** Chama imediatamente `appbar.remove()` e `tray.remove()`.
- **`Panic` em runtime:** `std::panic::set_hook` lê `APPBAR_HWND` atômico e executa `SHAppBarMessage(ABM_REMOVE, ...)` antes do término.
- **`WM_DISPLAYCHANGE` / `ABN_POSCHANGED`:** Reavalia retângulo do monitor selecionado e reaplica `ABM_QUERYPOS` + `ABM_SETPOS` (evita sobreposição com a taskbar ou monitores desconectados).
