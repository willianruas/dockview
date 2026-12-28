# 01 — PRD: DockView (Sidebar Nativa de Monitoramento por Miniaturas — Windows 11)

> **Arquitetura:** Aplicativo Desktop Nativo Windows (`Rust + Win32 + DWM`)  
> **Isolamento de Stack:** Sem React, Next.js, Tailwind, `tweakcn`, `shadcn`, Docker ou banco em nuvem.  
> **Plataforma Alvo:** Windows 11 (`x86_64-pc-windows-msvc`, compatível com Windows 10 21H2+ via fallback de backdrop).

---

## 1. Visão Geral

O **DockView** é um aplicativo desktop ultra-leve escrito em **Rust** para Windows 11 que reserva uma barra lateral fixa no monitor (sem sobreposição de janelas maximizadas, via `SHAppBarMessage`) para exibir miniaturas em tempo real de janelas abertas utilizando a **DWM Thumbnail API**, com redimensionamento dinâmico da barra e autodimensionamento proporcional das miniaturas.

Toda a composição de vídeo das miniaturas é delegada à GPU pelo Desktop Window Manager (DWM), garantindo consumo mínimo de CPU e RAM enquanto mantém visibilidade contínua de múltiplas janelas críticas (chat, logs, dashboards, vídeo-chamadas, terminais, monitoramento).

---

## 2. Problema e Dores Resolvidas

| Dor Atual no Windows 11 | Como o DockView Resolve |
| :--- | :--- |
| Janelas maximizadas cobrem ferramentas de monitoramento, logs, chats ou dashboards secundários. | Reserva real de área de trabalho via **AppBar** (`SHAppBarMessage`): janelas maximizadas respeitam o limite da sidebar automaticamente. |
| Usar "Always on Top" manual gera sobreposição de botões, abas e barras de rolagem da janela principal. | Zero sobreposição: a sidebar ocupa uma faixa exclusiva do monitor escolhida pelo usuário (Direita ou Esquerda). |
| Alternar constantemente via `Alt+Tab` ou `Win+Tab` quebra o fluxo de foco. | Miniaturas **ao vivo** via DWM com clique único para restaurar e focar a janela de origem. |
| Apps Electron/WebView para gerenciamento de janelas consomem 150–400 MB de RAM e CPU elevada. | Binário nativo em Rust + Win32 puro com meta de **< 1% CPU em idle** e **< 40 MB RAM**. |
| Ferramentas caseiras de AppBar deixam "espaço fantasma" (faixa inutilizável na tela) ao travar ou fechar. | Garantia arquitetural **Zero Ghost-Space**: `Drop` RAII + handlers de `WM_DESTROY`/`WM_ENDSESSION` + `std::panic::set_hook` chamando `ABM_REMOVE`. |

---

## 3. Personas

1. **Operador / Desenvolvedor Power-User (Primária):** Trabalha em monitor 2K/4K ou setup multi-monitor com escalas DPI mistas (ex.: 100% + 150%). Quer acompanhar terminal, pipeline de build, Teams/Slack ou dashboard enquanto codifica em janela maximizada.
2. **Analista de Operações / Trading / Suporte (Secundária):** Precisa manter visíveis 3 a 6 janelas em paralelo sem precisar dedicar um monitor inteiro para isso, alternando o foco com um clique.

---

## 4. Escopo do MVP

### Incluído (In Scope)
- **RF01 — Sidebar com Reserva de Espaço (AppBar):** Registro via `SHAppBarMessage` (`ABM_NEW`, `ABM_QUERYPOS`, `ABM_SETPOS`, `ABM_REMOVE`), ancoragem na borda **Direita** (padrão) ou **Esquerda**, respeito absoluto por janelas maximizadas e seleção de monitor em ambientes multi-tela.
- **RF02 — Redimensionamento Dinâmico da Sidebar:** Borda arrastável (splitter) interna com largura mínima `180px` e máxima `45%` da largura útil do monitor; atualização de `ABM_SETPOS` com debounce (~16ms / 60fps); persistência em `%APPDATA%\DockView\config.json`.
- **RF03 — Motor de Miniaturas ao Vivo (DWM):** Listagem de janelas elegíveis via `EnumWindows` (filtrando invisíveis, `WS_EX_TOOLWINDOW`, `DWMWA_CLOAKED` e a própria sidebar), seletor rápido (`+`) para fixar/desafixar, `DwmRegisterThumbnail` / `DwmUpdateThumbnailProperties` (`fVisible = true`, `fSourceClientAreaOnly = true`), e limpeza automática (`DwmUnregisterThumbnail`) quando `!IsWindow(hwnd)`.
- **RF04 — Autodimensionamento Proporcional das Miniaturas:** Recálculo dinâmico ao alterar largura da sidebar, adicionar/remover miniatura ou mudar proporção da janela de origem (`DwmQueryThumbnailSourceSize`). Preserva aspect ratio; cabe tudo em 100% da largura útil (padding `8px`); se exceder altura, comprime proporcionalmente até `90px` mínimos; abaixo disso, ativa rolagem vertical suave.
- **RF05 — Interação e Foco na Janela:** Clique esquerdo restaura se minimizada (`SW_RESTORE`) e foca a janela de origem contornando a trava de foco do Windows (`AttachThreadInput` / `AllowSetForegroundWindow` / tecla nula `Alt`). Hover exibe título e botão `×` para remover. Badge sutil `"Minimizada"` quando `IsIconic(hwnd)`. Destaque visual na miniatura da janela ativa.
- **RF06 — System Tray e Controles Rápidos:** Ícone na bandeja com menu de contexto: *Ocultar/Mostrar Sidebar* (libera/readquire espaço da AppBar), *Trocar lado (Esquerda / Direita)*, *Selecionar monitor* (submenu multi-tela) e *Sair* (libera AppBar e encerra).
- **Resiliência Zero Ghost-Space:** RAII (`Drop`), `WM_DESTROY`, `WM_ENDSESSION`, `WM_QUERYENDSESSION`, `std::panic::set_hook` e prevenção de instância duplicada (Named Mutex).

