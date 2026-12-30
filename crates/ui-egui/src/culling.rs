//! Escolher fotos deslizando (culling swipe do Lightforge).
//!
//! A foto continua sendo a do editor original (`ViewMode::Detail`, engine
//! real embaixo); esta camada só adiciona o gesto e a barra grande:
//! deslizar para a direita escolhe (`Flag::Pick`), para a esquerda rejeita
//! (`Flag::Reject`), e a seleção avança para a próxima da grade — tudo pelo
//! comando original `photo.flag {advance: true}`, então grade, filtros
//! (Escolhidas/Rejeitadas) e desfazer do app enxergam a mesma marca.
//! Botões grandes (≥56dp) fazem o mesmo sem gesto, e **Desfazer** volta a
//! foto anterior com a marca que ela tinha, mesmo que o gesto tenha sido
//! repetido numa foto já marcada. Nada aqui depende de hover, clique
//! direito ou atalho; no desktop largo a camada nem aparece (os botões de
//! marca originais já estão lá).

use lightcraft_catalog::{Flag, PhotoId};

use crate::state::ViewMode;
use crate::theme::Tokens;
use crate::LightcraftApp;

/// Distância mínima do deslize para valer como escolha/rejeição (dp).
const LIMIAR_ARRASTO: f32 = 72.0;
/// A partir daqui o carimbo ESCOLHIDA/REJEITADA já aparece (dp).
const LIMIAR_CARIMBO: f32 = 24.0;

#[derive(Clone, Default)]
struct Estado {
    ativo: bool,
    /// (foto, marca anterior) de cada gesto/botão, para o Desfazer voltar
    /// exatamente à foto e à marca de antes.
    historico: Vec<(u64, Flag)>,
    /// Deslocamento horizontal do deslize em andamento (dp, + = direita).
    arrasto: f32,
    /// Onde o dedo pousou (para medir o deslize inteiro, não o frame).
    inicio: Option<egui::Pos2>,
    /// Painéis como estavam antes de entrar (direito, predefinições,
    /// biblioteca): no modo de escolher a folha recolhe para a foto
    /// crescer, e volta ao fechar.
    painel_salvo: Option<(crate::state::RightPanel, bool, bool)>,
}

fn estado_id() -> egui::Id {
    egui::Id::unique("lightforge-culling")
}

fn ler_estado(ctx: &egui::Context) -> Estado {
    ctx.data(|d| d.get_temp::<Estado>(estado_id())).unwrap_or_default()
}

fn gravar_estado(ctx: &egui::Context, estado: Estado) {
    ctx.data_mut(|d| d.insert_temp(estado_id(), estado));
}

/// Liga/desliga o modo de escolher fotos (prints e testes; na tela quem
/// liga é o botão "Escolher fotos").
pub fn set_active(ctx: &egui::Context, ativo: bool) {
    let mut estado = ler_estado(ctx);
    estado.ativo = ativo;
    estado.arrasto = 0.0;
    estado.inicio = None;
    if !ativo {
        estado.historico.clear();
    }
    gravar_estado(ctx, estado);
}

/// Entra no modo de escolher fotos (botão nomeado no cabeçalho da
/// grade, v15 — antes era uma pílula flutuando sobre as fotos).
pub(crate) fn entrar(app: &mut LightcraftApp, ctx: &egui::Context) {
    let visiveis = app.session.visible_shared().1;
    if visiveis.is_empty() {
        return;
    }
    if app.session.active().is_none() {
        app.session.selection = lightcraft_engine::Selection::single(visiveis[0]);
    }
    app.ui.view = ViewMode::Detail;
    let mut estado = ler_estado(ctx);
    estado.ativo = true;
    estado.historico.clear();
    estado.arrasto = 0.0;
    estado.inicio = None;
    gravar_estado(ctx, estado);
    ctx.request_repaint();
}

/// Mostra o carimbo de um deslize em andamento sem dedo na tela (print de
/// conferência visual; nenhum estado do catálogo muda).
pub fn preview_drag(ctx: &egui::Context, dx: f32) {
    let mut estado = ler_estado(ctx);
    estado.ativo = true;
    estado.arrasto = dx;
    gravar_estado(ctx, estado);
}

