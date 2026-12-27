//! Fundação da shell adaptativa mobile do LightCraft (Android).
//!
//! Este módulo é **Rust puro, só `std`, sem dependências**: ele não desenha
//! nada, só decide *como* a tela deve ser organizada para um tamanho útil de
//! janela. A shell (egui) lê o [`LayoutPlan`] e desenha a partir dele.
//!
//! ## Como integrar depois no `ui-egui`
//!
//! 1. Em `crates/ui-egui/src/lib.rs`, declarar o módulo:
//!
//!    ```ignore
//!    mod mobile_layout;
//!    ```
//!
//! 2. A cada frame (ou quando o tamanho mudar), pedir o plano com o tamanho
//!    útil da janela e guardar o resultado para desenhar navegação, painel,
//!    bottom sheet, filmstrip etc. a partir dos campos do plano:
//!
//!    ```ignore
//!    let rect = ctx.screen_rect();
//!    let plano = mobile_layout::plan(rect.width(), rect.height());
//!    ```
//!
//! ## Unidades: dp = pt do egui após a escala
//!
//! Todos os valores deste módulo estão em **dp** (density-independent
//! pixels). No egui, 1 pt já é uma unidade lógica: o egui multiplica pelos
//! `pixels_per_point` do aparelho na hora de rasterizar. Ou seja,
//! **dp aqui = pt do egui depois da escala** — passe `rect.width()` /
//! `rect.height()` direto, sem converter, e use os valores do plano direto
//! como tamanhos em pt. Não passe pixels físicos.
//!
//! ## Contrato de entrada
//!
//! `width_dp`/`height_dp` são o tamanho **útil** da janela, já sem os insets
//! do sistema (barra de status, barra de gestos, recorte da câmera). Quem
//! chama subtrai os insets reais da plataforma antes; o campo
//! `safe_area_min_insets` do plano é só um respiro mínimo adicional que a
//! shell deve garantir com `max(inset_do_sistema, mínimo_do_plano)`.
//!
//! A classificação é pelo **tamanho útil, não pelo aparelho**: uma janela
//! dividida (split screen) ou redimensionada cai no caso que combina com o
//! tamanho dela, mesmo num tablet. É isso que faz os 6 casos funcionarem
//! também em janela dividida, dobrável e multi-janela.
//!
//! ## Regras que o plano garante
//!
//! - **Foto dominante**: no estado padrão (sheet no peek, painel como
//!   planejado), a foto ocupa pelo menos [`MIN_PHOTO_AREA_FRACTION`] da área
//!   da janela em qualquer tamanho realista; se um tamanho extremo ameaçar
//!   isso, o plano degrada nesta ordem: encolhe o peek do sheet, some com a
//!   filmstrip, some com a barra superior, recolhe o painel lateral e por
//!   fim esconde o rail. A navegação inferior rotulada nunca é sacrificada.
//! - **Alvos de toque ≥ 48dp** ([`MIN_TOUCH_TARGET_DP`]) em todos os casos.
//! - **Nada essencial só em hover/tooltip**: toda ação principal tem lugar
//!   visível e rotulado (navegação inferior, rail rotulado ou painel).
//! - **Sliders sempre com botões −/+ e modo fino** (arrastar com precisão),
//!   porque dedo não tem a precisão do mouse.
//! - **Antes/depois por segurar** a foto, em todos os casos.

// ---------------------------------------------------------------------------
// Constantes de breakpoint e de tamanho (dp). Cada decisão comentada.
// ---------------------------------------------------------------------------

/// Alvo de toque mínimo. 48dp é o mínimo recomendado no Android; abaixo
/// disso o dedo erra e a edição vira frustração. Vale para todos os casos.
pub const MIN_TOUCH_TARGET_DP: f32 = 48.0;

/// Largura máxima (retrato) do celular pequeno: aparelhos de ~320–360dp.
/// Até aqui a tela é apertada demais para filmstrip fixa junto da foto.
pub const SMALL_PHONE_MAX_WIDTH_DP: f32 = 380.0;

/// Largura máxima (retrato) que ainda tratamos como celular cheio
/// (~390–430dp nos aparelhos grandes, com folga). Acima disso e abaixo de
/// tablet é janela intermediária: metade de tablet, dobrável ou split.
pub const LARGE_PHONE_MAX_WIDTH_DP: f32 = 480.0;

/// Largura mínima (retrato) para ser tablet: 600dp é o breakpoint clássico
/// de "medium" do Android. Tablet retrato típico: ~600–900dp de largura.
pub const TABLET_MIN_WIDTH_DP: f32 = 600.0;

/// Largura mínima (paisagem, com altura de tablet) para o layout de tablet
/// paisagem. Tablets pequenos em paisagem têm ~800dp; 700 dá folga para
/// janela redimensionada sem cair no layout de celular.
pub const TABLET_LANDSCAPE_MIN_WIDTH_DP: f32 = 700.0;

/// Altura abaixo da qual uma janela em paisagem é "baixa" como a de um
/// celular deitado (~360–430dp de altura). Com altura ≥ 500dp já é tablet
/// ou janela alta o bastante para o layout de tablet.
pub const LANDSCAPE_PHONE_MAX_HEIGHT_DP: f32 = 500.0;

/// Altura abaixo da qual uma janela em retrato é curta demais para ser um
/// celular em tela cheia (celular retrato tem ~640dp+ de altura). É o caso
/// clássico da metade superior/inferior do split screen (ex.: 412×450).
pub const SHORT_PORTRAIT_MAX_HEIGHT_DP: f32 = 560.0;

/// Largura mínima para caber rail rotulado + painel sem esmagar a foto.
/// Abaixo disso (ex.: tablet paisagem de 800dp) o rail some e sobra só o
/// painel — degradação graciosa em vez de foto espremida.
pub const RAIL_MIN_WIDTH_DP: f32 = 1024.0;

/// Largura mínima (tablet retrato) para trocar o bottom sheet largo por
/// painel lateral fixo. Abaixo de 720dp o painel roubaria foto demais.
pub const TABLET_PORTRAIT_PANEL_MIN_WIDTH_DP: f32 = 720.0;

/// Altura da navegação inferior rotulada (ícone + rótulo + respiro da barra
/// de gestos). Rotulada sempre: nada essencial escondido em ícone mudo.
pub const BOTTOM_NAV_HEIGHT_DP: f32 = 64.0;

/// Navegação inferior um pouco mais baixa em janela dividida, onde cada dp
/// de altura conta, mas ainda acima do alvo de toque mínimo.
pub const BOTTOM_NAV_COMPACT_HEIGHT_DP: f32 = 56.0;

/// Largura do rail rotulado (ícone + rótulo embaixo). Rail só de ícones
/// exigiria tooltip/hover para descobrir o que é — proibido aqui.
pub const RAIL_WIDTH_DP: f32 = 88.0;

