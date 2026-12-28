//! Câmera manual do Lightforge (Camera2 via Java): núcleo puro, sem Android.
//!
//! O Java (`CameraManualActivity`) só captura: preview, controles manuais
//! dentro das faixas que o aparelho declara, RAW/DNG via `DngCreator` da
//! plataforma quando há `REQUEST_AVAILABLE_CAPABILITIES_RAW`, JPEG sempre.
//! Aqui mora o protocolo de volta e o pt-BR honesto: aparelho sem RAW não
//! vira "DNG" por mágica — salva JPEG e diz isso; permissão negada não é
//! crash nem silêncio, é mensagem com próximo passo. A foto capturada entra
//! na biblioteca copy-in pelo mesmo caminho do import
//! (`biblioteca::importar_arquivo_temporario`, dedup por hash).
//!
//! Nada aqui prova captura em aparelho real: RAW/manual são dependentes do
//! fabricante (faixas, matrizes de cor, HAL). O que os testes provam é o
//! protocolo e as mensagens; o resto só o aparelho do Anthony prova.

/// Códigos estáveis que o Java devolve (nunca texto livre pra UI).
pub mod codigo {
    /// DNG + JPEG salvos (aparelho com RAW).
    pub const OK_DNG_JPEG: &str = "ok-dng-jpeg";
    /// Só DNG (JPEG falhou, DNG entrou — dito na tela).
    pub const OK_SO_DNG: &str = "ok-so-dng";
    /// Só JPEG porque o aparelho não declara RAW (fallback honesto).
    pub const OK_SO_JPEG_SEM_RAW: &str = "ok-so-jpeg-sem-raw";
    /// Só JPEG porque o RAW falhou na captura (dito na tela).
    pub const OK_SO_JPEG_RAW_FALHOU: &str = "ok-so-jpeg-raw-falhou";
    /// Usuário negou a permissão CAMERA.
    pub const PERMISSAO_NEGADA: &str = "permissao-negada";
    /// Usuário fechou a câmera sem fotografar.
    pub const CANCELADO: &str = "cancelado";
    /// Nenhuma câmera utilizável no aparelho.
    pub const SEM_CAMERA: &str = "sem-camera";
    /// Câmera ocupada por outro app / desconectada.
    pub const CAMERA_OCUPADA: &str = "camera-ocupada";
    /// Sem espaço para o DNG/JPEG.
    pub const SEM_ESPACO: &str = "sem-espaco";
    /// Falha de captura genérica (detalhe técnico acompanha).
    pub const ERRO_CAPTURA: &str = "erro-captura";
}

/// Nome de exibição da captura na biblioteca: `Lightforge-AAAAMMDD-HHMMSS.dng`
/// (o Java gera o carimbo local; aqui só valida/monta, sem relógio próprio).
pub fn nome_captura(carimbo: &str, extensao: &str) -> String {
    let limpo: String = carimbo
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(32)
        .collect();
    let ext = match extensao.to_ascii_lowercase().as_str() {
        "dng" => "dng",
        _ => "jpg",
    };
    if limpo.is_empty() {
        format!("Lightforge-foto.{ext}")
    } else {
        format!("Lightforge-{limpo}.{ext}")
    }
}

/// A captura declara DNG de verdade? (só os códigos ok com DNG)
pub fn tem_dng(codigo: &str) -> bool {
    matches!(codigo, codigo::OK_DNG_JPEG | codigo::OK_SO_DNG)
}

