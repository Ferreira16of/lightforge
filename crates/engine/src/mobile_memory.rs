//! Orçamento de memória para celular (Android), isolado e sem dependências: só `std`, compila
//! sozinho com `rustc --test mobile_memory.rs`.
//!
//! ## Por que este arquivo existe
//!
//! Hoje `memory.rs` deriva tudo de um número só, `budget()`: 1/4 da RAM da máquina, no máximo
//! 1,5 GiB — e quando a plataforma não informa a RAM (`total_ram()` só responde em
//! Linux/macOS/FreeBSD; Windows e Android caem no `None`), o orçamento é o teto fixo de
//! 1,5 GiB. Num celular de 4 GB isso é convite para o sistema matar o app: o limite por app
//! (o que o Android tolera antes de reclamar/matar o processo) costuma ficar entre ~512 MiB
//! e ~1 GiB, bem abaixo da RAM total. Pior: as parcelas atuais não cabem no orçamento —
//! caches do engine (1/2) + decodes (1/4) + pool de GPU (1/8) + stage caches da UI (1/4) +
//! texturas da grade (1/4) somam 137,5% do orçamento, e o export em lote pode segurar mais
//! 2× o orçamento por cima (`export_share`).
//!
//! Este módulo troca o teto fixo por um envelope proporcional ao aparelho, com parcelas que
//! somam **sempre** no máximo o total (a reserva do sistema é uma parcela de verdade, não
//! sobra imaginária). O pipeline trabalha em float a 12 bytes/px, então uma foto de 24 MP
//! sozinha ocupa ~288 MiB só no plano float: em aparelho fraco, render full é um de cada
//! vez, e o orçamento precisa dizer isso em vez de fingir que cabem vários.
//!
//! ## Integração (feita na rodada 2 da frente de memória)
//!
//! 1. O módulo é declarado no `lib.rs` do engine (`pub mod mobile_memory;`).
//! 2. O host Android lê o aparelho via JNI (`ActivityManager`: `MemoryInfo.totalMem`,
//!    `getMemoryClass()`/`getLargeMemoryClass()`, `isLowRamDevice()`) e passa os números
//!    para `memory::set_mobile_memory_profile`, que chama [`orcamento_mobile`] e guarda o
//!    [`Orcamento`] vigente — o engine não chama JNI. Sem leitura (JNI falhou ou host não
//!    registrou), o caminho Android de `memory::default_budget` usa
//!    `orcamento_mobile(None, None, false)`: nunca mais o teto fixo de 1,5 GiB.
//!    `LIGHTCRAFT_MEMORY_MB` e `memory::set_budget` (override manual) continuam vencendo
//!    o total; as parcelas são reescaladas para o total manual ([`Orcamento::com_total`]).
//! 3. Parcelas ligadas em `memory.rs`: `cache_share` = `caches_engine`, limite do
//!    `work_gate` = `decodes`, pool de GPU = `pool_gpu`, `export_gate` = envelope
//!    utilizável (`total - reserva`, não mais 2× o orçamento) e o teto de vizinhos
//!    (`neighbour_share`) limitado à parcela de `decodes`.
//! 4. Na UI (`crates/ui-egui/src/render.rs`): stage caches e texturas da grade usam
//!    `memory::stage_share`/`memory::thumb_share` (parcelas `stage_caches`/
//!    `texturas_grade` no mobile; o quarto de sempre no desktop).
//! 5. `preview_max_px` por classe ligado em `memory::preview_max_px`, que
//!    `SourceLevel::Preview::max_edge` consulta (1600/2048/2560; desktop 2560).
//!    A escolha de nível (`SourceLevel::for_size`) continua no limiar de 2560:
//!    encolher o decode não pode empurrar loupe/export social para o Full.
//! 6. Threads por classe ([`ClasseAparelho::render_threads`]/
//!    [`ClasseAparelho::export_threads`]) e teto de cache em disco por espaço
//!    livre ([`teto_cache_disco_sugerido`]) ligados em `memory.rs` e nos pools.

/// 1 MiB em bytes.
pub const MIB: u64 = 1 << 20;
/// 1 GiB em bytes.
pub const GIB: u64 = 1 << 30;

/// Bytes por pixel do pipeline float (3 canais × f32). É a unidade que manda em tudo:
/// 24 MP ≈ 288 MiB só no plano float, antes de temporários.
pub const BYTES_POR_PIXEL_FLOAT: u64 = 12;