/// Painel lateral do celular em paisagem: estreito (faixa 240–280dp) para
/// não roubar largura da foto, e recolhível para a foto tomar a tela toda.
/// Em paisagem não há bottom sheet alto: altura é o recurso escasso.
pub const PHONE_LANDSCAPE_PANEL_WIDTH_DP: f32 = 264.0;

/// Painel lateral em janela dividida em paisagem: um pouco mais estreito
/// que o do celular deitado, porque a janela já é menor.
pub const SPLIT_PANEL_WIDTH_DP: f32 = 248.0;

/// Painel lateral do tablet retrato largo.
pub const TABLET_PORTRAIT_PANEL_WIDTH_DP: f32 = 320.0;

/// Painel lateral do tablet paisagem: o mais largo, com espaço para
/// sliders confortáveis e scopes no topo.
pub const TABLET_PANEL_WIDTH_DP: f32 = 340.0;

/// Teto do painel lateral como fração da largura da janela. Garante que,
/// mesmo numa janela estreita, o painel nunca passe de 42% da largura.
pub const PANEL_MAX_WIDTH_FRACTION: f32 = 0.42;

/// Altura da filmstrip (tira de miniaturas) onde ela é fixa.
pub const FILMSTRIP_HEIGHT_DP: f32 = 72.0;

/// Filmstrip um pouco mais baixa onde a altura é disputada (celular grande
/// retrato, tablet retrato com sheet).
pub const FILMSTRIP_COMPACT_HEIGHT_DP: f32 = 64.0;

/// Fração mínima da área da janela que a foto ocupa no estado padrão.
/// É o invariante de "foto dominante": o plano degrada o resto antes de
/// deixar a foto cair abaixo disso.
pub const MIN_PHOTO_AREA_FRACTION: f32 = 0.35;

/// Largura mínima de miniatura na grade da biblioteca (celular/janela).
/// As colunas da grade saem da largura útil dividida por isto.
pub const GRID_THUMB_MIN_WIDTH_DP: f32 = 92.0;

/// Miniatura mínima maior no tablet: grade com menos colunas e thumbs
/// maiores combinam com a distância de uso e com o dedo.
pub const GRID_THUMB_MIN_WIDTH_TABLET_DP: f32 = 128.0;

/// Mínimo de colunas da grade, mesmo na janela mais estreita.
pub const GRID_MIN_COLUMNS: u32 = 2;

/// Máximo de colunas da grade, mesmo no tablet mais largo: além disso a
/// miniatura vira selo e a grade perde a leitura.
pub const GRID_MAX_COLUMNS: u32 = 8;

// Frações de altura do bottom sheet por caso (peek / metade / expandido).
// O peek mostra o essencial (sliders principais) sem tapar a foto; o
// expandido nunca cobre a tela inteira, sempre sobra uma faixa da foto.

/// Sheet do celular pequeno retrato: peek mais baixo, foto manda.
pub const SMALL_PHONE_SHEET_PEEK_FRACTION: f32 = 0.15;
/// Sheet do celular pequeno retrato, estado intermediário.
pub const SMALL_PHONE_SHEET_HALF_FRACTION: f32 = 0.48;
/// Sheet do celular pequeno retrato, expandido.
pub const SMALL_PHONE_SHEET_EXPANDED_FRACTION: f32 = 0.86;

/// Sheet do celular grande retrato.
pub const LARGE_PHONE_SHEET_PEEK_FRACTION: f32 = 0.16;
/// Sheet do celular grande retrato, estado intermediário.
pub const LARGE_PHONE_SHEET_HALF_FRACTION: f32 = 0.46;
/// Sheet do celular grande retrato, expandido.
pub const LARGE_PHONE_SHEET_EXPANDED_FRACTION: f32 = 0.82;

/// Sheet da janela dividida em retrato: peek proporcionalmente maior,
/// porque a janela é baixa e o peek precisa caber um slider inteiro.
pub const SPLIT_SHEET_PEEK_FRACTION: f32 = 0.18;
/// Sheet da janela dividida em retrato, estado intermediário.
pub const SPLIT_SHEET_HALF_FRACTION: f32 = 0.52;
/// Sheet da janela dividida em retrato, expandido.
pub const SPLIT_SHEET_EXPANDED_FRACTION: f32 = 0.85;

/// Sheet largo do tablet retrato estreito (600–719dp, sem painel lateral).
pub const TABLET_SHEET_PEEK_FRACTION: f32 = 0.14;
/// Sheet largo do tablet retrato estreito, estado intermediário.
pub const TABLET_SHEET_HALF_FRACTION: f32 = 0.42;
/// Sheet largo do tablet retrato estreito, expandido.
pub const TABLET_SHEET_EXPANDED_FRACTION: f32 = 0.78;

// ---------------------------------------------------------------------------
// Tipos
// ---------------------------------------------------------------------------

/// Orientação da janela útil. Janela quadrada conta como retrato: o layout
/// de retrato (foto em cima, controles embaixo) funciona melhor no empate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    Portrait,
    Landscape,
}

/// Os 6 casos de forma que a shell precisa atender. A classificação é pelo
/// tamanho útil da janela, não pelo aparelho (ver [`classify`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormFactor {
    /// Celular pequeno em retrato (~320–360dp de largura).
    PhonePortraitSmall,
    /// Celular grande em retrato (~390–430dp de largura).
    PhonePortraitLarge,
    /// Celular em paisagem: largura de celular deitado, altura baixa.
    PhoneLandscape,
    /// Tablet em retrato (~600–900dp de largura, ou mais).
    TabletPortrait,
    /// Tablet em paisagem (largura ≥ 700dp com altura de tablet; o caso
    /// cheio, com rail + painel, é a partir de [`RAIL_MIN_WIDTH_DP`]).
    TabletLandscape,
    /// Janela dividida/redimensionada: estreita e alta, larga e baixa, ou
    /// tamanho intermediário que não é celular cheio nem tablet.
    SplitWindow,
}

/// Estado de abertura do bottom sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetState {
    /// Só a faixa essencial visível sobre a foto.
    Peek,
    /// Metade da tela: controles principais com respiro.
    Half,
    /// Quase tudo: listas longas de ajustes, ainda com faixa da foto.
    Expanded,
}

/// Onde os scopes (histograma/forma de onda) podem aparecer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopesPosition {
    /// Sem scopes neste caso (espaço vai para a foto).
    Hidden,
    /// Fixos no topo do painel lateral.
    SidePanelTop,
    /// No topo do bottom sheet, visíveis ao expandir.
    BottomSheetTop,
    /// Sobrepostos num canto da foto, ligáveis/desligáveis.
    OverlayPhotoCorner,
}

/// Respiros mínimos (dp) por lado. É mínimo adicional: a shell usa
/// `max(inset real do sistema, este mínimo)` em cada lado.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

/// Plano do bottom sheet: frações da altura da janela para cada estado.
/// Guardar fração (não dp) faz o sheet acompanhar rotação/redimensionamento
/// sem recalcular o plano inteiro.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BottomSheetPlan {
    /// Fração da altura no estado peek (estado padrão).
    pub peek_fraction: f32,
    /// Fração da altura no estado intermediário.
    pub half_fraction: f32,
    /// Fração da altura expandido. Sempre < 1: sobra faixa da foto.
    pub expanded_fraction: f32,
    /// Estado em que o sheet abre.
    pub initial_state: SheetState,
}

