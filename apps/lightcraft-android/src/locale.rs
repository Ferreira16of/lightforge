//! Idioma padrão do app Android: **pt-BR na primeira abertura**, independente
//! do idioma do sistema (requisito do Anthony, 2026-12-27).
//!
//! Como funciona com o i18n existente (`crates/ui-egui/src/i18n.rs`): o host
//! chama `set_default_language(Locale::PtBr)` antes de construir o estado da
//! UI. Instalação limpa nasce com `follow_system_language = true`, que resolve
//! para esse padrão do host — ou seja, pt-BR. Quando o usuário escolhe outro
//! idioma nas configurações, a escolha desliga o "seguir o sistema" e é
//! persistida no estado salvo; nas próximas aberturas ela vence o padrão.

/// Tag BCP-47 do idioma padrão de instalação limpa.
pub const IDIOMA_PADRAO: &str = "pt-br";

/// Resolve o idioma efetivo na abertura.
///
/// - `escolha_salva`: idioma escolhido pelo usuário e persistido, se houver.
/// - `seguir_sistema`: flag salva de "Sync with System"; instalação limpa
///   nasce com ela ligada e resolve para o padrão do host (pt-BR), nunca
///   para o idioma do aparelho.
pub fn idioma_efetivo<'a>(escolha_salva: Option<&'a str>, seguir_sistema: bool) -> &'a str {
    match (escolha_salva, seguir_sistema) {
        (Some(escolha), false) => escolha,
        _ => IDIOMA_PADRAO,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instalacao_limpa_abre_em_pt_br() {
        // Sem nada salvo, seguindo o "sistema" (padrão do host): pt-BR.
        assert_eq!(idioma_efetivo(None, true), "pt-br");
        assert_eq!(idioma_efetivo(None, false), "pt-br");
    }

    #[test]
    fn escolha_do_usuario_persiste_e_vence_o_padrao() {
        assert_eq!(idioma_efetivo(Some("en"), false), "en");
        assert_eq!(idioma_efetivo(Some("es"), false), "es");
    }

    #[test]
    fn voltar_a_seguir_o_sistema_volta_ao_pt_br() {
        assert_eq!(idioma_efetivo(Some("en"), true), "pt-br");
    }
}