/// Decisão do deslize ao soltar: horizontal de verdade e longe o bastante.
/// Deslize curto ou mais vertical que horizontal não marca nada (a foto
/// volta, como num baralho) — gesto ambíguo nunca rejeita foto do usuário.
fn decisao_arrasto(dx: f32, dy: f32) -> Option<Flag> {
    if dx.abs() < LIMIAR_ARRASTO || dx.abs() < dy.abs() * 1.5 {
        return None;
    }
    Some(if dx > 0.0 { Flag::Pick } else { Flag::Reject })
}

fn nome_marca(flag: Flag) -> &'static str {
    match flag {
        Flag::Pick => "pick",
        Flag::Reject => "reject",
        Flag::None => "none",
    }
}

/// Marca a foto ativa e avança para a próxima da grade (comando original).
fn aplicar(app: &mut LightcraftApp, estado: &mut Estado, flag: Flag) {
    let Some(ativa) = app.session.active() else { return };
    let anterior = app.session.catalog.photo(ativa).map(|p| p.flag).unwrap_or(Flag::None);
    estado.historico.push((ativa.0, anterior));
    let _ = app.run(
        "photo.flag",
        serde_json::json!({ "flag": nome_marca(flag), "advance": true }),
    );
}

/// Volta à foto anterior do gesto, com a marca que ela tinha.
fn desfazer(app: &mut LightcraftApp, estado: &mut Estado) {
    let Some((id, anterior)) = estado.historico.pop() else { return };
    let _ = app.run(
        "photo.flag",
        serde_json::json!({ "flag": nome_marca(anterior), "ids": [id] }),
    );
    app.session.selection = lightcraft_engine::Selection::single(PhotoId(id));
    app.ui.view = ViewMode::Detail;
}