impl BottomSheetPlan {
    /// Altura em dp do sheet num estado, para uma altura de janela dada.
    pub fn height_dp(&self, state: SheetState, window_height_dp: f32) -> f32 {
        let fraction = match state {
            SheetState::Peek => self.peek_fraction,
            SheetState::Half => self.half_fraction,
            SheetState::Expanded => self.expanded_fraction,
        };
        fraction * window_height_dp
    }
}

/// O plano completo de layout para um tamanho útil de janela.
///
/// Todos os tamanhos em dp (= pt do egui após a escala). Campos de altura/
/// largura valem 0 quando o elemento está escondido, para a shell poder
/// somar sem checar visibilidade antes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutPlan {
    /// Caso de forma classificado a partir do tamanho útil.
    pub form_factor: FormFactor,
    /// Orientação da janela útil.
    pub orientation: Orientation,
    /// Largura útil usada no plano (já saneada), em dp.
    pub width_dp: f32,
    /// Altura útil usada no plano (já saneada), em dp.
    pub height_dp: f32,
    /// Margem de respiro ao redor da foto e do conteúdo, em dp.
    pub margin_dp: f32,
    /// Padding mínimo de safe-area por lado (ver [`Insets`]).
    pub safe_area_min_insets: Insets,
    /// Altura da barra superior fixa, em dp. 0 = barra sobreposta à foto
    /// (paisagem de celular: nada pode roubar altura).
    pub top_bar_height_dp: f32,
    /// Navegação inferior rotulada visível (retrato de celular/janela e
    /// tablet retrato com sheet).
    pub bottom_nav_visible: bool,
    /// Altura da navegação inferior, em dp (0 se escondida).
    pub bottom_nav_height_dp: f32,
    /// Bottom sheet, quando o caso usa sheet em vez de painel lateral.
    pub bottom_sheet: Option<BottomSheetPlan>,
    /// Largura do painel lateral, em dp, ou `None` sem painel lateral.
    pub side_panel_width_dp: Option<f32>,
    /// O painel lateral pode ser recolhido pelo usuário (foto tela cheia).
    pub side_panel_collapsible: bool,
    /// O painel já nasce recolhido (só em tamanho extremo, para a foto
    /// continuar dominante; o usuário pode abrir por cima).
    pub side_panel_initially_collapsed: bool,
    /// Rail lateral rotulado visível (tablet paisagem largo).
    pub rail_visible: bool,
    /// Largura do rail, em dp (0 se escondido).
    pub rail_width_dp: f32,
    /// Altura da filmstrip fixa, em dp (0 = sem filmstrip fixa; ela mora
    /// dentro do sheet/painel ou na biblioteca).
    pub filmstrip_height_dp: f32,
    /// Scopes permitidos neste caso (opcionais: o usuário liga/desliga).
    pub scopes_allowed: bool,
    /// Onde os scopes aparecem quando ligados.
    pub scopes_position: ScopesPosition,
    /// Scopes já ligados ao abrir (só onde sobra espaço de verdade).
    pub scopes_default_visible: bool,
    /// Alvo de toque mínimo de qualquer controle, em dp (≥ 48 sempre).
    pub min_touch_target_dp: f32,
    /// Sliders têm botões −/+ nas pontas (precisão com o dedo).
    pub slider_step_buttons: bool,
    /// Sliders têm modo fino (arrastar devagar / gesto de precisão).
    pub slider_fine_mode: bool,
    /// Segurar a foto mostra o antes; soltar volta ao depois.
    pub hold_to_compare_before_after: bool,
    /// Colunas da grade de miniaturas da biblioteca.
    pub grid_columns: u32,
    /// Largura da área da foto no estado padrão, em dp.
    pub photo_width_dp: f32,
    /// Altura da área da foto no estado padrão, em dp.
    pub photo_height_dp: f32,
    /// Fração da área da janela ocupada pela foto no estado padrão.
    /// Garantido ≥ [`MIN_PHOTO_AREA_FRACTION`] em tamanho realista.
    pub photo_area_fraction: f32,
}

impl LayoutPlan {
    /// Altura em dp do bottom sheet num estado (0 se não há sheet).
    pub fn sheet_height_dp(&self, state: SheetState) -> f32 {
        self.bottom_sheet
            .map(|sheet| sheet.height_dp(state, self.height_dp))
            .unwrap_or(0.0)
    }

    /// Largura que o painel lateral realmente ocupa no estado padrão:
    /// 0 se não há painel ou se ele nasce recolhido.
    pub fn side_panel_shown_width_dp(&self) -> f32 {
        if self.side_panel_initially_collapsed {
            0.0
        } else {
            self.side_panel_width_dp.unwrap_or(0.0)
        }
    }
}

// ---------------------------------------------------------------------------
// Classificação e plano
// ---------------------------------------------------------------------------

/// Saneia uma dimensão: valor não-finito ou ≤ 0 cai no padrão; o resto é
/// limitado a uma faixa sã para o plano nunca explodir com entrada absurda
/// (janela de 0dp durante uma rotação, por exemplo).
fn sanitize(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value.clamp(160.0, 10_000.0)
    } else {
        fallback
    }
}

/// Classifica o caso de forma pelo tamanho útil da janela (dp).
///
/// Não pergunta que aparelho é: uma metade de tablet em split screen cai em
/// [`FormFactor::SplitWindow`] ou no caso do tamanho que ela tem, e é isso
/// que mantém a shell certa em janela dividida, dobrável e multi-janela.
pub fn classify(width_dp: f32, height_dp: f32) -> FormFactor {
    let w = sanitize(width_dp, 360.0);
    let h = sanitize(height_dp, 640.0);

    if h >= w {
        // Retrato (quadrado conta como retrato).
        if w >= TABLET_MIN_WIDTH_DP {
            FormFactor::TabletPortrait
        } else if h < SHORT_PORTRAIT_MAX_HEIGHT_DP || w > LARGE_PHONE_MAX_WIDTH_DP {
            // Curto demais para celular cheio (metade de split) ou largo
            // demais para celular e estreito demais para tablet (metade de
            // tablet deitado, dobrável): janela intermediária.
            FormFactor::SplitWindow
        } else if w <= SMALL_PHONE_MAX_WIDTH_DP {
            FormFactor::PhonePortraitSmall
        } else {
            FormFactor::PhonePortraitLarge
        }
    } else {
        // Paisagem.
        if h >= LANDSCAPE_PHONE_MAX_HEIGHT_DP && w >= TABLET_LANDSCAPE_MIN_WIDTH_DP {
            FormFactor::TabletLandscape
        } else if w < TABLET_LANDSCAPE_MIN_WIDTH_DP {
            // Largo e baixo, mas curto demais para ser celular deitado em
            // tela cheia (ex.: 640×360): metade de split ou janela baixa.
            FormFactor::SplitWindow
        } else {
            // Largura de celular deitado com altura baixa (~360–430dp).
            FormFactor::PhoneLandscape
        }
    }
}