### Fora de Escopo (Out of Scope para o MVP)
- Captura de vídeo, gravação ou streaming das miniaturas (DWM exibe ao vivo apenas na GPU local).
- Renderização de conteúdo de janelas de outros desktops virtuais ou máquinas remotas além do que o Windows já expõe como `HWND` local.
- Tema claro customizável, skins ou loja de plugins.
- Reordenação drag-and-drop avançada de slots (pode entrar na v1.1).
- Auto-start com o Windows via instalador MSI/MSIX (pode ser adicionado via registro na v1.1).
- Sincronização em nuvem de configurações.

---

## 5. Requisitos Não-Funcionais (RNF)

| ID | Categoria | Critério Mensurável |
| :--- | :--- | :--- |
| **RNF01** | Segurança de AppBar (Zero Ghost-Space) | 100% dos caminhos normais de saída (`Sair`, `WM_DESTROY`, `WM_ENDSESSION`, panic Rust) chamam `SHAppBarMessage(ABM_REMOVE)`. |
| **RNF02** | Performance — CPU | Consumo de CPU em idle **< 1%** (sem busy-loop; timer leve apenas para sincronização de ciclo de vida/dimensões). |
| **RNF03** | Performance — RAM | Working set em idle **< 40 MB** com até 6 miniaturas ativas. |
| **RNF04** | Nitidez DPI / Multi-Monitor | Manifesto `PerMonitorV2` embutido; textos, ícones e bordas nítidos em monitores 100%, 125%, 150%, 175% e 200% e ao mover entre telas. |
| **RNF05** | Acabamento Visual | Tema escuro nativo Windows 11 (`#18181B` / Mica ou Acrylic via DWM quando suportado), bordas sutis `1px`, destaque claro na janela ativa. |
| **RNF06** | Persistência Confiável | Gravação atômica em `%APPDATA%\DockView\config.json` (arquivo temporário + rename), tolerante a arquivo ausente ou corrompido (fallback para defaults). |
| **RNF07** | Estabilidade de UI | Controles de UI (header, botão `+`, botão `×`, splitter, badge `"Minimizada"`) nunca são cobertos pela composição DWM da miniatura. |

---

## 6. User Stories Principais

- **US01:** Como usuário, quero abrir o DockView e ver uma sidebar fixa na borda direita que impede janelas maximizadas (como Chrome ou VS Code) de cobri-la.
- **US02:** Como usuário, quero arrastar a borda interna da sidebar para deixá-la mais larga ou mais estreita e ver as janelas maximizadas se ajustarem imediatamente, com a largura salva para a próxima execução.
- **US03:** Como usuário, quero clicar em `+`, ver uma lista limpa das janelas abertas com ícone e título, e fixar as que desejo monitorar.
- **US04:** Como usuário, quero clicar em qualquer miniatura (mesmo se estiver minimizada) para trazê-la imediatamente à frente com foco.
- **US05:** Como usuário, quero saber visualmente quando uma janela monitorada está minimizada (badge) ou é a janela ativa atual (borda de destaque).
- **US06:** Como usuário, quero que ao fechar uma janela monitorada ela suma automaticamente da sidebar sem deixar slot quebrado ou erro.
- **US07:** Como usuário, quero ocultar temporariamente a sidebar pelo ícone na bandeja do sistema (liberando 100% do monitor) e restaurá-la depois com um clique.
- **US08:** Como usuário, quero trocar a sidebar entre esquerda/direita e escolher o monitor em setups com múltiplas telas.

---

## 7. Métricas de Sucesso do MVP

- Maximizar o Chrome/VS Code no mesmo monitor respeita exatamente a borda da sidebar (0px de sobreposição ou fresta indevida).
- Fechar pelo Tray, `Alt+F4`, `taskkill /IM dockview.exe` (encerramento gracioso) ou shutdown do Windows libera 100% da área de trabalho.
- CPU idle ≤ 1% e RAM ≤ 40 MB medidos no Gerenciador de Tarefas do Windows 11 com 4 miniaturas ativas.
- Redimensionamento fluido sem flicker grave nem travamento do shell do Windows.
- Transição de foco por clique funciona de forma confiável entre janelas maximizadas, em segundo plano e minimizadas.
