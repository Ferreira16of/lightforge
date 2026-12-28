//! Máscara leve no aparelho (Lightforge/Android): heurística clássica melhorada
//! de assunto/céu, **sem modelo, sem download, sem licença nova**.
//!
//! O SAM 3 (3,44 GB, licença não-OSI) fica fora do Android por decisão do
//! Anthony; o que roda no celular é isto. Não é segmentação de verdade e a UI
//! continua dizendo que é estimativa (`legacySky`/`legacySubject`): o ganho
//! sobre a heurística antiga (centro + contraste local; topo + azul por pixel)
//! é estrutural, não mágico:
//!
//! - **Céu conectado ao topo**: um lago/piscina azul ou uma parede branca no
//!   meio do quadro têm a mesma cor do céu, mas não encostam no topo sem
//!   atravessar telhado/árvore. Pontuação por pixel (brilho, azul ou pálido,
//!   suavidade local) numa grade grossa (≤160 células no lado maior, memória
//!   desprezível em aparelho fraco) e inundação a partir da fileira do topo:
//!   o que não conecta é fortemente atenuado, não apagado de vez (céu entre
//!   prédios ainda aparece um pouco, e o pincel corrige).
//! - **Assunto contra o fundo da borda**: a cor típica (mediana) das células
//!   da borda é o modelo de fundo; assunto é o que difere dela + contraste
//!   local, com prior de centro fraco (assunto fora do centro não some).
//!   Componentes conexos pequenos e fracos (ruído/textura) são descartados;
//!   foto chapada seleciona nada — honesto, em vez de meia seleção no centro.
//! - **Borda guiada**: o alfa final passa pelo filtro guiado que já existe
//!   (`guided_cross`, guia = log-luminância), então a transição segue a borda
//!   da foto em vez de um borrão gaussiano atravessando o assunto.
//!
//! Janela (zoom): a inundação do céu semeia a borda superior do que está
//! sendo renderizado — no quadro inteiro é o topo da foto; numa janela,
 //! assume que céu encostando na borda de cima continua pra cima (o caminho
//! acima da janela não é visível aqui). É aproximação declarada, e é o que
//! mantém janela ≈ quadro inteiro: barreira dentro da janela separa igual
//! nos dois. Componentes de assunto só no quadro inteiro (borda da janela
//! não é borda da foto). Célula da grade na escala do quadro inteiro
//! (`output_long`), pra janela e export concordarem.

use lightcraft_geom::Point;
use lightcraft_raster::{Plane, Rgb32f};

use super::{frame_px, guided_cross, smooth, tonemap_for_select};
use crate::for_rows;
use crate::geometry::Frame;

/// Lado maior da grade grossa de conectividade/componentes.
const GRADE_MAX: usize = 160;
/// Pontuação mínima para uma célula de céu propagar a inundação.
const CEU_LIMIAR: f32 = 0.25;
/// Quanto sobra de céu que não conecta ao topo (lago, parede, reflexo).
const CEU_SEM_CONEXAO: f32 = 0.08;
/// Pontuação mínima para uma célula entrar num componente de assunto.
const ASSUNTO_LIMIAR: f32 = 0.45;

fn quadro_inteiro(frame: &Frame, w: usize, h: usize) -> bool {
    match frame.view {
        None => true,
        Some(v) => v.x <= 0.5 && v.y <= 0.5 && v.full_w <= w as f64 + 0.5 && v.full_h <= h as f64 + 0.5,
    }
}

/// Grade grossa: médias por célula de um plano `w × h`.
struct Grade {
    gw: usize,
    gh: usize,
    celula: usize,
    valores: Vec<f32>,
}

fn grade_de(plano: &Plane, w: usize, h: usize, celula: usize) -> Grade {
    let celula = celula.max(1);
    let gw = w.div_ceil(celula).max(1);
    let gh = h.div_ceil(celula).max(1);
    let mut somas = vec![0f64; gw * gh];
    let mut contas = vec![0u32; gw * gh];
    for y in 0..h {
        let gy = (y / celula).min(gh - 1);
        let Some(linha) = plano.data.get(y * w..y * w + w) else { continue };
        for (x, v) in linha.iter().enumerate() {
            let gx = (x / celula).min(gw - 1);
            somas[gy * gw + gx] += f64::from(*v);
            contas[gy * gw + gx] += 1;
        }
    }
    let valores = somas
        .iter()
        .zip(&contas)
        .map(|(s, c)| if *c > 0 { (s / f64::from(*c)) as f32 } else { 0.0 })
        .collect();
    Grade { gw, gh, celula, valores }
}

impl Grade {
    fn em(&self, x: usize, y: usize) -> f32 {
        let gx = (x / self.celula).min(self.gw - 1);
        let gy = (y / self.celula).min(self.gh - 1);
        self.valores[gy * self.gw + gx]
    }
}