/// RAM abaixo disso não é um celular real: tratada como "não informado" (a plataforma
/// devolveu 0/lixo), nunca como um aparelho de verdade com esse tamanho.
const RAM_MINIMA_PLAUSIVEL: u64 = 256 * MIB;
/// Limite por app abaixo disso idem: nenhum `memoryClass` real é tão pequeno.
const LIMITE_MINIMO_PLAUSIVEL: u64 = 32 * MIB;
/// Tetos de sanidade contra valores absurdos (erro de leitura, unidade trocada): acima
/// disso o valor é cortado, não acreditado. Também mantêm toda a aritmética longe de
/// overflow mesmo com entrada `u64::MAX`.
const RAM_MAXIMA_PLAUSIVEL: u64 = 1024 * GIB;
const LIMITE_MAXIMO_PLAUSIVEL: u64 = 256 * GIB;

/// Orçamento quando não se sabe nada do aparelho: conservador de propósito. Errar para
/// baixo só deixa o app mais lento; errar para cima faz o sistema matar o processo.
const ORCAMENTO_DESCONHECIDO: u64 = 192 * MIB;

/// Classe do aparelho para fins de orçamento. Não é marketing ("flagship"): é quanto de
/// memória o app pode segurar sem o sistema matar o processo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClasseAparelho {
    /// RAM ≤ 4 GiB, ou limite por app ≤ 512 MiB, ou `low_ram` (Android Go e afins).
    /// Ex.: celular de 4 GB com limite de 512 MiB–1 GiB — o caso que motivou este módulo.
    Fraco,
    /// RAM de 6 GiB, ou limite entre 512 MiB e 1 GiB, sem ser `low_ram`.
    Medio,
    /// RAM ≥ 8 GiB **e** limite ≥ 1 GiB (ou limite desconhecido com RAM ≥ 8 GiB).
    /// RAM grande com limite apertado não é forte: quem manda é o limite.
    Forte,
}

impl ClasseAparelho {
    /// Piso do orçamento da classe: abaixo disso o app não funciona direito (nem um
    /// preview float + grade cabem). O piso só cede para o teto de segurança quando o
    /// limite/RAM informados são pequenos demais para ele caber com folga.
    pub fn piso_bytes(self) -> u64 {
        match self {
            ClasseAparelho::Fraco => 128 * MIB,
            ClasseAparelho::Medio => 256 * MIB,
            ClasseAparelho::Forte => 512 * MIB,
        }
    }

    /// Teto do orçamento da classe. Mesmo o forte fica abaixo dos 1,5 GiB do desktop:
    /// no celular o app divide a RAM com o sistema e com o resto, e segurar mais que
    /// isso é pedir para ser morto em segundo plano.
    pub fn teto_bytes(self) -> u64 {
        match self {
            ClasseAparelho::Fraco => 384 * MIB,
            ClasseAparelho::Medio => 768 * MIB,
            ClasseAparelho::Forte => 1280 * MIB,
        }
    }

    /// Maior lado do preview (px) sugerido para a classe. O desktop usa 2560
    /// (`SourceLevel::Preview`); a 12 B/px, um preview 2560×1707 float tem ~52 MiB e
    /// um 1600×1067 tem ~20 MiB — no fraco, essa diferença é a grade inteira.
    pub fn preview_max_px(self) -> u32 {
        match self {
            ClasseAparelho::Fraco => 1600,
            ClasseAparelho::Medio => 2048,
            ClasseAparelho::Forte => 2560,
        }
    }

    /// Threads de render (workers da UI, pool rayon global e pools de preview/
    /// import/faces) por classe: fraco 1, médio 2, forte 4. É teto, não meta:
    /// aparelho com menos núcleos usa menos.
    pub fn render_threads(self) -> usize {
        match self {
            ClasseAparelho::Fraco => 1,
            ClasseAparelho::Medio => 2,
            ClasseAparelho::Forte => 4,
        }
    }

    /// Fotos exportando em paralelo por classe: fraco 1, médio 2, forte 3
    /// (um a menos que render no forte: export segura decode+render+encode).
    pub fn export_threads(self) -> usize {
        match self {
            ClasseAparelho::Fraco => 1,
            ClasseAparelho::Medio => 2,
            ClasseAparelho::Forte => 3,
        }
    }

    /// Teto de renders full simultâneos por política (calor/bateria além de memória):
    /// mesmo que fotos pequenas coubessem, o fraco renderiza um de cada vez.
    fn max_renders_politica(self) -> u32 {
        match self {
            ClasseAparelho::Fraco => 1,
            ClasseAparelho::Medio => 2,
            ClasseAparelho::Forte => 4,
        }
    }