/// Mensagem pt-BR completa (o que houve + próximo passo) para o resultado da
/// câmera, já sabendo quantos arquivos entraram na biblioteca.
pub fn mensagem_resultado(codigo: &str, detalhe: &str, importadas: usize) -> String {
    match codigo {
        codigo::OK_DNG_JPEG => format!(
            "Foto salva na biblioteca em DNG + JPEG ({importadas} arquivo(s)). Edite o DNG para o máximo de margem."
        ),
        codigo::OK_SO_DNG => {
            "Foto salva na biblioteca em DNG. O JPEG de referência não saiu desta vez; o DNG está completo.".into()
        }
        codigo::OK_SO_JPEG_SEM_RAW => {
            "Foto salva na biblioteca em JPEG. Este aparelho não libera RAW/DNG para apps, então não há DNG desta foto — não é erro seu.".into()
        }
        codigo::OK_SO_JPEG_RAW_FALHOU => {
            "Foto salva na biblioteca em JPEG. O RAW/DNG falhou nesta captura; tente de novo ou feche outros apps de câmera.".into()
        }
        codigo::PERMISSAO_NEGADA => {
            "Sem permissão de câmera, o Lightforge não fotografa. Toque em Câmera de novo e permita, ou libere em Ajustes > Apps > Lightforge > Permissões.".into()
        }
        codigo::CANCELADO => "Câmera fechada sem fotografar — nada foi salvo.".into(),
        codigo::SEM_CAMERA => {
            "Não achei uma câmera utilizável neste aparelho. Importe fotos pela galeria.".into()
        }
        codigo::CAMERA_OCUPADA => {
            "A câmera está ocupada por outro app. Feche o outro app de câmera e tente de novo.".into()
        }
        codigo::SEM_ESPACO => {
            "Sem espaço livre para guardar a foto (DNG é grande). Apague arquivos antigos e tente de novo — nada foi salvo pela metade.".into()
        }
        _ => {
            let detalhe = detalhe.trim();
            if detalhe.is_empty() {
                "A captura falhou neste aparelho. Tente de novo; se repetir, fotografe pelo app de câmera e importe pela galeria.".into()
            } else {
                format!(
                    "A captura falhou neste aparelho ({detalhe}). Tente de novo; se repetir, fotografe pelo app de câmera e importe pela galeria."
                )
            }
        }
    }
}

/// Faixas manuais que o aparelho declara (espelho do que o Java lê das
/// `CameraCharacteristics`); `None` = controle não existe neste aparelho e a
/// UI mostra isso em vez de slider morto.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaixasManuais {
    pub iso: Option<(i32, i32)>,
    pub tempo_ns: Option<(i64, i64)>,
    /// Distância mínima de foco em dioptrias (0 = infinito sempre existe).
    pub foco_max_dioptria: Option<f32>,
    pub raw: bool,
}

impl FaixasManuais {
    /// Resumo honesto pra tela da câmera (o Java monta o mesmo texto com os
    /// números reais; aqui fica a regra testável).
    pub fn resumo(&self) -> String {
        let mut partes = Vec::new();
        partes.push(if self.raw {
            "RAW/DNG: sim".to_string()
        } else {
            "RAW/DNG: não neste aparelho (só JPEG)".to_string()
        });
        partes.push(match self.iso {
            Some((min, max)) => format!("ISO manual {min}–{max}"),
            None => "ISO manual: não neste aparelho".into(),
        });
        partes.push(match self.tempo_ns {
            Some((min, max)) => format!(
                "tempo manual {}–{}",
                formatar_tempo_ns(min),
                formatar_tempo_ns(max)
            ),
            None => "tempo manual: não neste aparelho".into(),
        });
        partes.push(match self.foco_max_dioptria {
            Some(max) if max > 0.0 => "foco manual: sim".into(),
            _ => "foco manual: não neste aparelho".into(),
        });
        partes.join(" · ")
    }
}

/// Tempo de exposição legível: `1/250`, `2s`, `1/3`…
pub fn formatar_tempo_ns(ns: i64) -> String {
    if ns <= 0 {
        return "—".into();
    }
    let segundos = ns as f64 / 1e9;
    if segundos >= 1.0 {
        if (segundos - segundos.round()).abs() < 0.05 {
            format!("{}s", segundos.round() as i64)
        } else {
            format!("{segundos:.1}s")
        }
    } else {
        let denominador = (1.0 / segundos).round() as i64;
        format!("1/{denominador}")
    }
}

