# DockView

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20(x64)-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Windows 10/11" />
  <img src="https://img.shields.io/badge/Rust-Win32%20%2B%20DWM-CE422B?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Tamanho-~430%20KB-3B82F6?style=for-the-badge" alt="Tamanho ~430 KB" />
  <img src="https://img.shields.io/badge/Idiomas-PT--BR%20%7C%20EN-8B5CF6?style=for-the-badge" alt="PT-BR e English" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/Licen%C3%A7a-MIT-22C55E?style=for-the-badge" alt="MIT License" /></a>
</p>

> **Problema:** precisar monitorar várias janelas ao mesmo tempo (chat, terminal, dashboards, vídeos) sem consumir muita estrutura do PC e sem que janelas maximizadas cubram tudo.  
> **Solução:** adicionar uma barra lateral fixa nativa no Windows 11 que exibe **miniaturas ao vivo** diretamente pela GPU (via `AppBar` + `DWM`), em um único executável portátil de ~430 KB.

<p align="center">
  <img src="assets/preview.jpg" alt="Ilustração do DockView em uso no Windows 11" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/willianruas/dockview/releases/latest/download/DockView-v0.5.0-windows-x64.zip">
    <img src="https://img.shields.io/badge/%E2%AC%87%EF%B8%8F%20BAIXAR%20DOCKVIEW%20v0.5.0-PACOTE%20COMPLETO%20(.ZIP)-3B82F6?style=for-the-badge" alt="Baixar DockView v0.5.0 ZIP" />
  </a>
  &nbsp;
  <a href="https://github.com/willianruas/dockview/releases/latest/download/dockview.exe">
    <img src="https://img.shields.io/badge/EXECUT%C3%81VEL%20DIRETO-.EXE-18181B?style=for-the-badge" alt="Baixar dockview.exe" />
  </a>
</p>

<p align="center">
  <sub>Sem Electron · Sem WebView2 · Sem instalador · Sem telemetria · Auto-atualização opcional via GitHub Releases</sub>
</p>

---

## Download Rápido (sem precisar usar Git)

| Opção | Arquivo | Ideal para |
| :--- | :--- | :--- |
| **Recomendada** | [**`DockView-v0.5.0-windows-x64.zip`**](https://github.com/willianruas/dockview/releases/latest/download/DockView-v0.5.0-windows-x64.zip) | Pacote completo (`dockview.exe`, `README.md` e `LICENSE`). |
| **Direta** | [**`dockview.exe`**](https://github.com/willianruas/dockview/releases/latest/download/dockview.exe) | Executável único portátil (~430 KB). |
| **Histórico** | [**Todas as Releases**](https://github.com/willianruas/dockview/releases/latest) | Consultar notas de versão e downloads anteriores. |

### Como usar em 3 passos

1. **Baixe** o arquivo `.zip` acima, clique com o botão direito e escolha **Extrair tudo...** (ou baixe direto o `dockview.exe`).
2. **Abra** com um duplo clique em **`dockview.exe`** — não precisa instalar nada.
3. **Adicione janelas** clicando no botão **`+ Adicionar janela`** no meio da barra.
   - Clique em qualquer miniatura para restaurar e focar a janela.
   - Arraste a borda interna para redimensionar.
   - Clique no **`×`** no canto superior direito (ou pelo ícone perto do relógio → **Sair**) para fechar.

> [!TIP]
> Se o Windows exibir o aviso azul **SmartScreen** na primeira execução, clique em **Mais informações → Executar assim mesmo**. Isso ocorre apenas porque o binário ainda não possui certificado digital pago.

## Recursos

- **Reserva real de espaço (AppBar):** usa `SHAppBarMessage` (`ABM_NEW`, `ABM_QUERYPOS`, `ABM_SETPOS`, `ABM_REMOVE`) para que janelas maximizadas respeitem automaticamente o limite da sidebar.
- **Proteção Zero Ghost-Space:** liberação idempotente da AppBar via `Drop` RAII, `WM_CLOSE`, `WM_DESTROY`, `WM_ENDSESSION` e `std::panic::set_hook`.
- **Miniaturas ao vivo (DWM):** composição feita na GPU pelo Desktop Window Manager, com registro na janela principal top-level e recorte proporcional (`rcSource`) para nunca cobrir botões ou títulos.
- **Layout proporcional com scroll:** preserva o *aspect ratio* das janelas de origem, comprime proporcionalmente até o piso de `90px` e ativa rolagem vertical suave com a roda do mouse.
- **Redimensionamento dinâmico:** arraste a borda interna (splitter) entre `180px` e `45%` da largura útil do monitor; largura, lado, monitor e auto-esconder são salvos de forma atômica em `%APPDATA%\DockView\config.json`.
- **Auto-esconder opcional:** recolhe a sidebar para uma faixa fina de `5px` na borda do monitor (liberando 100% da tela para janelas maximizadas) e expande automaticamente ao passar o mouse.
- **Foco rápido e controle por clique:** clique esquerdo em qualquer miniatura restaura (se minimizada) e traz a janela à frente; se já estiver em evidência, minimiza. Clique com o **botão do meio** fecha a janela de origem.
- **Reordenação por arrastar e soltar:** arraste qualquer miniatura para cima ou para baixo para reorganizar a ordem ao vivo.
- **Ações em lote:** adicione todas as janelas elegíveis abertas (ou limpe todas as miniaturas) em um clique pelo menu `+ Adicionar janela`.
- **Barra de aplicativos rápidos:** grade compacta de ícones favoritos na parte inferior com botão `+` (`.exe`/`.lnk`), clique para abrir, botão direito para remover e persistência automática no `config.json`.
- **Menu de configurações (`⚙`):** ao lado de `»` no cabeçalho — escolha lado, monitor, **Exibir/ocultar nome das janelas** (ganhando mais área de miniatura; clique direito na miniatura continua permitindo remover ou fechar), **Idioma (`Português (BR)` / `English`)**, auto-esconder, **Sempre no topo**, **Opacidade da barra** (`100%`, `92%`, `82%`), **Tamanho mínimo das miniaturas** (`90px`, `130px`, `180px`), **Iniciar com o Windows**, **Adicionar ao menu do Windows Explorer** (botão direito na Área de Trabalho/Explorer sem precisar de Admin), **Buscar atualizações agora / automaticamente**, abrir pasta de configuração e restaurar padrões.
- **Auto-atualização nativa (WinHTTP):** verifica novas versões no GitHub Releases em segundo plano (sem travar a UI), baixa o novo `dockview.exe`, substitui o binário de forma segura e reinicia o aplicativo automaticamente. Pode ser desativada a qualquer momento em `⚙ → Buscar atualizações automaticamente`.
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
  "auto_hide": false,
  "always_on_top": false,
  "opacity_percent": 100,
  "min_thumb_logical_h": 90,
  "show_window_titles": true,
  "auto_check_updates": true,
  "language": "pt",
  "pinned_apps": []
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
