//! Escolha do renderizador em aparelho antigo (Galaxy S8/Android 9,
//! 2026-12-28: v8 abria tela preta e fechava, nunca chegava à interface).
//!
//! O defeito era estrutural: o host pedia `VULKAN | GL` ao eframe e o
//! egui-wgpu escolhia UM adaptador (o Vulkan, que vence o GL na ordenação
//! do wgpu) e criava o device nele; se a criação do device ou do pipeline
//! falhasse no driver velho, o erro subia e o app fechava — o GLES de
//! reserva existia no binário, mas nunca era tentado. E a tela de erro
//! morava dentro da UI que não abriu, então o fechamento era calado.
//!
//! A correção (host.rs): sondar os adaptadores ANTES da janela, na ordem
//! daqui — Vulkan primeiro, GLES depois — criando device + pipeline de
//! verdade em cada um até um funcionar. Se nenhum funcionar, a mensagem
//! daqui vai pra um diálogo Java (que não depende de renderizador).
//! Este módulo é puro (sem wgpu) pra ordem e mensagem terem teste no host.

/// Backend gráfico que o host sabe tentar, na ordem de preferência.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendGrafico {
    Vulkan,
    Gles,
}

impl BackendGrafico {
    /// Nome curto pro log e pra mensagem de erro.
    pub fn nome(self) -> &'static str {
        match self {
            BackendGrafico::Vulkan => "Vulkan",
            BackendGrafico::Gles => "GLES",
        }
    }

    fn preferencia(self) -> u8 {
        match self {
            BackendGrafico::Vulkan => 0,
            BackendGrafico::Gles => 1,
        }
    }
}

/// Índices dos adaptadores na ordem de tentativa: Vulkan antes de GLES,
/// estável dentro do mesmo backend (a ordem que o wgpu enumerou fica).
/// Adaptador de outro backend não entra: o host só compila esses dois.
pub fn ordem_de_tentativa(backends: &[Option<BackendGrafico>]) -> Vec<usize> {
    let mut indices: Vec<usize> = backends
        .iter()
        .enumerate()
        .filter(|(_, backend)| backend.is_some())
        .map(|(indice, _)| indice)
        .collect();
    indices.sort_by_key(|&indice| backends[indice].map_or(u8::MAX, BackendGrafico::preferencia));
    indices
}

/// Mensagem pt-BR acionável quando nenhum renderizador abre: o que houve,
/// o que fazer e onde está o registro. Nunca genérica a ponto de esconder
/// a causa: cada tentativa entra com o erro real dela.
pub fn mensagem_sem_renderizador(tentativas: &[(BackendGrafico, String)]) -> String {
    let mut texto = String::from(
        "O Lightforge não conseguiu desenhar a tela neste aparelho: \
         nem o Vulkan nem o GLES responderam. Suas fotos estão salvas. \
         Reinicie o aparelho e abra de novo; se continuar, atualize o \
         Android nas configurações do aparelho.",
    );
    if tentativas.is_empty() {
        texto.push_str("\n\nDetalhe: nenhum adaptador gráfico foi encontrado.");
    } else {
        texto.push_str("\n\nDetalhe das tentativas:");
        for (backend, erro) in tentativas {
            texto.push_str(&format!("\n• {}: {erro}", backend.nome()));
        }
    }
    texto.push_str("\n\nO registro completo está em lightforge.log, na pasta do app.");
    texto
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vulkan_tenta_antes_do_gles_mesmo_enumerado_depois() {
        // Regressão S8/Android 9: o GLES é reserva de verdade, tentado
        // quando o Vulkan falha — nunca o contrário nem um só dos dois.
        let ordem = ordem_de_tentativa(&[
            Some(BackendGrafico::Gles),
            Some(BackendGrafico::Vulkan),
        ]);
        assert_eq!(ordem, vec![1, 0]);
    }

    #[test]
    fn so_gles_disponivel_e_tentado() {
        // Aparelho sem Vulkan utilizável: o GLES abre sozinho.
        assert_eq!(ordem_de_tentativa(&[Some(BackendGrafico::Gles)]), vec![0]);
        assert_eq!(ordem_de_tentativa(&[None]), Vec::<usize>::new());
        assert_eq!(ordem_de_tentativa(&[]), Vec::<usize>::new());
    }

    #[test]
    fn ordem_estavel_dentro_do_mesmo_backend() {
        let ordem = ordem_de_tentativa(&[
            Some(BackendGrafico::Vulkan),
            Some(BackendGrafico::Gles),
            Some(BackendGrafico::Vulkan),
        ]);
        assert_eq!(ordem, vec![0, 2, 1]);
    }

    #[test]
    fn mensagem_sem_renderizador_e_acionavel_e_nomeia_as_causas() {
        let texto = mensagem_sem_renderizador(&[
            (BackendGrafico::Vulkan, "device recusado".to_string()),
            (BackendGrafico::Gles, "contexto EGL falhou".to_string()),
        ]);
        assert!(texto.contains("Reinicie o aparelho"));
        assert!(texto.contains("Vulkan: device recusado"));
        assert!(texto.contains("GLES: contexto EGL falhou"));
        assert!(texto.contains("lightforge.log"));
    }

    #[test]
    fn mensagem_sem_adaptador_nenhum_tambem_explica() {
        let texto = mensagem_sem_renderizador(&[]);
        assert!(texto.contains("nenhum adaptador gráfico"));
        assert!(texto.contains("Suas fotos estão salvas"));
    }
}