/// Área da foto a partir do que os outros elementos ocupam. A foto fica com
/// tudo que sobra: largura menos o cromo horizontal (rail + painel mostrado)
/// e margens dos dois lados; altura menos o cromo vertical (barra superior
/// + navegação + filmstrip + peek do sheet) e uma margem de respiro.
fn photo_dims(
    width_dp: f32,
    height_dp: f32,
    margin_dp: f32,
    horizontal_chrome_dp: f32,
    vertical_chrome_dp: f32,
) -> (f32, f32) {
    let photo_w = (width_dp - horizontal_chrome_dp - 2.0 * margin_dp).max(0.0);
    let photo_h = (height_dp - vertical_chrome_dp - margin_dp).max(0.0);
    (photo_w, photo_h)
}

/// Colunas da grade: largura útil (sem o rail) dividida pela miniatura
/// mínima do caso, limitada à faixa sã.
fn grid_columns(width_dp: f32, rail_width_dp: f32, margin_dp: f32, form_factor: FormFactor) -> u32 {
    let thumb_min = match form_factor {
        FormFactor::TabletPortrait | FormFactor::TabletLandscape => {
            GRID_THUMB_MIN_WIDTH_TABLET_DP
        }
        _ => GRID_THUMB_MIN_WIDTH_DP,
    };
    let inner = (width_dp - rail_width_dp - 2.0 * margin_dp).max(0.0);
    let columns = (inner / thumb_min).floor() as i32;
    columns.clamp(GRID_MIN_COLUMNS as i32, GRID_MAX_COLUMNS as i32) as u32
}

