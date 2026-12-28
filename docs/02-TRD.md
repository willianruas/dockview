# 02 — TRD: Stack e Arquitetura Técnica (DockView)

> **Pacote:** `P5` — Aplicativo Desktop Nativo Windows 11 (`Rust + Win32 + DWM`)  
> **Target Principal:** `x86_64-pc-windows-msvc`  
> **Regra de Simplicidade:** Dependências mínimas, zero runtime web, zero Electron/WebView2, zero DLLs externas.

---

## 1. Stack Travada

| Camada | Tecnologia / Crate | Justificativa |
| :--- | :--- | :--- |
| **Linguagem** | **Rust** (Edition `2021`, MSRV estável `1.80+`) | Segurança de memória, RAII (`Drop`) nativo para recursos Win32/AppBar/DWM e binário ultra-leve. |
| **API Windows** | Crate oficial **`windows`** (Microsoft, `0.58+` ou estável mais recente compatível) | Bindings gerados direto dos metadados WinMD da Microsoft, com tipos idiomáticos e zero wrappers de terceiros duvidosos. |
| **UI / Renderização** | **Win32 puro** (janelas nativas + GDI / Direct2D leve ou `WM_PAINT` com double-buffer GDI) | Garante < 40 MB RAM, < 1% CPU, controle exato de `HWND` filhos para isolamento do DWM e integração total com `SHAppBarMessage` e `PerMonitorV2`. |
| **Serialização** | `serde` (`derive`) + `serde_json` | Leitura e escrita simples e robusta de `%APPDATA%\DockView\config.json`. |
| **Manifesto & Ícone** | `embed-resource` (ou `winres`) no `build.rs` | Embute `app.manifest` (`PerMonitorV2`, Common Controls v6, compatibilidade Windows 10/11) e ícone `.ico` no `.exe`. |
| **Logging (opcional leve)** | `log` + logger mínimo em arquivo rotativo em `%APPDATA%\DockView\dockview.log` (apenas `warn`/`error` em release, ou `debug` via env var) | Facilita diagnóstico de falhas em campo (`ABM_SETPOS`, `SetForegroundWindow`, `DwmRegisterThumbnail`) sem abrir console. |
| **Subsystem Windows** | `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` | Oculta janela de console preta em builds `release`, mantendo logs visíveis durante desenvolvimento em `debug`. |

> **Decisão sobre `winit + egui` vs Win32 puro:**  
> Adota-se **Win32 puro** como padrão oficial do MVP. Motivos: (1) `SHAppBarMessage` exige controle direto de `HWND`, `WndProc` e mensagens `ABN_*` / `WM_WINDOWPOSCHANGED`; (2) cada miniatura DWM precisa estar sobre área isolada sem ser coberta por swaps gráficos; (3) elimina ~15–25 MB de RAM e overhead de GPU de um contexto OpenGL/WGPU paralelo ao DWM; (4) build mais rápido e zero conflito de DPI.

---

## 2. Features Exatas da Crate `windows`

No `Cargo.toml`, habilitar **apenas** as features necessárias para manter tempo de compilação baixo e superfície auditável:

```toml
[dependencies.windows]
version = "0.58" # ou versão estável atual travada no Cargo.lock
features = [
    "Win32_Foundation",
    "Win32_Graphics_Dwm",
    "Win32_Graphics_Gdi",
    "Win32_Security",
    "Win32_System_LibraryLoader",
    "Win32_System_Threading",
    "Win32_UI_Controls",
    "Win32_UI_HiDpi",
    "Win32_UI_Input_KeyboardAndMouse",
    "Win32_UI_Shell",
    "Win32_UI_WindowsAndMessaging",
]
```

*(Caso o ícone do app seja carregado via `LoadImageW` ou `HICON` da janela via `WM_GETICON`/`GetClassLongPtrW`, nenhuma feature pesada adicional é necessária. `Win32_UI_Input_KeyboardAndMouse` cobre `keybd_event`/`SendInput` para bypass seguro de foco e `TrackMouseEvent` para hover.)*

---

## 3. Manifesto Windows (`app.manifest`)

O `build.rs` deve embutir `assets/app.manifest` contendo:
- `<dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>`
- `<dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>`
- Suporte a **Windows 10/11** (`supportedOS` GUID `{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}`)
- Common Controls v6 para menus nativos e caixas de diálogo modernas.

Além disso, na primeira linha útil de `main()`, chamar defensivamente `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` (ignorando erro caso já aplicado pelo manifesto).

---

## 4. Arquitetura de Janelas e Composição DWM

### Regra Arquitetural de Isolamento (Zero Sobreposição DWM)
A `DwmRegisterThumbnail` desenha diretamente na superfície DWM da janela **destino** (`hwnd_dest`) dentro do `rcDestination` especificado — ou seja, **ela é composta acima de qualquer `WM_PAINT` feito no mesmo `HWND`!**

Para garantir que botões (`+`, `×`), títulos e o badge `"Minimizada"` **nunca** sejam cobertos pela miniatura:

```text
MainWindow (HWND Pai — WS_POPUP | WS_CLIPCHILDREN, AppBar registrada)
 ├── HeaderBar (HWND filho — altura fixa escalada por DPI, ex: 40px @100%)
 │    └── Desenha título "DockView", contador de janelas e botão "+"
 ├── SplitterHandle (HWND filho — largura 5px na borda interna, cursor IDC_SIZEWE)
 └── ScrollContainer (HWND filho — WS_CLIPCHILDREN, área rolável)
      └── SlotWindow[i] (HWND filho por miniatura fixada)
           ├── Área superior/interna da miniatura (rcDestination do DWM)
           │    └── DwmRegisterThumbnail(SlotWindow[i], source_hwnd)
           └── OverlayWindow[i] (opcional / HWND filho WS_POPUP ou child com altura restrita)
                ├── HeaderStrip / HoverBar (faixa superior do slot quando em hover: título + "×")
                └── MinimizedBadge (faixa/cartão central ou inferior apenas quando IsIconic == true)
```