    /// Teto de fotos exportando em paralelo por política (idem, um a menos: export
    /// segura decode + render + encode ao mesmo tempo).
    fn max_export_politica(self) -> u32 {
        match self {
            ClasseAparelho::Fraco => 1,
            ClasseAparelho::Medio => 2,
            ClasseAparelho::Forte => 3,
        }
    }
}

/// Orçamento de memória do app no celular: um envelope (`total_bytes`) dividido em
/// parcelas que **sempre** somam no máximo o total. A reserva do sistema é parcela de
/// verdade: é a folga para UI, fragmentação do alocador, buffers do driver de GPU e o
/// que mais aparecer — sem ela, "caber no orçamento" não significa caber no aparelho.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Orcamento {
    /// Classe derivada do aparelho (ver [`classe_aparelho`]).
    pub classe: ClasseAparelho,
    /// Envelope total que o app se permite segurar, reserva incluída.
    pub total_bytes: u64,
    /// Caches do engine: fontes decodificadas (thumb/preview/full) e renders prontos.
    /// Substitui o `budget / 2` de `cache_share`.
    pub caches_engine: u64,
    /// Memória de trabalho de decodes/probes em andamento. Substitui o limite do
    /// `work_gate` (hoje `budget / 4`). É limite de *concorrência*, não de uma foto só:
    /// o `WorkGate` atual já deixa um holder passar sempre, mesmo maior que a parcela —
    /// é assim que um RAW de 24 MP (288 MiB float) decodifica num aparelho fraco.
    pub decodes: u64,
    /// Pool de buffers reciclados do renderer GPU. Substitui `budget / 8` em `apply`.
    pub pool_gpu: u64,
    /// Stage caches por view da UI (no desktop, `budget / 4`; aqui, parcela própria).
    pub stage_caches: u64,
    /// Texturas das miniaturas da grade (no desktop, `budget / 4`; aqui, parcela própria).
    pub texturas_grade: u64,
    /// Folga intocável: UI, catálogo, fragmentação, driver. Nenhum cache pode gastar
    /// esta parcela; ela existe para a soma das outras não encostar no limite do app.
    pub reserva_sistema: u64,
    /// Maior lado do preview (px) para a classe (ver `ClasseAparelho::preview_max_px`).
    pub preview_max_px: u32,
}

impl Orcamento {
    /// Soma de todas as parcelas. Invariante do módulo: `<= total_bytes`, sempre,
    /// para qualquer entrada (testado em varredura).
    pub fn soma_parcelas(&self) -> u64 {
        self.caches_engine
            .saturating_add(self.decodes)
            .saturating_add(self.pool_gpu)
            .saturating_add(self.stage_caches)
            .saturating_add(self.texturas_grade)
            .saturating_add(self.reserva_sistema)
    }

    /// O que os caches/trabalho podem usar de fato: o envelope sem a reserva.
    /// É o substituto do `2 * budget` do `export_gate` atual.
    pub fn utilizavel_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.reserva_sistema)
    }

    /// O mesmo orçamento reescalado para outro envelope total, mantendo classe e
    /// proporções das parcelas (soma continua == total). É o caminho do override
    /// manual (`LIGHTCRAFT_MEMORY_MB`/`set_budget`): o total manual vence o do
    /// aparelho, mas as parcelas continuam cabendo nele em vez de voltarem aos
    /// quocientes do desktop, que somam 137,5%.
    pub fn com_total(&self, total_bytes: u64) -> Orcamento {
        dividir(total_bytes, self.classe)
    }

    /// Quantos renders em resolução cheia podem rodar ao mesmo tempo para fotos de
    /// `megapixels` MP, sem estourar a parcela de trabalho. Custo estimado por render:
    /// plano float (12 B/px) + metade de temporários do pipeline. Nunca menos que 1
    /// (uma foto sempre renderiza, evictando cache se precisar) e nunca mais que o
    /// teto de política da classe.
    pub fn max_renders_full_simultaneos(&self, megapixels: u32) -> u32 {
        // Quem financia render full: a parcela de decodes + metade dos caches do
        // engine (a outra metade guarda preview/grade que o usuário está vendo).
        let disponivel = self.decodes.saturating_add(self.caches_engine / 2);
        let custo = custo_foto_float(megapixels, 3, 2);
        let cabem = disponivel / custo.max(1);
        let cabem = u32::try_from(cabem).unwrap_or(u32::MAX);
        cabem.clamp(1, self.classe.max_renders_politica())
    }

    /// Quantas fotos podem exportar em paralelo para fotos de `megapixels` MP.
    /// Export segura decode + render + encode: custo estimado de 2× o plano float.
    /// Financia com o envelope utilizável inteiro (durante o lote, cache evicta) —
    /// nunca os 2× o orçamento que o `export_gate` atual permite. Mínimo 1, teto de
    /// política da classe.
    pub fn max_fotos_export_paralelo(&self, megapixels: u32) -> u32 {
        let custo = custo_foto_float(megapixels, 2, 1);
        let cabem = self.utilizavel_bytes() / custo.max(1);
        let cabem = u32::try_from(cabem).unwrap_or(u32::MAX);
        cabem.clamp(1, self.classe.max_export_politica())
    }
}