/// Monta o plano de layout para o tamanho útil da janela, em dp
/// (= pt do egui após a escala; ver doc do módulo).
///
/// Função total: entrada inválida (0, negativa, NaN, infinita) cai num
/// padrão de celular e nunca entra em pânico — a shell pode chamar a cada
/// frame, inclusive no meio de uma rotação.
pub fn plan(width_dp: f32, height_dp: f32) -> LayoutPlan {
    let w = sanitize(width_dp, 360.0);
    let h = sanitize(height_dp, 640.0);
    let orientation = if h >= w {
        Orientation::Portrait
    } else {
        Orientation::Landscape
    };
    let form_factor = classify(w, h);

    // Padrões: tudo escondido; cada caso liga o que usa.
    let mut margin_dp: f32;
    let mut top_bar_height_dp = 0.0;
    let mut bottom_nav_visible = false;
    let mut bottom_nav_height_dp = 0.0;
    let mut bottom_sheet: Option<BottomSheetPlan> = None;
    let mut side_panel_width_dp: Option<f32> = None;
    let mut side_panel_collapsible = false;
    let mut rail_visible = false;
    let mut rail_width_dp = 0.0;
    let mut filmstrip_height_dp = 0.0;
    let mut scopes_allowed = false;
    let mut scopes_position = ScopesPosition::Hidden;
    let mut scopes_default_visible = false;

    match form_factor {
        FormFactor::PhonePortraitSmall => {
            // Foto dominante + navegação inferior rotulada + bottom sheet.
            // Sem filmstrip fixa: a altura vai para a foto; as miniaturas
            // moram na biblioteca/sheet. Sem scopes: espaço é da foto.
            margin_dp = 12.0;
            top_bar_height_dp = 48.0;
            bottom_nav_visible = true;
            bottom_nav_height_dp = BOTTOM_NAV_HEIGHT_DP;
            bottom_sheet = Some(BottomSheetPlan {
                peek_fraction: SMALL_PHONE_SHEET_PEEK_FRACTION,
                half_fraction: SMALL_PHONE_SHEET_HALF_FRACTION,
                expanded_fraction: SMALL_PHONE_SHEET_EXPANDED_FRACTION,
                initial_state: SheetState::Peek,
            });
        }
        FormFactor::PhonePortraitLarge => {
            // Mesmo desenho do pequeno, com respiro para filmstrip fixa
            // compacta: a altura extra do aparelho grande paga por ela.
            margin_dp = 16.0;
            top_bar_height_dp = 52.0;
            bottom_nav_visible = true;
            bottom_nav_height_dp = BOTTOM_NAV_HEIGHT_DP;
            bottom_sheet = Some(BottomSheetPlan {
                peek_fraction: LARGE_PHONE_SHEET_PEEK_FRACTION,
                half_fraction: LARGE_PHONE_SHEET_HALF_FRACTION,
                expanded_fraction: LARGE_PHONE_SHEET_EXPANDED_FRACTION,
                initial_state: SheetState::Peek,
            });
            filmstrip_height_dp = FILMSTRIP_COMPACT_HEIGHT_DP;
        }
        FormFactor::PhoneLandscape => {
            // Foto + painel lateral estreito recolhível. Nada rouba altura:
            // sem navegação inferior, sem bottom sheet, barra superior
            // sobreposta (altura 0 no plano). Scopes opcionais sobrepostos
            // num canto da foto, desligados por padrão.
            margin_dp = 12.0;
            side_panel_width_dp = Some(PHONE_LANDSCAPE_PANEL_WIDTH_DP);
            side_panel_collapsible = true;
            scopes_allowed = true;
            scopes_position = ScopesPosition::OverlayPhotoCorner;
        }
        FormFactor::TabletPortrait => {
            margin_dp = 20.0;
            top_bar_height_dp = 56.0;
            if w >= TABLET_PORTRAIT_PANEL_MIN_WIDTH_DP {
                // Largo o bastante: painel lateral fixo (recolhível) e
                // scopes no topo dele. Rail só no tablet bem largo, para
                // não espremer a foto entre rail e painel.
                side_panel_width_dp = Some(TABLET_PORTRAIT_PANEL_WIDTH_DP);
                side_panel_collapsible = true;
                if w >= RAIL_MIN_WIDTH_DP {
                    rail_visible = true;
                    rail_width_dp = RAIL_WIDTH_DP;
                }
                filmstrip_height_dp = FILMSTRIP_HEIGHT_DP;
                scopes_allowed = true;
                scopes_position = ScopesPosition::SidePanelTop;
            } else {
                // Tablet retrato estreito (600–719dp): bottom sheet largo +
                // navegação inferior, como um celular grande com respiro.
                bottom_nav_visible = true;
                bottom_nav_height_dp = BOTTOM_NAV_HEIGHT_DP;
                bottom_sheet = Some(BottomSheetPlan {
                    peek_fraction: TABLET_SHEET_PEEK_FRACTION,
                    half_fraction: TABLET_SHEET_HALF_FRACTION,
                    expanded_fraction: TABLET_SHEET_EXPANDED_FRACTION,
                    initial_state: SheetState::Peek,
                });
                filmstrip_height_dp = FILMSTRIP_COMPACT_HEIGHT_DP;
                scopes_allowed = true;
                scopes_position = ScopesPosition::BottomSheetTop;
            }
        }
        FormFactor::TabletLandscape => {
            // Foto + rail rotulado + painel, scopes opcionais no topo do
            // painel. Se a largura não paga o rail (tablet pequeno ou
            // janela redimensionada), o rail some e o painel fica:
            // degradação graciosa sem esmagar a foto.
            margin_dp = 20.0;
            top_bar_height_dp = 56.0;
            side_panel_width_dp = Some(TABLET_PANEL_WIDTH_DP);
            side_panel_collapsible = true;
            if w >= RAIL_MIN_WIDTH_DP {
                rail_visible = true;
                rail_width_dp = RAIL_WIDTH_DP;
            }
            // Filmstrip fixa só com altura de sobra; em janela baixa ela
            // mora no painel.
            if h >= 640.0 {
                filmstrip_height_dp = FILMSTRIP_HEIGHT_DP;
            }
            scopes_allowed = true;
            scopes_position = ScopesPosition::SidePanelTop;
            // Scopes já ligados só onde sobra espaço de verdade (com rail);
            // no caso degradado nascem desligados, mas disponíveis.
            scopes_default_visible = rail_visible;
        }
        FormFactor::SplitWindow => match orientation {
            Orientation::Portrait => {
                // Janela estreita/baixa em retrato: mesmo desenho do
                // celular retrato, compacto. Sem filmstrip fixa e, se a
                // janela for muito baixa, barra superior sobreposta.
                margin_dp = 12.0;
                top_bar_height_dp = if h >= 360.0 { 44.0 } else { 0.0 };
                bottom_nav_visible = true;
                bottom_nav_height_dp = BOTTOM_NAV_COMPACT_HEIGHT_DP;
                bottom_sheet = Some(BottomSheetPlan {
                    peek_fraction: SPLIT_SHEET_PEEK_FRACTION,
                    half_fraction: SPLIT_SHEET_HALF_FRACTION,
                    expanded_fraction: SPLIT_SHEET_EXPANDED_FRACTION,
                    initial_state: SheetState::Peek,
                });
            }
            Orientation::Landscape => {
                // Janela larga e baixa: mesmo desenho do celular deitado,
                // painel um pouco mais estreito. Barra superior fixa só se
                // a altura pagar por ela.
                margin_dp = 12.0;
                top_bar_height_dp = if h >= 480.0 { 48.0 } else { 0.0 };
                side_panel_width_dp = Some(SPLIT_PANEL_WIDTH_DP);
                side_panel_collapsible = true;
                if w >= TABLET_MIN_WIDTH_DP {
                    scopes_allowed = true;
                    scopes_position = ScopesPosition::OverlayPhotoCorner;
                }
            }
        },
    }

    // Teto do painel como fração da largura: em janela estreita o painel
    // encolhe em vez de esmagar a foto.
    if let Some(panel) = side_panel_width_dp {
        side_panel_width_dp = Some(panel.min(w * PANEL_MAX_WIDTH_FRACTION));
    }

    // Respiro mínimo de safe-area. Em paisagem o recorte da câmera costuma
    // ficar num dos lados, por isso laterais maiores; em retrato quem pede
    // respiro é a barra de gestos embaixo. Tablet tem margem de sobra.
    let safe_area_min_insets = match form_factor {
        FormFactor::TabletPortrait | FormFactor::TabletLandscape => Insets {
            top: 16.0,
            bottom: 16.0,
            left: 16.0,
            right: 16.0,
        },
        _ => match orientation {
            Orientation::Portrait => Insets {
                top: 8.0,
                bottom: 12.0,
                left: 12.0,
                right: 12.0,
            },
            Orientation::Landscape => Insets {
                top: 8.0,
                bottom: 8.0,
                left: 16.0,
                right: 16.0,
            },
        },
    };

    // --- Foto dominante: degradação em tamanho extremo ---------------------
    // Nos 6 casos realistas nada disto dispara. Se um tamanho absurdo
    // ameaçar a fração mínima da foto, degrada nesta ordem: peek do sheet,
    // filmstrip, barra superior, painel recolhido, rail escondido. A
    // navegação inferior rotulada nunca é sacrificada.
    let mut side_panel_initially_collapsed = false;
    let mut sheet_peek_height_dp = bottom_sheet
        .map(|sheet| sheet.peek_fraction * h)
        .unwrap_or(0.0);

    let panel_shown = |collapsed: bool| {
        if collapsed {
            0.0
        } else {
            side_panel_width_dp.unwrap_or(0.0)
        }
    };
    let fraction = |photo_w: f32, photo_h: f32| (photo_w * photo_h) / (w * h);

    let (mut photo_width_dp, mut photo_height_dp) = photo_dims(
        w,
        h,
        margin_dp,
        rail_width_dp + panel_shown(side_panel_initially_collapsed),
        top_bar_height_dp
            + bottom_nav_height_dp
            + filmstrip_height_dp
            + sheet_peek_height_dp,
    );

    if fraction(photo_width_dp, photo_height_dp) < MIN_PHOTO_AREA_FRACTION
        && sheet_peek_height_dp > 0.0
    {
        sheet_peek_height_dp = 0.0;
        let dims = photo_dims(
            w,
            h,
            margin_dp,
            rail_width_dp + panel_shown(side_panel_initially_collapsed),
            top_bar_height_dp
                + bottom_nav_height_dp
                + filmstrip_height_dp
                + sheet_peek_height_dp,
        );
        photo_width_dp = dims.0;
        photo_height_dp = dims.1;
    }
    if fraction(photo_width_dp, photo_height_dp) < MIN_PHOTO_AREA_FRACTION
        && filmstrip_height_dp > 0.0
    {
        filmstrip_height_dp = 0.0;
        let dims = photo_dims(
            w,
            h,
            margin_dp,
            rail_width_dp + panel_shown(side_panel_initially_collapsed),
            top_bar_height_dp
                + bottom_nav_height_dp
                + filmstrip_height_dp
                + sheet_peek_height_dp,
        );
        photo_width_dp = dims.0;
        photo_height_dp = dims.1;
    }
    if fraction(photo_width_dp, photo_height_dp) < MIN_PHOTO_AREA_FRACTION
        && top_bar_height_dp > 0.0
    {
        top_bar_height_dp = 0.0;
        let dims = photo_dims(
            w,
            h,
            margin_dp,
            rail_width_dp + panel_shown(side_panel_initially_collapsed),
            top_bar_height_dp
                + bottom_nav_height_dp
                + filmstrip_height_dp
                + sheet_peek_height_dp,
        );
        photo_width_dp = dims.0;
        photo_height_dp = dims.1;
    }
    if fraction(photo_width_dp, photo_height_dp) < MIN_PHOTO_AREA_FRACTION
        && side_panel_width_dp.is_some()
        && !side_panel_initially_collapsed
    {
        side_panel_initially_collapsed = true;
        let dims = photo_dims(
            w,
            h,
            margin_dp,
            rail_width_dp + panel_shown(side_panel_initially_collapsed),
            top_bar_height_dp
                + bottom_nav_height_dp
                + filmstrip_height_dp
                + sheet_peek_height_dp,
        );
        photo_width_dp = dims.0;
        photo_height_dp = dims.1;
    }
    if fraction(photo_width_dp, photo_height_dp) < MIN_PHOTO_AREA_FRACTION && rail_visible {
        rail_visible = false;
        rail_width_dp = 0.0;
        scopes_default_visible = false;
        let dims = photo_dims(
            w,
            h,
            margin_dp,
            rail_width_dp + panel_shown(side_panel_initially_collapsed),
            top_bar_height_dp
                + bottom_nav_height_dp
                + filmstrip_height_dp
                + sheet_peek_height_dp,
        );
        photo_width_dp = dims.0;
        photo_height_dp = dims.1;
    }

    // Se a degradação encolheu o peek, a fração guardada acompanha, para o
    // plano continuar consistente (peek ≤ metade ≤ expandido).
    if let Some(sheet) = &mut bottom_sheet {
        sheet.peek_fraction = sheet_peek_height_dp / h;
        if sheet.half_fraction < sheet.peek_fraction {
            sheet.half_fraction = sheet.peek_fraction;
        }
    }

    LayoutPlan {
        form_factor,
        orientation,
        width_dp: w,
        height_dp: h,
        margin_dp,
        safe_area_min_insets,
        top_bar_height_dp,
        bottom_nav_visible,
        bottom_nav_height_dp,
        bottom_sheet,
        side_panel_width_dp,
        side_panel_collapsible,
        side_panel_initially_collapsed,
        rail_visible,
        rail_width_dp,
        filmstrip_height_dp,
        scopes_allowed,
        scopes_position,
        scopes_default_visible,
        // Toque, sliders e antes/depois não degradam nunca: são o mínimo
        // para editar com o dedo em qualquer tamanho de janela.
        min_touch_target_dp: MIN_TOUCH_TARGET_DP,
        slider_step_buttons: true,
        slider_fine_mode: true,
        hold_to_compare_before_after: true,
        grid_columns: grid_columns(w, rail_width_dp, margin_dp, form_factor),
        photo_width_dp,
        photo_height_dp,
        photo_area_fraction: fraction(photo_width_dp, photo_height_dp),
    }
}