/// Balanço de branco manual aproximado: Kelvin do slider → modo AWB preset
/// do HAL (`CameraMetadata.CONTROL_AWB_MODE_*`, mesma tabela do Java em
/// `CameraManualActivity.modoBrancoManual`, que ainda filtra pelos modos
/// que o aparelho declara). Preset, e não ganhos `COLOR_CORRECTION_GAINS`
/// soltos: ganho manual exige `COLOR_CORRECTION_MODE_TRANSFORM_MATRIX`
/// junto de uma `COLOR_CORRECTION_TRANSFORM` coerente com o sensor; sem a
/// matriz o HAL aplica matriz ausente/identidade, o verde some e o preview
/// fica roxo/magenta (confirmado em aparelho real, 2026-12-28). No preset
/// quem aplica matriz+ganhos é o HAL, calibrados pro sensor; o Kelvin vira
/// aproximação em degraus, declarada no rótulo. Automático é outra coisa:
/// `CONTROL_AWB_MODE_AUTO` destravado, sem ganho nenhum forçado.
pub fn modo_branco_manual(kelvin: i32) -> i32 {
    // (Kelvin aproximado do preset, CONTROL_AWB_MODE_*)
    const TABELA: &[(f64, i32)] = &[
        (2700.0, 2), // INCANDESCENT
        (3200.0, 4), // WARM_FLUORESCENT
        (4000.0, 3), // FLUORESCENT
        (5500.0, 5), // DAYLIGHT
        (6500.0, 6), // CLOUDY_DAYLIGHT
        (7500.0, 8), // SHADE
    ];
    let k = (kelvin as f64).clamp(2500.0, 7500.0);
    // Distância em mired (1e6/K): escala em que branco muda por igual.
    TABELA
        .iter()
        .min_by(|a, b| {
            let da = (1_000_000.0 / k - 1_000_000.0 / a.0).abs();
            let db = (1_000_000.0 / k - 1_000_000.0 / b.0).abs();
            da.total_cmp(&db)
        })
        .map(|linha| linha.1)
        .unwrap_or(5) // DAYLIGHT; tabela nunca vazia
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_sem_raw_e_honesto() {
        let m = mensagem_resultado(codigo::OK_SO_JPEG_SEM_RAW, "", 1);
        assert!(m.contains("JPEG") && m.contains("não libera RAW/DNG"));
        assert!(!tem_dng(codigo::OK_SO_JPEG_SEM_RAW));
        assert!(tem_dng(codigo::OK_DNG_JPEG));
    }

    #[test]
    fn permissao_negada_tem_proximo_passo() {
        let m = mensagem_resultado(codigo::PERMISSAO_NEGADA, "", 0);
        assert!(m.contains("Ajustes") && m.contains("Permissões"));
    }

    #[test]
    fn codigo_desconhecido_nao_some() {
        let m = mensagem_resultado("xyz", "HAL 3", 0);
        assert!(m.contains("HAL 3") && m.contains("importe pela galeria"));
    }

    #[test]
    fn nome_captura_limpo() {
        assert_eq!(nome_captura("20261228-023700", "DNG"), "Lightforge-20261228-023700.dng");
        assert_eq!(nome_captura("../etc", "png"), "Lightforge-etc.jpg");
        assert_eq!(nome_captura("", "jpg"), "Lightforge-foto.jpg");
    }

    #[test]
    fn tempo_legivel() {
        assert_eq!(formatar_tempo_ns(4_000_000), "1/250");
        assert_eq!(formatar_tempo_ns(2_000_000_000), "2s");
        assert_eq!(formatar_tempo_ns(0), "—");
    }

    #[test]
    fn branco_manual_vira_preset_do_hal() {
        // Pontas e meio do slider caem em presets distintos, do quente
        // (incandescente) ao frio (sombra), passando por luz do dia.
        assert_eq!(modo_branco_manual(2500), 2); // INCANDESCENT
        assert_eq!(modo_branco_manual(5500), 5); // DAYLIGHT
        assert_eq!(modo_branco_manual(7500), 8); // SHADE
        // Fora da faixa, trava nas pontas (slider não quebra).
        assert_eq!(modo_branco_manual(1000), modo_branco_manual(2500));
        assert_eq!(modo_branco_manual(20000), modo_branco_manual(7500));
    }

    #[test]
    fn resumo_diz_o_que_nao_tem() {
        let f = FaixasManuais { iso: None, tempo_ns: None, foco_max_dioptria: None, raw: false };
        let r = f.resumo();
        assert!(r.contains("só JPEG") && r.contains("ISO manual: não"));
        let f = FaixasManuais {
            iso: Some((100, 3200)),
            tempo_ns: Some((1_000_000, 2_000_000_000)),
            foco_max_dioptria: Some(10.0),
            raw: true,
        };
        assert!(f.resumo().contains("RAW/DNG: sim"));
    }
}