/// Custo estimado de uma foto de `megapixels` MP no pipeline float, multiplicado por
/// `num/den` (temporários). Saturante: `megapixels` absurdo não estoura nem dá panic.
fn custo_foto_float(megapixels: u32, num: u64, den: u64) -> u64 {
    let pixels = u64::from(megapixels.max(1)).saturating_mul(1_000_000);
    let plano = pixels.saturating_mul(BYTES_POR_PIXEL_FLOAT);
    // u128 no meio para a multiplicação não saturar antes da divisão em valores grandes.
    let custo = (u128::from(plano) * u128::from(num)) / u128::from(den.max(1));
    u64::try_from(custo).unwrap_or(u64::MAX)
}

/// `num/den` de `valor`, sem overflow para qualquer `u64` (meio em u128).
fn fracao(valor: u64, num: u64, den: u64) -> u64 {
    let r = (u128::from(valor) * u128::from(num)) / u128::from(den.max(1));
    u64::try_from(r).unwrap_or(u64::MAX)
}

/// Saneia um valor informado pela plataforma: `None`, zero ou implausivelmente pequeno
/// viram "não informado"; absurdo de grande é cortado no teto de sanidade.
fn sanear(valor: Option<u64>, minimo: u64, maximo: u64) -> Option<u64> {
    match valor {
        Some(v) if v >= minimo => Some(v.min(maximo)),
        _ => None,
    }
}

/// Classe do aparelho a partir do que a plataforma informa:
///
/// - `ram_total_bytes`: RAM física total (ex.: `MemoryInfo.totalMem` no Android).
/// - `limite_por_app_bytes`: quanto o sistema tolera o app segurar (ex.:
///   `getMemoryClass()`/`getLargeMemoryClass()`, convertidos de MB). É o número que
///   mais importa: RAM grande com limite apertado continua sendo aparelho fraco.
/// - `low_ram`: `isLowRamDevice()` — força `Fraco` independente do resto.
///
/// Limiares: fraco = RAM ≤ 4 GiB ou limite ≤ 512 MiB; forte = RAM ≥ 8 GiB e limite
/// ≥ 1 GiB (ou limite desconhecido); o resto é médio. Sem informação nenhuma, fraco:
/// na dúvida, o orçamento erra para baixo.
pub fn classe_aparelho(
    ram_total_bytes: Option<u64>,
    limite_por_app_bytes: Option<u64>,
    low_ram: bool,
) -> ClasseAparelho {
    if low_ram {
        return ClasseAparelho::Fraco;
    }
    let ram = sanear(ram_total_bytes, RAM_MINIMA_PLAUSIVEL, RAM_MAXIMA_PLAUSIVEL);
    let limite = sanear(
        limite_por_app_bytes,
        LIMITE_MINIMO_PLAUSIVEL,
        LIMITE_MAXIMO_PLAUSIVEL,
    );
    let fraco = match (ram, limite) {
        (None, None) => true,
        _ => ram.is_some_and(|r| r <= 4 * GIB) || limite.is_some_and(|l| l <= 512 * MIB),
    };
    if fraco {
        return ClasseAparelho::Fraco;
    }
    let forte = ram.is_some_and(|r| r >= 8 * GIB)
        && limite.is_none_or(|l| l >= GIB);
    if forte {
        ClasseAparelho::Forte
    } else {
        ClasseAparelho::Medio
    }
}