// ---------------------------------------------------------------------------
// Testes
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Invariantes que valem para qualquer tamanho de janela.
    fn assert_invariants(p: &LayoutPlan) {
        // Alvo de toque nunca abaixo de 48dp.
        assert!(p.min_touch_target_dp >= 48.0, "toque pequeno: {p:?}");
        // Foto dominante no estado padrão.
        assert!(
            p.photo_area_fraction >= MIN_PHOTO_AREA_FRACTION - 0.001,
            "foto não dominante: {p:?}"
        );
        assert!(p.photo_width_dp > 0.0 && p.photo_height_dp > 0.0, "{p:?}");
        // Rail + painel mostrado nunca passam da largura.
        let panel_shown = p.side_panel_shown_width_dp();
        assert!(p.rail_width_dp + panel_shown <= p.width_dp + 0.01, "{p:?}");
        // Larguras somam no máximo a largura da janela.
        assert!(
            p.photo_width_dp + p.rail_width_dp + panel_shown + 2.0 * p.margin_dp
                <= p.width_dp + 0.01,
            "larguras estouram: {p:?}"
        );
        // Alturas somam no máximo a altura da janela.
        let sheet_peek = p.sheet_height_dp(SheetState::Peek);
        assert!(
            p.top_bar_height_dp
                + p.bottom_nav_height_dp
                + p.filmstrip_height_dp
                + sheet_peek
                + p.margin_dp
                + p.photo_height_dp
                <= p.height_dp + 0.01,
            "alturas estouram: {p:?}"
        );
        // Grade dentro da faixa sã.
        assert!(
            (GRID_MIN_COLUMNS..=GRID_MAX_COLUMNS).contains(&p.grid_columns),
            "{p:?}"
        );
        // Sliders com −/+ e modo fino, antes/depois por segurar: sempre.
        assert!(p.slider_step_buttons && p.slider_fine_mode, "{p:?}");
        assert!(p.hold_to_compare_before_after, "{p:?}");
        // Elemento escondido tem tamanho 0, para a shell somar sem checar.
        if !p.bottom_nav_visible {
            assert_eq!(p.bottom_nav_height_dp, 0.0, "{p:?}");
        }
        if !p.rail_visible {
            assert_eq!(p.rail_width_dp, 0.0, "{p:?}");
        }
        if !p.scopes_allowed {
            assert_eq!(p.scopes_position, ScopesPosition::Hidden, "{p:?}");
            assert!(!p.scopes_default_visible, "{p:?}");
        }
        // Estados do sheet ordenados e expandido nunca cobre tudo.
        if let Some(sheet) = p.bottom_sheet {
            assert!(sheet.peek_fraction <= sheet.half_fraction, "{p:?}");
            assert!(sheet.half_fraction <= sheet.expanded_fraction, "{p:?}");
            assert!(sheet.expanded_fraction <= 0.90, "{p:?}");
        }
        // Painel nunca passa do teto de fração da largura.
        if let Some(panel) = p.side_panel_width_dp {
            assert!(panel <= p.width_dp * PANEL_MAX_WIDTH_FRACTION + 0.01, "{p:?}");
        }
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.01,
            "esperado {expected}, veio {actual}"
        );
    }

    // --- Os 6 casos com dimensões realistas -------------------------------

    #[test]
    fn celular_pequeno_retrato_320x640() {
        let p = plan(320.0, 640.0);
        assert_eq!(p.form_factor, FormFactor::PhonePortraitSmall);
        assert_eq!(p.orientation, Orientation::Portrait);
        assert!(p.bottom_nav_visible);
        assert_close(p.bottom_nav_height_dp, BOTTOM_NAV_HEIGHT_DP);
        assert!(p.bottom_sheet.is_some());
        assert_eq!(p.side_panel_width_dp, None);
        assert!(!p.rail_visible);
        // Sem filmstrip fixa e sem scopes: altura é da foto.
        assert_close(p.filmstrip_height_dp, 0.0);
        assert!(!p.scopes_allowed);
        assert_eq!(p.grid_columns, 3);
        assert!(p.photo_area_fraction >= 0.45, "{p:?}");
        assert_invariants(&p);
    }

    #[test]
    fn celular_grande_retrato_412x915() {
        let p = plan(412.0, 915.0);
        assert_eq!(p.form_factor, FormFactor::PhonePortraitLarge);
        assert_eq!(p.orientation, Orientation::Portrait);
        assert!(p.bottom_nav_visible);
        assert!(p.bottom_sheet.is_some());
        assert_eq!(p.side_panel_width_dp, None);
        assert!(!p.rail_visible);
        assert_close(p.filmstrip_height_dp, FILMSTRIP_COMPACT_HEIGHT_DP);
        assert_eq!(p.grid_columns, 4);
        assert!(p.photo_area_fraction >= 0.45, "{p:?}");
        assert_invariants(&p);
    }

    #[test]
    fn celular_paisagem_915x412() {
        let p = plan(915.0, 412.0);
        assert_eq!(p.form_factor, FormFactor::PhoneLandscape);
        assert_eq!(p.orientation, Orientation::Landscape);
        // Painel lateral estreito e recolhível, sem roubar altura:
        // nada de navegação inferior, bottom sheet ou barra fixa.
        assert_eq!(p.side_panel_width_dp, Some(PHONE_LANDSCAPE_PANEL_WIDTH_DP));
        assert!(p.side_panel_collapsible);
        assert!(!p.side_panel_initially_collapsed);
        assert!(p.bottom_sheet.is_none());
        assert!(!p.bottom_nav_visible);
        assert_close(p.top_bar_height_dp, 0.0);
        assert_close(p.filmstrip_height_dp, 0.0);
        assert!(!p.rail_visible);
        // Scopes opcionais sobrepostos, desligados por padrão.
        assert!(p.scopes_allowed);
        assert_eq!(p.scopes_position, ScopesPosition::OverlayPhotoCorner);
        assert!(!p.scopes_default_visible);
        assert!(p.photo_area_fraction >= 0.45, "{p:?}");
        assert_invariants(&p);
    }

    #[test]
    fn tablet_retrato_800x1280() {
        let p = plan(800.0, 1280.0);
        assert_eq!(p.form_factor, FormFactor::TabletPortrait);
        assert_eq!(p.orientation, Orientation::Portrait);
        // Painel lateral fixo recolhível, sem sheet e sem navegação
        // inferior; rail ainda não (800dp não paga rail + painel).
        assert_eq!(p.side_panel_width_dp, Some(TABLET_PORTRAIT_PANEL_WIDTH_DP));
        assert!(p.side_panel_collapsible);
        assert!(p.bottom_sheet.is_none());
        assert!(!p.bottom_nav_visible);
        assert!(!p.rail_visible);
        assert_close(p.filmstrip_height_dp, FILMSTRIP_HEIGHT_DP);
        assert!(p.scopes_allowed);
        assert_eq!(p.scopes_position, ScopesPosition::SidePanelTop);
        assert_eq!(p.grid_columns, 5);
        assert!(p.photo_area_fraction >= 0.45, "{p:?}");
        assert_invariants(&p);
    }

    #[test]
    fn tablet_paisagem_1280x800() {
        let p = plan(1280.0, 800.0);
        assert_eq!(p.form_factor, FormFactor::TabletLandscape);
        assert_eq!(p.orientation, Orientation::Landscape);
        // Rail rotulado + painel, scopes opcionais já ligados.
        assert!(p.rail_visible);
        assert_close(p.rail_width_dp, RAIL_WIDTH_DP);
        assert_eq!(p.side_panel_width_dp, Some(TABLET_PANEL_WIDTH_DP));
        assert!(p.side_panel_collapsible);
        assert!(p.bottom_sheet.is_none());
        assert!(!p.bottom_nav_visible);
        assert_close(p.filmstrip_height_dp, FILMSTRIP_HEIGHT_DP);
        assert!(p.scopes_allowed);
        assert_eq!(p.scopes_position, ScopesPosition::SidePanelTop);
        assert!(p.scopes_default_visible);
        assert!(p.photo_area_fraction >= 0.45, "{p:?}");
        assert_invariants(&p);
    }

    #[test]
    fn janela_dividida_retrato_412x450() {
        let p = plan(412.0, 450.0);
        assert_eq!(p.form_factor, FormFactor::SplitWindow);
        assert_eq!(p.orientation, Orientation::Portrait);
        // Desenho de celular retrato, compacto.
        assert!(p.bottom_nav_visible);
        assert_close(p.bottom_nav_height_dp, BOTTOM_NAV_COMPACT_HEIGHT_DP);
        assert!(p.bottom_sheet.is_some());
        assert_eq!(p.side_panel_width_dp, None);
        assert!(!p.rail_visible);
        assert_close(p.filmstrip_height_dp, 0.0);
        assert!(p.photo_area_fraction >= 0.45, "{p:?}");
        assert_invariants(&p);
    }

    #[test]
    fn janela_dividida_paisagem_640x360() {
        let p = plan(640.0, 360.0);
        assert_eq!(p.form_factor, FormFactor::SplitWindow);
        assert_eq!(p.orientation, Orientation::Landscape);
        // Desenho de celular deitado: painel estreito, sem sheet/nav.
        assert_eq!(p.side_panel_width_dp, Some(SPLIT_PANEL_WIDTH_DP));
        assert!(p.side_panel_collapsible);
        assert!(p.bottom_sheet.is_none());
        assert!(!p.bottom_nav_visible);
        assert_close(p.top_bar_height_dp, 0.0);
        assert!(p.photo_area_fraction >= 0.45, "{p:?}");
        assert_invariants(&p);
    }

    // --- Degradações graciosas ---------------------------------------------

    #[test]
    fn tablet_retrato_estreito_usa_sheet_largo() {
        // 640dp de largura: painel lateral esmagaria a foto, então sheet.
        let p = plan(640.0, 1024.0);
        assert_eq!(p.form_factor, FormFactor::TabletPortrait);
        assert_eq!(p.side_panel_width_dp, None);
        assert!(p.bottom_sheet.is_some());
        assert!(p.bottom_nav_visible);
        assert!(p.scopes_allowed);
        assert_eq!(p.scopes_position, ScopesPosition::BottomSheetTop);
        assert_invariants(&p);
    }

    #[test]
    fn tablet_paisagem_estreito_perde_o_rail() {
        // 800×600: sem largura para rail + painel; fica só o painel e os
        // scopes nascem desligados (mas disponíveis).
        let p = plan(800.0, 600.0);
        assert_eq!(p.form_factor, FormFactor::TabletLandscape);
        assert!(!p.rail_visible);
        assert_close(p.rail_width_dp, 0.0);
        assert!(p.side_panel_width_dp.is_some());
        assert!(p.scopes_allowed);
        assert!(!p.scopes_default_visible);
        assert_invariants(&p);
    }

    // --- Rotação ------------------------------------------------------------

    #[test]
    fn rotacao_muda_o_caso_sem_perder_invariantes() {
        // Celular grande: retrato com sheet vira paisagem com painel.
        let retrato = plan(412.0, 915.0);
        let paisagem = plan(915.0, 412.0);
        assert_eq!(retrato.orientation, Orientation::Portrait);
        assert_eq!(paisagem.orientation, Orientation::Landscape);
        assert_eq!(retrato.form_factor, FormFactor::PhonePortraitLarge);
        assert_eq!(paisagem.form_factor, FormFactor::PhoneLandscape);
        assert!(retrato.bottom_sheet.is_some() && paisagem.bottom_sheet.is_none());
        assert!(retrato.side_panel_width_dp.is_none());
        assert!(paisagem.side_panel_width_dp.is_some());
        assert_invariants(&retrato);
        assert_invariants(&paisagem);

        // Tablet: retrato com painel vira paisagem com rail + painel.
        let retrato = plan(800.0, 1280.0);
        let paisagem = plan(1280.0, 800.0);
        assert_eq!(retrato.form_factor, FormFactor::TabletPortrait);
        assert_eq!(paisagem.form_factor, FormFactor::TabletLandscape);
        assert!(!retrato.rail_visible && paisagem.rail_visible);
        assert_invariants(&retrato);
        assert_invariants(&paisagem);

        // Celular pequeno deitado vira janela larga e baixa (split):
        // 640dp de largura não é celular deitado em tela cheia.
        let retrato = plan(320.0, 640.0);
        let paisagem = plan(640.0, 320.0);
        assert_eq!(retrato.form_factor, FormFactor::PhonePortraitSmall);
        assert_eq!(paisagem.form_factor, FormFactor::SplitWindow);
        assert_eq!(paisagem.orientation, Orientation::Landscape);
        assert_invariants(&retrato);
        assert_invariants(&paisagem);
    }

    // --- Varredura de tamanhos ----------------------------------------------

    #[test]
    fn varredura_de_tamanhos_mantem_invariantes() {
        // De janela bem pequena a tablet grande, nos dois eixos: foto
        // dominante, toque ≥ 48, painéis dentro da largura, alturas
        // somando no máximo a altura (tudo dentro de assert_invariants).
        for w in (260..=1600).step_by(40) {
            for h in (260..=1600).step_by(40) {
                let p = plan(w as f32, h as f32);
                assert_invariants(&p);
                // Orientação sempre coerente com as dimensões.
                let esperado = if h >= w {
                    Orientation::Portrait
                } else {
                    Orientation::Landscape
                };
                assert_eq!(p.orientation, esperado, "{w}x{h}: {p:?}");
            }
        }
    }

    // --- Fronteiras exatas dos breakpoints ----------------------------------

    #[test]
    fn fronteiras_de_largura_retrato() {
        // Pequeno × grande em 380dp.
        assert_eq!(classify(380.0, 800.0), FormFactor::PhonePortraitSmall);
        assert_eq!(classify(381.0, 800.0), FormFactor::PhonePortraitLarge);
        // Celular cheio × janela intermediária em 480dp.
        assert_eq!(classify(480.0, 800.0), FormFactor::PhonePortraitLarge);
        assert_eq!(classify(481.0, 800.0), FormFactor::SplitWindow);
        // Janela intermediária × tablet em 600dp.
        assert_eq!(classify(599.0, 900.0), FormFactor::SplitWindow);
        assert_eq!(classify(600.0, 900.0), FormFactor::TabletPortrait);
    }

    #[test]
    fn fronteiras_de_altura_e_paisagem() {
        // Retrato curto (split) × celular cheio em 560dp de altura.
        assert_eq!(classify(412.0, 559.0), FormFactor::SplitWindow);
        assert_eq!(classify(412.0, 560.0), FormFactor::PhonePortraitLarge);
        // Janela larga e baixa × celular deitado em 700dp de largura.
        assert_eq!(classify(699.0, 400.0), FormFactor::SplitWindow);
        assert_eq!(classify(700.0, 400.0), FormFactor::PhoneLandscape);
        // Celular deitado × tablet paisagem em 500dp de altura.
        assert_eq!(classify(900.0, 499.0), FormFactor::PhoneLandscape);
        assert_eq!(classify(900.0, 500.0), FormFactor::TabletLandscape);
        // Quadrado conta como retrato.
        assert_eq!(plan(600.0, 600.0).orientation, Orientation::Portrait);
        assert_eq!(classify(600.0, 600.0), FormFactor::TabletPortrait);
    }

    #[test]
    fn fronteiras_de_painel_e_rail() {
        // Tablet retrato: sheet largo até 719dp, painel a partir de 720dp.
        assert!(plan(719.0, 1100.0).bottom_sheet.is_some());
        assert_eq!(plan(719.0, 1100.0).side_panel_width_dp, None);
        assert!(plan(720.0, 1100.0).bottom_sheet.is_none());
        assert!(plan(720.0, 1100.0).side_panel_width_dp.is_some());
        // Tablet paisagem: rail só a partir de 1024dp de largura.
        assert!(!plan(1023.0, 768.0).rail_visible);
        assert!(plan(1024.0, 768.0).rail_visible);
    }

    // --- Sheet, entradas inválidas e extremos --------------------------------

    #[test]
    fn alturas_do_sheet_por_estado() {
        let p = plan(412.0, 915.0);
        let sheet = p.bottom_sheet.expect("celular retrato tem sheet");
        assert_eq!(sheet.initial_state, SheetState::Peek);
        assert_close(
            p.sheet_height_dp(SheetState::Peek),
            LARGE_PHONE_SHEET_PEEK_FRACTION * 915.0,
        );
        assert_close(
            p.sheet_height_dp(SheetState::Half),
            LARGE_PHONE_SHEET_HALF_FRACTION * 915.0,
        );
        assert!(
            p.sheet_height_dp(SheetState::Peek) < p.sheet_height_dp(SheetState::Half)
        );
        assert!(
            p.sheet_height_dp(SheetState::Half) < p.sheet_height_dp(SheetState::Expanded)
        );
        // Sem sheet, altura é 0 em qualquer estado.
        let sem_sheet = plan(915.0, 412.0);
        assert_close(sem_sheet.sheet_height_dp(SheetState::Expanded), 0.0);
    }

    #[test]
    fn entradas_invalidas_nao_quebram() {
        // Zero, negativo, NaN e infinito caem no padrão de celular e o
        // plano continua válido (a shell chama isto até no meio da rotação).
        for (w, h) in [
            (0.0, 0.0),
            (-10.0, -10.0),
            (f32::NAN, f32::NAN),
            (f32::INFINITY, f32::INFINITY),
            (0.0, 915.0),
            (412.0, 0.0),
        ] {
            let p = plan(w, h);
            assert!(p.width_dp > 0.0 && p.height_dp > 0.0, "{w}x{h}: {p:?}");
            assert_invariants(&p);
        }
        let padrao = plan(0.0, 0.0);
        assert_close(padrao.width_dp, 360.0);
        assert_close(padrao.height_dp, 640.0);
        assert_eq!(padrao.form_factor, FormFactor::PhonePortraitSmall);
    }

    #[test]
    fn tamanhos_extremos_degradam_sem_quebrar() {
        // Janela minúscula, janela gigante e faixas absurdas: o plano
        // degrada (sheet/filmstrip/barra/painel/rail) e mantém invariantes.
        for (w, h) in [
            (100.0, 100.0),
            (160.0, 160.0),
            (200.0, 900.0),
            (900.0, 200.0),
            (2560.0, 1600.0),
            (1600.0, 2560.0),
        ] {
            let p = plan(w, h);
            assert_invariants(&p);
        }
    }
}
