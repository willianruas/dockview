# 04 — Camada de Consumo, UX Nativa Windows 11 e Outputs (DockView)

> Conforme o padrão `P5` (sem Web UI React/Tailwind/tweakcn/shadcn), este documento especifica a **experiência visual nativa Win32/DWM**, a anatomia da sidebar, os tokens de cor/escala, cursores e o contrato de configuração persistida em disco.

---

## 1. Direção Visual (Windows 11 Dark Nativo)

O DockView deve parecer um **componente nativo do Windows 11** (estilo Painel de Widgets / Snap Assist / DevToys escuro), discreto e silencioso para não competir visualmente com as janelas que monitora.

### Paleta Nativa (RGB / Hex)

| Token | Hex | Uso |
| :--- | :--- | :--- |
| `BG_BASE` | `#18181B` | Fundo principal da sidebar (fallback sólido caso Mica/Acrylic não esteja disponível). |
| `BG_HEADER` | `#1F1F23` | Faixa superior da sidebar e barra de título compacta dos slots. |
| `BG_SLOT_IDLE` | `#202024` | Fundo do slot quando a janela está minimizada ou carregando. |
| `BG_SLOT_HOVER` | `#2A2A30` | Fundo do header/borda do slot no hover. |
| `BORDER_SUBTLE` | `#27272A` | Divisor `1px` entre seções e contorno padrão dos slots. |
| `BORDER_SPLITTER` | `#3F3F46` | Linha sutil de arraste do splitter (acende em hover/drag). |
| `ACCENT_ACTIVE` | `#3B82F6` | Borda `2px` de destaque na miniatura da **janela atualmente ativa**. |
| `TEXT_PRIMARY` | `#F4F4F5` | Título "DockView" e título das janelas no slot. |
| `TEXT_MUTED` | `#A1A1AA` | Contador, estado vazio e badge `"Minimizada"`. |
| `DANGER_HOVER` | `#EF4444` | Fundo/ícone do botão `×` ao passar o mouse sobre ele. |

### Integração DWM Windows 11
- `DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &1, ...)`
- `DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &DWMSBT_MAINWINDOW /* Mica */ ou &DWMSBT_TRANSIENTWINDOW /* Acrylic */, ...)` — com fallback silencioso se retornar erro (ex.: Windows 10 ou modo sem transparência).
- `DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_DONOTROUND, ...)` — bordas retas na AppBar encostada na borda do monitor; cantos suaves (`6px`–`8px` via `RoundRect` ou `DWMWCP_ROUNDSMALL`) apenas nos slots internos.

---

## 2. Anatomia da Sidebar

```text
+-----------------------------------+   ← Largura inicial: 260px (@100% DPI)
| [≡] DockView    (3)         [ + ] |   ← HeaderBar (40px @100% DPI, BG_HEADER)
+-----------------------------------+   ← Divisor 1px (BORDER_SUBTLE)
||+-------------------------------+||   ← Padding lateral: 8px; Splitter: 5px na borda interna
|||  [ico] Chrome — Docs      [×] |||   ← SlotHeader (22px @100% DPI)
|||  +-------------------------+  |||
|||  |                         |  |||
|||  |   DWM Live Thumbnail    |  |||   ← ThumbnailSurface (aspect ratio preservado)
|||  |    (rcDestination)      |  |||
|||  |                         |  |||
|||  +-------------------------+  |||
||+-------------------------------+||   ← Slot ativo: borda 2px ACCENT_ACTIVE
||                                 ||   ← Gap vertical entre slots: 8px
||+-------------------------------+||
|||  [ico] VS Code            [×] |||
|||  +-------------------------+  |||
|||  |   [Minimizada]          |  |||   ← Badge sutil quando IsIconic == true
|||  |   (frame congelado      |  |||     (opacidade DWM reduzida + label abaixo/sobre faixa)
|||  |    opacidade baixa)     |  |||
|||  +-------------------------+  |||
||+-------------------------------+||
||                                 ||
||   Scroll suave se exceder       ||
||   altura com min = 90px/slot    ||
+-----------------------------------+
```

### Comportamento do Splitter (`RF02`)
- Posicionado na **borda interna** (borda esquerda se sidebar ancorada à direita; borda direita se ancorada à esquerda).
- Área de hit-test: `6px` escalado por DPI (confortável para agarrar com mouse sem desperdiçar largura).
- Cursor ao passar o mouse: `IDC_SIZEWE`.
- Feedback visual: linha `1px` sutil em repouso; barra `2px` em `#3B82F6` / `#52525B` durante hover e arraste.

### Estado Vazio (0 janelas fixadas)
- Exibir texto centralizado discreto em `TEXT_MUTED`:
  - Título: `"Nenhuma janela fixada"`
  - Subtítulo: `"Clique em + para monitorar janelas ao vivo."`

### Tipografia
- Fonte do sistema via `SystemParametersInfoW(SPI_GETNONCLIENTMETRICS)` ou `Segoe UI Variable Text` (fallback `Segoe UI`), com altura calculada dinamicamente pelo DPI do monitor (`MulDiv(base_pt, dpi, 96)`).

---

## 3. Cursores e Micro-Interações

| Elemento | Ação | Feedback |
| :--- | :--- | :--- |
| **Splitter** | Hover / Drag | Cursor `IDC_SIZEWE`, borda iluminada, resize em tempo real (~16ms debounce). |
| **Botão `+`** | Hover / Click | Fundo sutil `#27272A`, abre popup com janelas elegíveis. |
| **Slot / Miniatura** | Hover | Cursor `IDC_HAND`, borda clareia, botão `×` fica mais visível. |
| **Slot / Miniatura** | Clique esquerdo | Restaura (se minimizada) e foca a janela de origem. |
| **Botão `×` do slot** | Hover / Click | Fundo `DANGER_HOVER` (`#EF4444`), remove a miniatura sem focar a janela de origem. |
| **ScrollContainer** | Roda do mouse (`WM_MOUSEWHEEL`) | Desloca verticalmente de forma suave quando conteúdo > altura útil. |

---

## 4. Outputs Persistidos e Diagnóstico

### Arquivo de Configuração: `%APPDATA%\DockView\config.json`
```json
{
  "version": 1,
  "edge": "right",
  "width_px": 260,
  "monitor_device": null,
  "always_show_close_on_hover": true
}
```
- **`version`:** `1` (permite migrações futuras sem quebrar config do usuário).
- **`edge`:** `"right"` (padrão) ou `"left"`.
- **`width_px`:** Largura lógica em pixels (escalada pelo DPI do monitor atual ou pixels físicos — padronizar **largura lógica @96 DPI** e converter com `dpi / 96.0` evita distorção ao trocar de monitor 4K para Full HD!).
- **`monitor_device`:** `null` (usa monitor primário) ou `szDevice` retornado por `MONITORINFOEXW` (ex.: `"\\\\.\\DISPLAY2"`). Se o monitor salvo não existir mais, fallback seguro para o monitor primário.

### Logs de Diagnóstico (opcional / leve)
- Local: `%APPDATA%\DockView\dockview.log` (apenas eventos relevantes: startup, erro em `ABM_*`, erro em `DwmRegisterThumbnail`, falha de config, panic).