/// Orçamento de memória do app neste aparelho. Substitui o teto fixo de 1,5 GiB do
/// caminho sem informação de RAM:
///
/// - Com limite por app conhecido: envelope de 70% do limite (os outros 30% são do
///   sistema/UI fora do nosso controle), cortado no teto da classe. Um aparelho de
///   4 GB com limite de 512 MiB recebe ~358 MiB; com limite de 1 GiB, o teto do fraco
///   (384 MiB) — nunca 1,5 GiB.
/// - Sem limite, com RAM conhecida: 1/8 da RAM (fração conservadora; o desktop usa
///   1/4, mas no celular o app não é dono da máquina), cortado no teto da classe.
/// - Sem nada: 192 MiB fixos e conservadores.
/// - `low_ram`: mais 1/4 de desconto sobre o valor bruto, antes do piso/teto.
///
/// O resultado respeita piso e teto da classe, com uma exceção deliberada: o teto de
/// segurança (80% do limite, ou 1/4 da RAM quando só há RAM) vence o piso. Se a
/// plataforma disser que o limite é minúsculo, acreditar nela e encolher é melhor que
/// respeitar o piso e ser morto pelo sistema.
pub fn orcamento_mobile(
    ram_total_bytes: Option<u64>,
    limite_por_app_bytes: Option<u64>,
    low_ram: bool,
) -> Orcamento {
    let classe = classe_aparelho(ram_total_bytes, limite_por_app_bytes, low_ram);
    let ram = sanear(ram_total_bytes, RAM_MINIMA_PLAUSIVEL, RAM_MAXIMA_PLAUSIVEL);
    let limite = sanear(
        limite_por_app_bytes,
        LIMITE_MINIMO_PLAUSIVEL,
        LIMITE_MAXIMO_PLAUSIVEL,
    );

    let bruto = match (limite, ram) {
        // Limite conhecido manda: é ele que o sistema cobra.
        (Some(l), _) => fracao(l, 70, 100),
        (None, Some(r)) => r / 8,
        (None, None) => ORCAMENTO_DESCONHECIDO,
    };
    let bruto = if low_ram { fracao(bruto, 3, 4) } else { bruto };

    let mut total = bruto.clamp(classe.piso_bytes(), classe.teto_bytes());
    // Teto de segurança: nunca encostar no limite que o sistema impõe (nem numa fração
    // grande da RAM quando o limite é desconhecido), mesmo que o piso peça mais.
    if let Some(l) = limite {
        total = total.min(fracao(l, 80, 100));
    } else if let Some(r) = ram {
        total = total.min(r / 4);
    }

    dividir(total, classe)
}

/// Divide um envelope `total` nas parcelas da classe. Parcelas proporcionais; a reserva
/// fica com o resto (inclui o arredondamento), o que garante soma == total, nunca acima.
/// Comparado ao desktop (caches 1/2 + decodes 1/4 + GPU 1/8 + stage 1/4 + grade 1/4 =
/// 137,5%), aqui stage/grade encolhem e a reserva aparece como parcela explícita.
fn dividir(total: u64, classe: ClasseAparelho) -> Orcamento {
    let caches_engine = fracao(total, 34, 100);
    let decodes = fracao(total, 20, 100);
    let pool_gpu = fracao(total, 8, 100);
    let stage_caches = fracao(total, 10, 100);
    let texturas_grade = fracao(total, 10, 100);
    let reserva_sistema = total
        .saturating_sub(caches_engine)
        .saturating_sub(decodes)
        .saturating_sub(pool_gpu)
        .saturating_sub(stage_caches)
        .saturating_sub(texturas_grade);
    Orcamento {
        classe,
        total_bytes: total,
        caches_engine,
        decodes,
        pool_gpu,
        stage_caches,
        texturas_grade,
        reserva_sistema,
        preview_max_px: classe.preview_max_px(),
    }
}