> **Alternativa mais limpa e performática para o Slot (Recomendada):**  
> Dentro de cada `SlotWindow[i]`, reservar o **topo** (`22px` escalado por DPI, ou exibido/expandido no hover) fora do `rcDestination` do DWM — ou usar um **micro-`HWND` filho dedicado** (`ThumbnailSurface`) cuja área é `rcDestination` e um `OverlayStrip` separado (ou reduzir `rcDestination` quando em hover/minimizado).  
> **Melhor prática Win32 sem flickering de layered child windows:**
> - **Modo Normal:** `rcDestination` ocupa a área útil da miniatura (com `1px` de margem para desenhar a borda de foco/hover no `SlotWindow`).
> - **Estado Minimizado (`IsIconic`):** `rcDestination` com opacidade reduzida (`opacity = 110` em `DWM_THUMBNAIL_PROPERTIES`) ou **oculto/recuado** acima do badge, permitindo que o `SlotWindow` pinte o ícone/label `"Minimizada"` em área livre de composição DWM (ou `DWM_THUMBNAIL_PROPERTIES.fVisible = false` quando minimizada? Não: manter visível com opacidade baixa + faixa `"Minimizada"` **fora** do `rcDestination` ou em um pequeno `HWND` filho `Overlay` com `SetWindowPos(HWND_TOP)`).
> - **Estado Hover:** Recuar `rcDestination.top` em `24px` (ou reservar sempre um cabeçalho compacto de `22px` com ícone + título + `×` discreto no hover). **Reservar uma barra de título compacta (`22px`) no topo de cada slot** é a solução Win32 mais sólida, zero-flicker, 100% compatível com DWM e mantém o aspect ratio exato da miniatura abaixo dela!

---

## 5. Resiliência Zero Ghost-Space (Obrigatório)

A falha mais crítica de qualquer AppBar no Windows é encerrar sem chamar `SHAppBarMessage(ABM_REMOVE)`. O DockView implementa **4 camadas redundantes de proteção**:

1. **RAII (`impl Drop for AppBarGuard`):** Toda vez que a struct sai de escopo, executa `remove()` (`ABM_REMOVE`) de forma idempotente (`is_registered: bool`).
2. **Handler de Mensagens do Sistema:** Trata `WM_CLOSE`, `WM_DESTROY`, `WM_QUERYENDSESSION` (retorna `TRUE`) e `WM_ENDSESSION` (quando `wparam != 0`, chama `appbar.remove()` imediatamente antes do SO finalizar o processo).
3. **`std::panic::set_hook`:** Guarda o `isize` do `HWND` principal em um `static AtomicIsize` global. Se ocorrer qualquer panic em qualquer thread, o hook chama `SHAppBarMessage(ABM_REMOVE, ...)` antes de propagar o panic.
4. **Re-registro em `ABN_POSCHANGED` / `WM_DISPLAYCHANGE` / `WM_DPICHANGED`:** Quando o usuário muda resolução, conecta/desconecta monitor ou move a barra de tarefas do Windows, o DockView revalida o monitor alvo e reaplica `ABM_QUERYPOS` + `ABM_SETPOS`.

---

## 6. Segurança e Operação Local

- **Single Instance:** Cria um Named Mutex (`Local\DockView_SingleInstance_Mutex`). Se já existir instância rodando, exibe aviso discreto (ou envia mensagem customizada para mostrar a sidebar) e encerra com código `0`.
- **Zero Elevação Desnecessária:** Roda com privilégio de usuário comum (`asInvoker` no manifesto). Caso uma janela de origem esteja rodando como Administrador (UIPI), o foco/DWM respeita as restrições do Windows sem quebrar o app.
- **Zero Rede:** O DockView não abre portas, não faz chamadas HTTP e não envia telemetria.
- **Sanitização de Paths:** Usa APIs Win32/ambiente (`%APPDATA%\DockView\`) para configuração local; gravação atômica (`config.json.tmp` → `rename`).

---

## 7. Estratégia de Build e Distribuição

### Perfil `release` no `Cargo.toml`
```toml
[profile.release]
opt-level = "z" # ou 3 se preferir velocidade máxima de pintura (ambos ficam pequenos)
lto = true
codegen-units = 1
panic = "abort" # ATENÇÃO: com panic = "abort", o panic::set_hook AINDA roda antes do abort!
strip = true
```
> **Nota importante sobre `panic = "abort"`:** Mesmo com `panic = "abort"`, o Rust **executa o `std::panic::set_hook`** antes de abortar o processo — então nosso `ABM_REMOVE` via `AtomicIsize` funciona normalmente. Se quiser também que `Drop` rode durante unwinding em testes/erros recuperáveis, pode-se manter `panic = "unwind"` (padrão) com ganho mínimo de tamanho (~100 KB). **Recomendação: manter `panic = "unwind"` no MVP** para garantir ambas as camadas (`Drop` + `panic_hook`).

### Artefato Final
- Binário único portátil: `target/release/dockview.exe` (meta: **< 2 MB**).
- Nenhuma instalação obrigatória para uso no MVP; pode rodar direto de qualquer pasta.