/// Desenha a entrada ("Escolher fotos") ou, ativo, a camada de deslize com
/// barra grande. Chamado pela shell depois dos painéis originais; `ui` é o
/// corpo da janela (sem barra inferior), então nada aqui cobre a navegação.
pub(crate) fn show(app: &mut LightcraftApp, ui: &mut egui::Ui) {
    if ui.is_sizing_pass() || craft::ui::runtime::measure::active(ui.ctx()) {
        return;
    }
    // Só janela de toque (celular/tablet/estreita): no desktop largo os
    // botões de marca originais bastam e a camada seria enfeite.
    if crate::mobile_shell::top_bar_height(ui.ctx()).is_none() {
        return;
    }
    // v16: avaliar saiu do app — a camada de escolher/rejeitar não
    // abre mais, mesmo se um estado antigo a deixou ligada.
    if crate::mobile_shell::ocultar_avaliacao(ui.ctx()) {
        if ler_estado(ui.ctx()).ativo {
            set_active(ui.ctx(), false);
        }
        return;
    }
    let corpo = ui.max_rect();
    let mut estado = ler_estado(ui.ctx());
    // Foto grande no modo de escolher: folha/painéis recolhem ao entrar e
    // voltam ao fechar (só se o usuário não abriu outro painel no meio).
    if estado.ativo && estado.painel_salvo.is_none() {
        estado.painel_salvo = Some((app.ui.right, app.ui.presets, app.ui.left_panel));
        app.ui.right = crate::state::RightPanel::None;
        app.ui.presets = false;
        app.ui.left_panel = false;
        gravar_estado(ui.ctx(), estado.clone());
    }
    if !estado.ativo
        && let Some((right, presets, left_panel)) = estado.painel_salvo.take()
    {
        if app.ui.right == crate::state::RightPanel::None && !app.ui.presets && !app.ui.left_panel {
            app.ui.right = right;
            app.ui.presets = presets;
            app.ui.left_panel = left_panel;
        }
        gravar_estado(ui.ctx(), estado.clone());
    }
    let visiveis = app.session.visible_shared().1;
    if visiveis.is_empty() {
        if estado.ativo {
            estado.ativo = false;
            gravar_estado(ui.ctx(), estado);
        }
        return;
    }
    let t = Tokens::get(ui.ctx());

    if !estado.ativo {
        // A entrada mora no cabeçalho da grade (botão nomeado
        // "Escolher fotos", v15); nada flutua sobre as fotos.
        return;
    }

    // ---- ativo: foto original embaixo, gesto + barras por cima ----
    let ativa = app.session.active();
    let posicao = ativa
        .and_then(|id| visiveis.iter().position(|v| *v == id))
        .unwrap_or(0);
    let (mut escolhidas, mut rejeitadas) = (0usize, 0usize);
    for id in visiveis.iter() {
        match app.session.catalog.photo(*id).map(|p| p.flag) {
            Some(Flag::Pick) => escolhidas += 1,
            Some(Flag::Reject) => rejeitadas += 1,
            _ => {}
        }
    }
    let marca_atual = ativa
        .and_then(|id| app.session.catalog.photo(id))
        .map(|p| p.flag)
        .unwrap_or(Flag::None);

    let barra_topo = egui::Rect::from_min_size(corpo.min, egui::vec2(corpo.width(), 56.0));
    // Barra de baixo com DUAS fileiras grandes (v15): estrelas pra
    // avaliar e Rejeitar/Desfazer/Escolher — avaliar e escolher no
    // mesmo lugar, sem caçar a pílula miúda do editor.
    let barra_baixo = egui::Rect::from_min_size(
        egui::pos2(corpo.left(), corpo.bottom() - 140.0),
        egui::vec2(corpo.width(), 140.0),
    );
    let area_gesto = egui::Rect::from_min_max(
        egui::pos2(corpo.left(), barra_topo.bottom()),
        egui::pos2(corpo.right(), barra_baixo.top()),
    );

    // Gesto primeiro (as barras desenham por cima e ficam clicáveis).
    let resposta_gesto = ui.interact(
        area_gesto,
        egui::Id::unique("lightforge-culling-gesto"),
        egui::Sense::drag(),
    );
    if resposta_gesto.drag_started() {
        estado.inicio = resposta_gesto.interact_pointer_pos();
        estado.arrasto = 0.0;
    }
    if resposta_gesto.dragged() {
        if let (Some(inicio), Some(pos)) =
            (estado.inicio, resposta_gesto.interact_pointer_pos())
        {
            estado.arrasto = pos.x - inicio.x;
        }
        ui.ctx().request_repaint();
    }
    if resposta_gesto.drag_stopped() {
        let dy = match (estado.inicio, resposta_gesto.interact_pointer_pos()) {
            (Some(inicio), Some(pos)) => pos.y - inicio.y,
            _ => 0.0,
        };
        if let Some(flag) = decisao_arrasto(estado.arrasto, dy) {
            aplicar(app, &mut estado, flag);
        }
        estado.arrasto = 0.0;
        estado.inicio = None;
    }

    // Carimbo do deslize: cor + palavra (nunca só cor).
    if estado.arrasto.abs() >= LIMIAR_CARIMBO {
        let escolhendo = estado.arrasto > 0.0;
        let (cor, texto) = if escolhendo {
            (t.pick, crate::i18n::tr("Picked"))
        } else {
            (t.reject, crate::i18n::tr("Rejected"))
        };
        let painter = ui.painter();
        painter.rect_stroke(
            area_gesto.shrink(10.0),
            16.0,
            egui::Stroke::new(4.0, cor),
            egui::StrokeKind::Inside,
        );
        let carimbo = egui::Rect::from_min_size(
            egui::pos2(
                if escolhendo { area_gesto.left() + 24.0 } else { area_gesto.right() - 184.0 },
                area_gesto.top() + 24.0,
            ),
            egui::vec2(160.0, 48.0),
        );
        painter.rect_filled(carimbo, 12.0, cor);
        painter.text(
            carimbo.center(),
            egui::Align2::CENTER_CENTER,
            texto.to_uppercase(),
            egui::FontId::proportional(20.0),
            t.canvas,
        );
    }

    // Barra de cima: onde está, quantas de cada, marca atual, Fechar.
    egui::Area::new(egui::Id::unique("lightforge-culling-topo"))
        .fixed_pos(barra_topo.min)
        .default_size(barra_topo.size())
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            ui.painter().rect_filled(barra_topo, 0.0, t.chrome);
            ui.painter().hline(
                barra_topo.x_range(),
                barra_topo.bottom(),
                egui::Stroke::new(1.0, t.divider),
            );
            let titulo = crate::i18n::tr("Choose photos");
            let ultima = if posicao + 1 >= visiveis.len() {
                format!(" · {}", crate::i18n::tr("Last photo"))
            } else {
                String::new()
            };
            let marca = match marca_atual {
                Flag::Pick => crate::i18n::tr("Picked"),
                Flag::Reject => crate::i18n::tr("Rejected"),
                Flag::None => crate::i18n::tr("Unflagged"),
            };
            let linha1 = format!("{titulo} · {} / {}{ultima}", posicao + 1, visiveis.len());
            // Tela estreita: a marca atual sai da linha (estrela e
            // botões já mostram) pra contagem não ficar atrás do
            // Fechar (print 360×740 v15).
            let linha2 = if barra_topo.width() < 400.0 {
                format!(
                    "{} {} · {} {}",
                    escolhidas,
                    crate::i18n::tr("picked"),
                    rejeitadas,
                    crate::i18n::tr("rejected")
                )
            } else {
                format!(
                    "{} {} · {} {} · {}",
                    escolhidas,
                    crate::i18n::tr("picked"),
                    rejeitadas,
                    crate::i18n::tr("rejected"),
                    marca
                )
            };
            ui.painter().text(
                egui::pos2(barra_topo.left() + 16.0, barra_topo.top() + 18.0),
                egui::Align2::LEFT_CENTER,
                linha1,
                egui::FontId::proportional(16.0),
                t.text,
            );
            ui.painter().text(
                egui::pos2(barra_topo.left() + 16.0, barra_topo.top() + 40.0),
                egui::Align2::LEFT_CENTER,
                linha2,
                egui::FontId::proportional(13.0),
                t.text_dim,
            );
            let fechar = egui::Rect::from_min_size(
                egui::pos2(barra_topo.right() - 104.0, barra_topo.top() + 4.0),
                egui::vec2(96.0, 48.0),
            );
            let rotulo = crate::i18n::tr("Close");
            let resposta = ui.put(
                fechar,
                egui::Button::new(egui::RichText::new(rotulo).size(15.0).color(t.text))
                    .fill(t.button)
                    .stroke(egui::Stroke::new(1.0, t.button_border))
                    .corner_radius(12.0),
            );
            resposta.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, rotulo)
            });
            crate::widgets::register_response("button:choosePhotosClose", fechar, &resposta);
            if resposta.clicked() {
                estado.ativo = false;
                estado.historico.clear();
                estado.arrasto = 0.0;
                estado.inicio = None;
            }
        });

    // Barra de baixo: Rejeitar | Desfazer | Escolher, grandes e rotulados
    // (o mesmo do deslize, para quem não quer/não pode deslizar).
    egui::Area::new(egui::Id::unique("lightforge-culling-baixo"))
        .fixed_pos(barra_baixo.min)
        .default_size(barra_baixo.size())
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            ui.painter().rect_filled(barra_baixo, 0.0, t.chrome);
            ui.painter().hline(
                barra_baixo.x_range(),
                barra_baixo.top(),
                egui::Stroke::new(1.0, t.divider),
            );
            // Fileira de estrelas: avaliar sem sair do escolher.
            let avaliacao = app
                .session
                .active()
                .and_then(|id| app.session.catalog.photo(id))
                .map(|p| p.rating)
                .unwrap_or(0);
            let estrela_w = (barra_baixo.width() / 5.0).min(72.0);
            let estrela_x0 = barra_baixo.center().x - estrela_w * 5.0 / 2.0;
            for n in 1..=5u8 {
                let rect = egui::Rect::from_min_size(
                    egui::pos2(estrela_x0 + estrela_w * f32::from(n - 1), barra_baixo.top() + 6.0),
                    egui::vec2(estrela_w, 56.0),
                );
                let resposta = ui.interact(rect, egui::Id::unique(("lightforge-culling-estrela", n)), egui::Sense::click());
                crate::widgets::register_response(format!("star:culling:{n}"), rect, &resposta);
                resposta.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::accesskit::Role::Button,
                        true,
                        avaliacao >= n,
                        format!("{} {n}", crate::i18n::tr("Rating")),
                    )
                });
                if resposta.is_pointer_button_down_on() {
                    ui.painter().rect_filled(rect.shrink(4.0), 12.0, t.pressed);
                }
                let cheia = avaliacao >= n;
                crate::icons::paint(
                    ui.painter(),
                    egui::Rect::from_center_size(rect.center(), egui::vec2(34.0, 34.0)),
                    if cheia { crate::icons::Icon::StarFilled } else { crate::icons::Icon::Star },
                    if cheia { t.star } else { t.icon },
                );
                if resposta.clicked() {
                    let novo = if avaliacao == n { 0 } else { n };
                    let _ = app.run("photo.rate", serde_json::json!({"rating": novo}));
                }
            }
            let margem = 12.0;
            let vao = 10.0;
            let largura = (barra_baixo.width() - margem * 2.0 - vao * 2.0) / 3.0;
            let y = barra_baixo.top() + 74.0;
            let altura = 56.0;
            let botoes = [
                ("Reject", t.reject, crate::icons::Icon::FlagReject, true),
                ("Undo", t.text, crate::icons::Icon::Back, !estado.historico.is_empty()),
                ("Pick", t.pick, crate::icons::Icon::FlagPick, true),
            ];
            for (i, (chave, cor, icone, habilitado)) in botoes.into_iter().enumerate() {
                let rect = egui::Rect::from_min_size(
                    egui::pos2(barra_baixo.left() + margem + (largura + vao) * i as f32, y),
                    egui::vec2(largura, altura),
                );
                let rotulo = crate::i18n::tr(chave);
                let texto_cor = if habilitado { cor } else { t.text_disabled };
                let resposta = ui
                    .add_enabled_ui(habilitado, |ui| {
                        ui.put(
                            rect,
                            egui::Button::new(
                                egui::RichText::new(rotulo).size(16.0).color(texto_cor),
                            )
                            .fill(t.button)
                            .stroke(egui::Stroke::new(1.0, t.button_border))
                            .corner_radius(14.0),
                        )
                    })
                    .inner;
                resposta.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::accesskit::Role::Button,
                        habilitado,
                        rotulo,
                    )
                });
                crate::widgets::register_response(
                    format!("button:choosePhotos{chave}"),
                    rect,
                    &resposta,
                );
                // Ícone só quando sobra largura: em celular estreito ele
                // cairia em cima do texto centrado.
                if rect.width() >= 170.0 {
                    let icone_rect = egui::Rect::from_center_size(
                        egui::pos2(rect.left() + 28.0, rect.center().y),
                        egui::vec2(20.0, 20.0),
                    );
                    crate::icons::paint(ui.painter(), icone_rect, icone, texto_cor);
                }
                if habilitado && resposta.clicked() {
                    match chave {
                        "Reject" => aplicar(app, &mut estado, Flag::Reject),
                        "Pick" => aplicar(app, &mut estado, Flag::Pick),
                        _ => desfazer(app, &mut estado),
                    }
                }
            }
        });

    gravar_estado(ui.ctx(), estado);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deslize_longo_horizontal_escolhe_e_rejeita() {
        assert_eq!(decisao_arrasto(120.0, 10.0), Some(Flag::Pick));
        assert_eq!(decisao_arrasto(-120.0, -10.0), Some(Flag::Reject));
        assert_eq!(decisao_arrasto(LIMIAR_ARRASTO, 0.0), Some(Flag::Pick));
    }

    #[test]
    fn deslize_curto_ou_vertical_nao_marca_nada() {
        assert_eq!(decisao_arrasto(40.0, 0.0), None, "curto: foto volta");
        assert_eq!(decisao_arrasto(-40.0, 0.0), None);
        assert_eq!(decisao_arrasto(90.0, 80.0), None, "mais vertical que horizontal");
        assert_eq!(decisao_arrasto(0.0, 200.0), None);
    }

    #[test]
    fn aplicar_avanca_e_desfazer_volta_com_marca_anterior() {
        let mut app = LightcraftApp::new(
            lightcraft_engine::Session::with_demo(),
            crate::Services::default(),
        );
        let visiveis = app.session.visible_shared().1;
        assert!(visiveis.len() >= 3, "demo tem fotos para escolher");
        app.session.selection = lightcraft_engine::Selection::single(visiveis[0]);
        let mut estado = Estado { ativo: true, ..Default::default() };

        aplicar(&mut app, &mut estado, Flag::Pick);
        assert_eq!(
            app.session.catalog.photo(visiveis[0]).unwrap().flag,
            Flag::Pick,
            "deslizar p/ direita escolhe no catálogo (grade/filtro veem)"
        );
        assert_eq!(app.session.active(), Some(visiveis[1]), "avança para a próxima");

        aplicar(&mut app, &mut estado, Flag::Reject);
        assert_eq!(app.session.catalog.photo(visiveis[1]).unwrap().flag, Flag::Reject);
        assert_eq!(app.session.active(), Some(visiveis[2]));

        desfazer(&mut app, &mut estado);
        assert_eq!(app.session.active(), Some(visiveis[1]), "desfazer volta à foto");
        assert_eq!(
            app.session.catalog.photo(visiveis[1]).unwrap().flag,
            Flag::None,
            "e restaura a marca anterior"
        );
        desfazer(&mut app, &mut estado);
        assert_eq!(app.session.active(), Some(visiveis[0]));
        assert_eq!(app.session.catalog.photo(visiveis[0]).unwrap().flag, Flag::None);
    }
}