/// Inundação 4-vizinhos a partir das sementes, só por células ≥ `limiar`.
fn inundar(grade: &Grade, limiar: f32, sementes: &[(usize, usize)]) -> Vec<bool> {
    let (gw, gh) = (grade.gw, grade.gh);
    let mut dentro = vec![false; gw * gh];
    let mut pilha: Vec<(usize, usize)> = Vec::new();
    for &(x, y) in sementes {
        if x < gw && y < gh && grade.valores[y * gw + x] >= limiar && !dentro[y * gw + x] {
            dentro[y * gw + x] = true;
            pilha.push((x, y));
        }
    }
    while let Some((x, y)) = pilha.pop() {
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < gw && ny < gh && !dentro[ny * gw + nx] && grade.valores[ny * gw + nx] >= limiar {
                dentro[ny * gw + nx] = true;
                pilha.push((nx, ny));
            }
        }
    }
    dentro
}

/// Refino guiado final: borda segue a foto; sigma pequeno pra não arrastar a
/// seleção pra dentro do assunto. Alfa sempre em 0..1, sem NaN.
fn refinar(log_l: &Plane, alfa: Plane, frame: &Frame, w: usize) -> Plane {
    let sigma = (0.008 * frame_px(frame, w)).clamp(0.8, 24.0);
    let mut saida = guided_cross(log_l, &alfa, sigma, 0.02);
    for v in &mut saida.data {
        *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    }
    saida
}

/// Céu: pontuação por pixel + conexão com o topo (quadro inteiro) + refino.
pub(super) fn ceu(img: &Rgb32f, log_l: &Plane, frame: &Frame, w: usize, h: usize, gain: f32, ev: f32) -> Plane {
    let mut alfa = Plane::new(w, h);
    if w == 0 || h == 0 {
        return alfa;
    }
    // Suavidade: céu varia devagar; telha/folha/parede texturizada, não.
    let borrado = lightcraft_raster::blur::gaussian(log_l, (0.01 * frame_px(frame, w)).max(0.8));
    let m = frame.out_to_mask(w, h);
    for_rows(&mut alfa.data, w, |y, row| {
        let (Some(cs), Some(ls), Some(bs)) = (
            img.data.get(y * w..y * w + row.len()),
            log_l.data.get(y * w..y * w + row.len()),
            borrado.data.get(y * w..y * w + row.len()),
        ) else {
            return;
        };
        for (x, (v, ((c, l), b))) in row.iter_mut().zip(cs.iter().zip(ls).zip(bs)).enumerate() {
            let n = m.apply(Point::new(x as f64 + 0.5, y as f64 + 0.5));
            let c = c.map(|v| v * gain);
            let l = l + ev;
            let maior = c[0].max(c[1]).max(c[2]);
            let menor = c[0].min(c[1]).min(c[2]);
            let saturacao = (maior - menor) / (maior.abs() + 1e-4);
            let azul = (c[2] - c[0]).max(0.0) / (c[2].abs() + 1e-4);
            // Azul de céu claro OU pálido/branco de céu nublado — mas verde de
            // árvore e vermelho de telha saturados ficam de fora.
            let cor = smooth(0.0, 0.3, azul).max((1.0 - smooth(0.10, 0.40, saturacao)) * smooth(-2.0, 0.0, l));
            let suave = 1.0 - smooth(0.15, 0.60, (l - b).abs());
            let topo = 1.0 - smooth(0.25, 0.70, n.y as f32);
            *v = topo * smooth(-3.5, -1.0, l) * (0.25 + 0.75 * cor) * (0.35 + 0.65 * suave);
        }
    });
    {
        let celula = frame.output_long(w, h).div_ceil(GRADE_MAX).max(1);
        let grade = grade_de(&alfa, w, h, celula);
        let sementes: Vec<(usize, usize)> = (0..grade.gw).map(|x| (x, 0)).collect();
        let conectado = inundar(&grade, CEU_LIMIAR, &sementes);
        if conectado.iter().any(|c| *c) {
            for_rows(&mut alfa.data, w, |y, row| {
                for (x, v) in row.iter_mut().enumerate() {
                    let gx = (x / grade.celula).min(grade.gw - 1);
                    let gy = (y / grade.celula).min(grade.gh - 1);
                    if !conectado[gy * grade.gw + gx] {
                        *v *= CEU_SEM_CONEXAO;
                    }
                }
            });
        }
        // Sem nenhuma semente no topo (céu fora do enquadramento/crop): fica
        // só a pontuação com prior de topo, fraca — não inventa céu.
    }
    refinar(log_l, alfa, frame, w)
}