/// Teto sugerido para o cache em disco (previews/miniaturas persistidos), a partir do
/// espaço livre. Disco de celular é compartilhado e enche sem avisar: o cache fica com
/// uma fração pequena do livre, com teto por classe, e nunca passa do próprio livre.
/// Sem saber o livre (`None`), um valor conservador fixo.
pub fn teto_cache_disco_sugerido(espaco_livre_bytes: Option<u64>, classe: ClasseAparelho) -> u64 {
    let (pct, teto) = match classe {
        ClasseAparelho::Fraco => (5, 512 * MIB),
        ClasseAparelho::Medio => (8, GIB),
        ClasseAparelho::Forte => (10, 2 * GIB),
    };
    match espaco_livre_bytes {
        Some(livre) => fracao(livre, pct, 100).min(teto).min(livre),
        None => 128 * MIB,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RAMs de celular realista, de 2 a 12 GiB.
    const RAMS: [u64; 6] = [2 * GIB, 3 * GIB, 4 * GIB, 6 * GIB, 8 * GIB, 12 * GIB];
    /// Limites por app realistas, do apertado ao generoso.
    const LIMITES: [Option<u64>; 5] = [
        None,
        Some(256 * MIB),
        Some(512 * MIB),
        Some(GIB),
        Some(2 * GIB),
    ];

    #[test]
    fn soma_das_parcelas_nunca_passa_do_total() {
        for ram in RAMS {
            for limite in LIMITES {
                for low_ram in [false, true] {
                    let o = orcamento_mobile(Some(ram), limite, low_ram);
                    assert!(
                        o.soma_parcelas() <= o.total_bytes,
                        "ram={ram} limite={limite:?} low={low_ram}: soma {} > total {}",
                        o.soma_parcelas(),
                        o.total_bytes
                    );
                    // A reserva absorve o arredondamento: a soma é o total, sem buraco.
                    assert_eq!(o.soma_parcelas(), o.total_bytes);
                }
            }
        }
        // Também sem RAM informada e sem nada informado.
        for limite in LIMITES {
            let o = orcamento_mobile(None, limite, false);
            assert!(o.soma_parcelas() <= o.total_bytes);
        }
        let o = orcamento_mobile(None, None, false);
        assert!(o.soma_parcelas() <= o.total_bytes);
    }

    #[test]
    fn mais_ram_nunca_diminui_o_orcamento() {
        for limite in LIMITES {
            for low_ram in [false, true] {
                let mut anterior = 0;
                for ram in RAMS {
                    let total = orcamento_mobile(Some(ram), limite, low_ram).total_bytes;
                    assert!(
                        total >= anterior,
                        "limite={limite:?} low={low_ram}: RAM {ram} deu {total} < {anterior}"
                    );
                    anterior = total;
                }
            }
        }
    }

    #[test]
    fn maior_limite_por_app_nunca_diminui_o_orcamento() {
        let limites = [256 * MIB, 512 * MIB, 768 * MIB, GIB, 2 * GIB, 4 * GIB];
        for ram in RAMS {
            for low_ram in [false, true] {
                let mut anterior = 0;
                for limite in limites {
                    let total = orcamento_mobile(Some(ram), Some(limite), low_ram).total_bytes;
                    assert!(total >= anterior, "ram={ram} limite={limite}: {total} < {anterior}");
                    anterior = total;
                }
            }
        }
    }

    #[test]
    fn piso_e_teto_da_classe_sao_respeitados() {
        // Entradas sãs (RAM de celular, limite >= 256 MiB ou desconhecido): o total
        // fica entre o piso e o teto da classe derivada.
        for ram in RAMS {
            for limite in LIMITES {
                for low_ram in [false, true] {
                    let o = orcamento_mobile(Some(ram), limite, low_ram);
                    assert!(
                        o.total_bytes >= o.classe.piso_bytes(),
                        "ram={ram} limite={limite:?} low={low_ram}: {} abaixo do piso",
                        o.total_bytes
                    );
                    assert!(
                        o.total_bytes <= o.classe.teto_bytes(),
                        "ram={ram} limite={limite:?} low={low_ram}: {} acima do teto",
                        o.total_bytes
                    );
                }
            }
        }
    }

    #[test]
    fn aparelho_de_4gb_fica_bem_abaixo_de_1_5_gib() {
        let teto_antigo = 1536 * MIB;
        for limite in LIMITES {
            for low_ram in [false, true] {
                let o = orcamento_mobile(Some(4 * GIB), limite, low_ram);
                assert_eq!(o.classe, ClasseAparelho::Fraco);
                assert!(
                    o.total_bytes <= 384 * MIB,
                    "limite={limite:?}: {} bytes",
                    o.total_bytes
                );
                assert!(o.total_bytes * 3 < teto_antigo, "nem um terço do teto antigo");
            }
        }
        // Os dois casos nomeados na tarefa: limite de 512 MiB e de 1 GiB.
        let com_512 = orcamento_mobile(Some(4 * GIB), Some(512 * MIB), false);
        assert!(com_512.total_bytes < 512 * MIB, "abaixo do próprio limite");
        let com_1g = orcamento_mobile(Some(4 * GIB), Some(GIB), false);
        assert_eq!(com_1g.total_bytes, 384 * MIB, "teto do fraco, não 1,5 GiB");
    }

    #[test]
    fn limite_apertado_manda_mesmo_com_ram_grande() {
        // 12 GiB de RAM não salvam um limite de 512 MiB: quem mata o app é o limite.
        let o = orcamento_mobile(Some(12 * GIB), Some(512 * MIB), false);
        assert_eq!(o.classe, ClasseAparelho::Fraco);
        assert!(o.total_bytes < 512 * MIB);
    }

    #[test]
    fn classe_segue_os_limiares() {
        use ClasseAparelho::*;
        assert_eq!(classe_aparelho(Some(2 * GIB), None, false), Fraco);
        assert_eq!(classe_aparelho(Some(4 * GIB), Some(GIB), false), Fraco);
        assert_eq!(classe_aparelho(Some(6 * GIB), Some(768 * MIB), false), Medio);
        assert_eq!(classe_aparelho(Some(8 * GIB), Some(768 * MIB), false), Medio);
        assert_eq!(classe_aparelho(Some(8 * GIB), Some(GIB), false), Forte);
        assert_eq!(classe_aparelho(Some(12 * GIB), None, false), Forte);
        assert_eq!(classe_aparelho(None, None, false), Fraco);
        // RAM desconhecida não vira forte só pelo limite: no máximo médio.
        assert_eq!(classe_aparelho(None, Some(2 * GIB), false), Medio);
    }

    #[test]
    fn low_ram_forca_fraco_e_encolhe_o_orcamento() {
        let normal = orcamento_mobile(Some(12 * GIB), Some(2 * GIB), false);
        let low = orcamento_mobile(Some(12 * GIB), Some(2 * GIB), true);
        assert_eq!(low.classe, ClasseAparelho::Fraco);
        assert!(low.total_bytes < normal.total_bytes);
        assert!(low.total_bytes <= ClasseAparelho::Fraco.teto_bytes());
    }

    #[test]
    fn sem_informacao_o_orcamento_e_conservador() {
        let o = orcamento_mobile(None, None, false);
        assert_eq!(o.classe, ClasseAparelho::Fraco);
        assert!(o.total_bytes <= 256 * MIB, "{} bytes", o.total_bytes);
        assert!(o.total_bytes >= ClasseAparelho::Fraco.piso_bytes());
    }

    #[test]
    fn entradas_degeneradas_sem_panic_nem_overflow() {
        let casos: [(Option<u64>, Option<u64>); 10] = [
            (Some(0), Some(0)),
            (Some(0), None),
            (None, Some(0)),
            (Some(1), Some(1)),
            (Some(u64::MAX), Some(u64::MAX)),
            (Some(u64::MAX), None),
            (None, Some(u64::MAX)),
            (Some(4 * GIB), Some(u64::MAX)),
            (Some(u64::MAX), Some(512 * MIB)),
            (Some(300 * MIB), Some(40 * MIB)),
        ];
        for (ram, limite) in casos {
            for low_ram in [false, true] {
                let o = orcamento_mobile(ram, limite, low_ram);
                assert!(o.soma_parcelas() <= o.total_bytes, "ram={ram:?} limite={limite:?}");
                // Nem a entrada mais absurda passa do teto da classe mais forte.
                assert!(o.total_bytes <= ClasseAparelho::Forte.teto_bytes());
                assert!(o.max_renders_full_simultaneos(24) >= 1);
                assert!(o.max_fotos_export_paralelo(24) >= 1);
            }
        }
    }

    #[test]
    fn teto_de_seguranca_vence_o_piso_com_limite_minusculo() {
        // Limite de 64 MiB (plausível o bastante para acreditar, pequeno demais para o
        // piso do fraco): o orçamento encolhe para caber com folga, não estoura.
        let o = orcamento_mobile(Some(4 * GIB), Some(64 * MIB), false);
        assert!(o.total_bytes <= 64 * MIB);
        assert!(o.soma_parcelas() <= o.total_bytes);
    }

    #[test]
    fn parcelas_tipicas_sao_positivas_e_reserva_e_real() {
        let o = orcamento_mobile(Some(4 * GIB), Some(512 * MIB), false);
        assert!(o.caches_engine > 0 && o.decodes > 0 && o.pool_gpu > 0);
        assert!(o.stage_caches > 0 && o.texturas_grade > 0);
        // Reserva de pelo menos 10% do envelope: folga de verdade, não troco.
        assert!(o.reserva_sistema * 10 >= o.total_bytes);
        assert!(o.utilizavel_bytes() < o.total_bytes);
    }

    #[test]
    fn preview_max_px_por_classe() {
        assert_eq!(orcamento_mobile(Some(4 * GIB), Some(512 * MIB), false).preview_max_px, 1600);
        assert_eq!(orcamento_mobile(Some(6 * GIB), Some(768 * MIB), false).preview_max_px, 2048);
        assert_eq!(orcamento_mobile(Some(12 * GIB), Some(2 * GIB), false).preview_max_px, 2560);
    }

    #[test]
    fn renders_full_e_export_respeitam_o_aparelho() {
        let fraco = orcamento_mobile(Some(4 * GIB), Some(512 * MIB), false);
        let medio = orcamento_mobile(Some(6 * GIB), Some(768 * MIB), false);
        let forte = orcamento_mobile(Some(12 * GIB), Some(2 * GIB), false);
        // 24 MP a 12 B/px: no fraco é um render/export de cada vez, sem discussão.
        assert_eq!(fraco.max_renders_full_simultaneos(24), 1);
        assert_eq!(fraco.max_fotos_export_paralelo(24), 1);
        // Aparelho melhor nunca permite menos que o pior, para o mesmo tamanho.
        for mp in [2, 12, 24, 45, 100] {
            assert!(medio.max_renders_full_simultaneos(mp) >= fraco.max_renders_full_simultaneos(mp));
            assert!(forte.max_renders_full_simultaneos(mp) >= medio.max_renders_full_simultaneos(mp));
            assert!(medio.max_fotos_export_paralelo(mp) >= fraco.max_fotos_export_paralelo(mp));
            assert!(forte.max_fotos_export_paralelo(mp) >= medio.max_fotos_export_paralelo(mp));
        }
        // Foto pequena no forte aproveita o paralelismo; foto gigante volta a 1.
        assert!(forte.max_fotos_export_paralelo(12) >= 2);
        assert_eq!(forte.max_renders_full_simultaneos(200), 1);
        // Degenerados: 0 MP e MP absurdo não dão panic nem zero.
        assert!(fraco.max_renders_full_simultaneos(0) >= 1);
        assert_eq!(forte.max_fotos_export_paralelo(u32::MAX), 1);
    }

    #[test]
    fn cache_em_disco_respeita_livre_e_teto_da_classe() {
        use ClasseAparelho::*;
        assert_eq!(teto_cache_disco_sugerido(Some(0), Forte), 0);
        assert!(teto_cache_disco_sugerido(None, Fraco) <= 256 * MIB);
        for classe in [Fraco, Medio, Forte] {
            let mut anterior = 0;
            for livre in [GIB, 4 * GIB, 16 * GIB, 64 * GIB, 512 * GIB] {
                let teto = teto_cache_disco_sugerido(Some(livre), classe);
                assert!(teto <= livre, "cache maior que o espaço livre");
                assert!(teto >= anterior, "mais espaço livre, teto menor?");
                anterior = teto;
            }
        }
        // Com disco sobrando, manda o teto da classe.
        assert_eq!(teto_cache_disco_sugerido(Some(512 * GIB), Fraco), 512 * MIB);
        assert_eq!(teto_cache_disco_sugerido(Some(512 * GIB), Forte), 2 * GIB);
        // Entrada absurda não estoura.
        assert!(teto_cache_disco_sugerido(Some(u64::MAX), Forte) <= 2 * GIB);
    }

    #[test]
    fn com_total_reescala_parcelas_sem_estourar_o_envelope() {
        // Override manual maior e menor que o do aparelho: classe fica, soma fecha.
        let base = orcamento_mobile(Some(4 * GIB), Some(512 * MIB), false);
        for total in [64 * MIB, 192 * MIB, 512 * MIB, GIB] {
            let o = base.com_total(total);
            assert_eq!(o.classe, ClasseAparelho::Fraco);
            assert_eq!(o.total_bytes, total);
            assert_eq!(o.soma_parcelas(), total, "parcelas somam o envelope manual");
            assert!(o.utilizavel_bytes() < total, "reserva continua existindo");
            assert_eq!(o.preview_max_px, base.preview_max_px);
        }
        // Reescalar para o próprio total devolve o mesmo orçamento.
        assert_eq!(base.com_total(base.total_bytes), base);
    }

    #[test]
    fn com_total_maior_da_parcelas_maiores() {
        let base = orcamento_mobile(Some(6 * GIB), Some(768 * MIB), false);
        let menor = base.com_total(256 * MIB);
        let maior = base.com_total(768 * MIB);
        assert!(maior.caches_engine > menor.caches_engine);
        assert!(maior.decodes > menor.decodes);
        assert!(maior.pool_gpu > menor.pool_gpu);
        assert!(maior.stage_caches > menor.stage_caches);
        assert!(maior.texturas_grade > menor.texturas_grade);
    }
    #[test]
    fn threads_por_classe_render_e_export() {
        use ClasseAparelho::*;
        assert_eq!((Fraco.render_threads(), Fraco.export_threads()), (1, 1));
        assert_eq!((Medio.render_threads(), Medio.export_threads()), (2, 2));
        assert_eq!((Forte.render_threads(), Forte.export_threads()), (4, 3));
        // Export nunca passa de render; classe melhor nunca tem menos threads.
        for classe in [Fraco, Medio, Forte] {
            assert!(classe.export_threads() <= classe.render_threads());
            assert!(classe.render_threads() >= 1);
        }
    }
}