/// Assunto: diferença pro fundo da borda + contraste local + prior fraco de
/// centro, componentes conexos com tamanho/pico mínimos, refino guiado.
pub(super) fn assunto(img: &Rgb32f, log_l: &Plane, frame: &Frame, w: usize, h: usize) -> Plane {
    let mut alfa = Plane::new(w, h);
    if w == 0 || h == 0 {
        return alfa;
    }
    // Cor média por célula (tonemap de seleção: comparável entre brilhos).
    let celula = frame.output_long(w, h).div_ceil(GRADE_MAX).max(1);
    let gw = w.div_ceil(celula).max(1);
    let gh = h.div_ceil(celula).max(1);
    let mut somas = vec![[0f64; 3]; gw * gh];
    let mut contas = vec![0u32; gw * gh];
    for y in 0..h {
        let gy = (y / celula).min(gh - 1);
        let Some(linha) = img.data.get(y * w..y * w + w) else { continue };
        for (x, c) in linha.iter().enumerate() {
            let gx = (x / celula).min(gw - 1);
            let t = tonemap_for_select(*c);
            for k in 0..3 {
                somas[gy * gw + gx][k] += f64::from(t[k]);
            }
            contas[gy * gw + gx] += 1;
        }
    }
    let cores: Vec<[f32; 3]> = somas
        .iter()
        .zip(&contas)
        .map(|(s, c)| {
            let n = f64::from((*c).max(1));
            [(s[0] / n) as f32, (s[1] / n) as f32, (s[2] / n) as f32]
        })
        .collect();
    // Fundo = mediana da borda (robusta a assunto encostando num lado).
    let mut borda: Vec<[f32; 3]> = Vec::new();
    for x in 0..gw {
        borda.push(cores[x]);
        borda.push(cores[(gh - 1) * gw + x]);
    }
    for y in 0..gh {
        borda.push(cores[y * gw]);
        borda.push(cores[y * gw + gw - 1]);
    }
    let mut fundo = [0f32; 3];
    for k in 0..3 {
        let mut canal: Vec<f32> = borda.iter().map(|c| c[k]).collect();
        canal.sort_by(|a, b| a.total_cmp(b));
        fundo[k] = canal.get(canal.len() / 2).copied().unwrap_or(0.0);
    }
    // Contraste local por célula: |log_l − borrado| médio.
    let borrado = lightcraft_raster::blur::gaussian(log_l, (0.03 * frame_px(frame, w)).max(0.8));
    let mut contraste = Plane::new(w, h);
    for (v, (l, b)) in contraste.data.iter_mut().zip(log_l.data.iter().zip(&borrado.data)) {
        *v = (l - b).abs();
    }
    let contraste_grade = grade_de(&contraste, w, h, celula);
    // Pontuação por célula.
    let m = frame.out_to_mask(w, h);
    let mut pontos = vec![0f32; gw * gh];
    for gy in 0..gh {
        for gx in 0..gw {
            let c = cores[gy * gw + gx];
            let dist = ((c[0] - fundo[0]).powi(2) + (c[1] - fundo[1]).powi(2) + (c[2] - fundo[2]).powi(2)).sqrt();
            let centro_px = Point::new((gx * celula + celula / 2) as f64, (gy * celula + celula / 2) as f64);
            let n = m.apply(centro_px);
            let d = (((n.x - 0.5) / 0.55).powi(2) + ((n.y - 0.55) / 0.60).powi(2)).sqrt() as f32;
            let prior = 1.0 - 0.45 * smooth(0.6, 1.2, d); // 1 no centro, 0,55 no canto
            let difere = smooth(0.06, 0.30, dist);
            let contrasta = smooth(0.05, 0.50, contraste_grade.valores[gy * gw + gx]);
            pontos[gy * gw + gx] = prior * (0.70 * difere + 0.30 * contrasta);
        }
    }
    let grade = Grade { gw, gh, celula, valores: pontos };
    // Componentes: mantém os com área ou pico de verdade; resto é textura.
    let mut manter = vec![true; gw * gh];
    if quadro_inteiro(frame, w, h) {
        manter = vec![false; gw * gh];
        let mut visto = vec![false; gw * gh];
        let area_min = ((gw * gh) as f32 * 0.002).ceil() as usize;
        for inicio in 0..gw * gh {
            if visto[inicio] || grade.valores[inicio] < ASSUNTO_LIMIAR {
                continue;
            }
            let (sx, sy) = (inicio % gw, inicio / gw);
            let comp = inundar(&grade, ASSUNTO_LIMIAR, &[(sx, sy)]);
            let mut area = 0usize;
            let mut pico = 0f32;
            for (i, dentro) in comp.iter().enumerate() {
                if *dentro {
                    visto[i] = true;
                    area += 1;
                    pico = pico.max(grade.valores[i]);
                }
            }
            if area >= area_min.max(2) || pico >= 0.85 {
                for (i, dentro) in comp.iter().enumerate() {
                    if *dentro {
                        manter[i] = true;
                    }
                }
            }
        }
    }
    for_rows(&mut alfa.data, w, |y, row| {
        for (x, v) in row.iter_mut().enumerate() {
            let gx = (x / celula).min(gw - 1);
            let gy = (y / celula).min(gh - 1);
            let p = grade.em(x, y);
            *v = if manter[gy * gw + gx] { smooth(0.30, 0.65, p) } else { 0.0 };
        }
    });
    refinar(log_l, alfa, frame, w)
}
