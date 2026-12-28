//! Biblioteca copy-in do Lightforge Android (v1): núcleo puro, sem Android.
//!
//! Regras que este módulo garante e que os testes provam sem aparelho:
//!
//! - **Nunca silenciar import/drop.** Toda entrada (picker, share intent,
//!   "Abrir com") vira sucesso, duplicado ou [`ErroBiblioteca`] com mensagem
//!   pt-BR acionável — é a correção do bug do JPG arrastado do relatório
//!   (drop sem caminho retornava sem mensagem nenhuma).
//! - **Copy-in por hash.** O original é copiado para o sandbox do app em
//!   `originais/<2 hex>/<sha256>.<ext>`; importar a mesma foto de novo é
//!   duplicado detectado, não cópia nova. Escrita atômica (tmp + fsync +
//!   rename): processo morto no meio não deixa foto pela metade na biblioteca.
//! - **Sem permissão ampla.** Este módulo não conhece `READ_MEDIA_IMAGES`;
//!   quem entrega bytes é a ponte (photo picker / intent / MediaStore).
//! - **Compartilhar sem GPS por padrão.** [`OpcoesCompartilhamento::default`]
//!   remove localização e [`verificar_sem_localizacao`] é a segunda linha de
//!   defesa: arquivo com GPS detectado (ou formato que não dá para verificar)
//!   não sai para galeria/share — vira erro acionável, nunca vazamento mudo.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// Nome temporário único entre threads/processos: sequência atômica + pid.
/// Nunca reutilizar nome fixo (imports simultâneos se sobrescreviam).
pub fn nome_temporario_unico(prefixo: &str, extensao: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    if extensao.is_empty() {
        format!("{prefixo}-{}-{seq}", std::process::id())
    } else {
        format!("{prefixo}-{}-{seq}.{extensao}", std::process::id())
    }
}

/// fsync do diretório: rename sem isto pode sumir num corte de energia.
pub fn sincronizar_diretorio(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        File::open(dir)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}

/// Limpeza de `.part` órfãos (processo morto no meio). Só chamar na
/// abertura, antes de qualquer trabalho novo começar.
pub fn limpar_part_orfaos(dir: &Path) -> usize {
    let mut removidos = 0;
    if let Ok(entradas) = std::fs::read_dir(dir) {
        for entrada in entradas.flatten() {
            let caminho = entrada.path();
            if caminho.extension().is_some_and(|e| e == "part")
                && std::fs::remove_file(&caminho).is_ok()
            {
                removidos += 1;
            }
        }
    }
    removidos
}

/// Extensões que a importação aceita. Espelha `lightcraft_engine::import::EXTENSIONS`
/// (o host não depende do engine neste módulo para continuar testável no host;
/// se o engine ganhar formato, esta lista ganha junto).
pub const EXTENSOES_SUPORTADAS: &[&str] = &[
    "jpg", "jpeg", "png", "tif", "tiff", "webp", "dng", "cr2", "cr3", "nef", "nrw", "arw", "sr2",
    "srf", "raf", "orf", "ori", "rw2", "rwl", "raw", "pef", "srw", "psd", "psb", "jxl", "gif",
    "bmp", "heic", "heif", "avif", "iiq", "crw", "mrw", "x3f", "kdc", "mos", "erf", "3fr", "fff",
    "mef",
];

/// Pasta pública de exportação na galeria (MediaStore `RELATIVE_PATH`).
pub const PASTA_GALERIA: &str = "Pictures/Lightforge";

/// Erro de biblioteca com mensagem pt-BR e próxima ação. Nenhuma falha de
/// import/export/share pode terminar sem um destes na tela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroBiblioteca {
    /// Intent/drop chegou sem nenhuma URI (o bug do JPG arrastado).
    SemFoto,
    /// Usuário fechou o seletor sem escolher — não é falha, mas também não é silêncio.
    Cancelado,
    /// URI que não dá para abrir aqui (http, esquema desconhecido, malformada).
    UriInvalida(String),
    /// Formato fora da lista suportada (extensão ou MIME).
    FormatoNaoSuportado(String),
    /// Arquivo de zero bytes.
    ArquivoVazio(String),
    /// Sem espaço no aparelho.
    SemEspaco,
    /// O outro app negou a leitura (permissão da URI expirou/revogada).
    LeituraNegada(String),
    /// O arquivo sumiu entre escolher e copiar (nuvem, SD removido...).
    ArquivoSumiu(String),
    /// GPS detectado num arquivo que ia ser compartilhado/exportado.
    LocalizacaoPresente,
    /// Numero de serie da camera/lente detectado numa copia de compartilhamento.
    SeriePresente,
    /// Formato cuja localização não dá para verificar antes de compartilhar.
    LocalizacaoNaoVerificavel(String),
    /// Ponte com o Android indisponível (Activity ainda não pronta etc.).
    PonteIndisponivel,
    /// Android antigo pediu permissão para salvar na galeria.
    AguardandoPermissaoGaleria(String),
    /// Nenhum app no aparelho aceita receber a foto compartilhada.
    SemAppParaCompartilhar(String),
    /// Falha de E/S genérica, com o detalhe técnico para diagnóstico.
    Io(String),
}

impl ErroBiblioteca {
    /// O que aconteceu, em pt-BR direto.
    pub fn mensagem(&self) -> String {
        match self {
            Self::SemFoto => "Nenhuma foto chegou ao Lightforge.".into(),
            Self::Cancelado => "Importação cancelada — nenhuma foto foi escolhida.".into(),
            Self::UriInvalida(u) => format!("Não consigo abrir este item: {u}"),
            Self::FormatoNaoSuportado(f) => {
                format!("Formato ainda não suportado pelo Lightforge: {f}")
            }
            Self::ArquivoVazio(n) => format!("“{n}” está vazio (0 bytes) e não foi importado."),
            Self::SemEspaco => "Sem espaço livre no aparelho para guardar a foto.".into(),
            Self::LeituraNegada(n) => {
                format!("O outro app não deixou ler “{n}” (permissão expirada ou revogada).")
            }
            Self::ArquivoSumiu(n) => {
                format!("“{n}” sumiu antes de copiar (nuvem, cartão removido ou arquivo apagado).")
            }
            Self::LocalizacaoPresente => {
                "Esta cópia ainda tem a localização (GPS) da foto e não foi compartilhada.".into()
            }
            Self::SeriePresente => {
                "Esta cópia ainda tem o número de série da câmera/lente e não foi compartilhada.".into()
            }
            Self::LocalizacaoNaoVerificavel(f) => format!(
                "Não dá para confirmar que este {f} está sem localização, então ele não foi compartilhado."
            ),
            Self::PonteIndisponivel => {
                "A parte do Android do Lightforge ainda não está pronta.".into()
            }
            Self::AguardandoPermissaoGaleria(n) => {
                format!("Para salvar “{n}” na galeria, o Android antigo pede permissão.")
            }
            Self::SemAppParaCompartilhar(n) => {
                format!("Nenhum app deste aparelho aceita receber “{n}”.")
            }
            Self::Io(d) => format!("Falha ao copiar a foto: {d}"),
        }
    }

    /// O próximo passo concreto para o usuário.
    pub fn acao(&self) -> &'static str {
        match self {
            Self::SemFoto => "Toque em Importar da galeria e escolha a foto, ou compartilhe a foto de novo pelo outro app.",
            Self::Cancelado => "Toque em Importar da galeria quando quiser escolher.",
            Self::UriInvalida(_) => "Baixe a foto para o aparelho e importe pela galeria, ou compartilhe o arquivo (não o link).",
            Self::FormatoNaoSuportado(_) => "Converta para JPEG, PNG, DNG ou outro formato suportado e tente de novo.",
            Self::ArquivoVazio(_) => "Confira se a foto abre no outro app e compartilhe de novo.",
            Self::SemEspaco => "Apague arquivos ou fotos antigas e tente de novo — nada foi importado pela metade.",
            Self::LeituraNegada(_) => "Compartilhe a foto de novo pelo outro app, ou importe pela galeria.",
            Self::ArquivoSumiu(_) => "Baixe a foto para o aparelho (não só na nuvem) e importe de novo.",
            Self::LocalizacaoPresente => "Exporte a foto editada pelo Lightforge: a cópia de compartilhamento sai sem GPS por padrão.",
            Self::SeriePresente => "Exporte a foto editada pelo Lightforge: a cópia de compartilhamento sai sem número de série por padrão.",
            Self::LocalizacaoNaoVerificavel(_) => "Exporte como JPEG pelo Lightforge para compartilhar sem localização.",
            Self::PonteIndisponivel => "Feche e abra o Lightforge de novo; se continuar, reinicie o aparelho.",
            Self::AguardandoPermissaoGaleria(_) => "Toque em Permitir na janela do Android; a foto é salva em seguida.",
            Self::SemAppParaCompartilhar(_) => "Salve na galeria pelo Lightforge e compartilhe de lá.",
            Self::Io(_) => "Tente de novo; se continuar, feche e abra o Lightforge.",
        }
    }

    /// Mensagem completa para a tela: o que houve + o que fazer.
    pub fn texto(&self) -> String {
        format!("{} {}", self.mensagem(), self.acao())
    }

    /// Traduz o código de erro que a camada Java devolve (a ponte nunca
    /// inventa texto: código estável aqui, pt-BR aqui).
    pub fn de_codigo_java(codigo: &str, detalhe: &str) -> Self {
        let nome = if detalhe.is_empty() { "a foto".to_string() } else { detalhe.to_string() };
        match codigo {
            "sem-foto" => Self::SemFoto,
            "cancelado" => Self::Cancelado,
            "leitura-negada" => Self::LeituraNegada(nome),
            "arquivo-sumiu" => Self::ArquivoSumiu(nome),
            "sem-espaco" => Self::SemEspaco,
            "ponte-indisponivel" => Self::PonteIndisponivel,
            "aguardando-permissao" => Self::AguardandoPermissaoGaleria(nome),
            "sem-app" => Self::SemAppParaCompartilhar(nome),
            outro => Self::Io(format!("{outro}: {detalhe}")),
        }
    }

    fn de_io(erro: &io::Error, nome: &str) -> Self {
        match erro.kind() {
            io::ErrorKind::StorageFull => Self::SemEspaco,
            io::ErrorKind::PermissionDenied => Self::LeituraNegada(nome.to_string()),
            io::ErrorKind::NotFound => Self::ArquivoSumiu(nome.to_string()),
            _ => Self::Io(erro.to_string()),
        }
    }
}

/// MIME conhecido de uma extensão suportada (para intent/MediaStore).
pub fn mime_de_extensao(ext: &str) -> Option<&'static str> {
    Some(match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "tif" | "tiff" => "image/tiff",
        "webp" => "image/webp",
        "dng" => "image/x-adobe-dng",
        "cr2" => "image/x-canon-cr2",
        "cr3" => "image/x-canon-cr3",
        "nef" => "image/x-nikon-nef",
        "nrw" => "image/x-nikon-nrw",
        "arw" | "sr2" | "srf" => "image/x-sony-arw",
        "raf" => "image/x-fuji-raf",
        "orf" | "ori" => "image/x-olympus-orf",
        "rw2" => "image/x-panasonic-rw2",
        "pef" => "image/x-pentax-pef",
        "srw" => "image/x-samsung-srw",
        "psd" | "psb" => "image/vnd.adobe.photoshop",
        "jxl" => "image/jxl",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "avif" => "image/avif",
        _ => return None,
    })
}

/// Extensão suportada de um MIME (`image/jpeg; charset=...` inclusive).
/// RAW genérico (`image/x-raw` etc.) não resolve: sem extensão não há como
/// saber o formato — quem chama cai para o nome do arquivo ou erro acionável.
pub fn extensao_de_mime(mime: &str) -> Option<&'static str> {
    let base = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    Some(match base.as_str() {
        "image/jpeg" | "image/jpg" | "image/pjpeg" => "jpg",
        "image/png" => "png",
        "image/tiff" => "tif",
        "image/webp" => "webp",
        "image/x-adobe-dng" | "image/dng" => "dng",
        "image/x-canon-cr2" => "cr2",
        "image/x-canon-cr3" => "cr3",
        "image/x-nikon-nef" => "nef",
        "image/x-nikon-nrw" => "nrw",
        "image/x-sony-arw" => "arw",
        "image/x-fuji-raf" => "raf",
        "image/x-olympus-orf" => "orf",
        "image/x-panasonic-rw2" => "rw2",
        "image/x-pentax-pef" => "pef",
        "image/x-samsung-srw" => "srw",
        "image/vnd.adobe.photoshop" => "psd",
        "image/jxl" => "jxl",
        "image/gif" => "gif",
        "image/bmp" | "image/x-ms-bmp" => "bmp",
        "image/heic" => "heic",
        "image/heif" => "heif",
        "image/avif" => "avif",
        _ => return None,
    })
}

fn extensao_do_nome(nome: &str) -> Option<String> {
    let base = nome.rsplit(['/', '\\']).next().unwrap_or(nome);
    let (_, ext) = base.rsplit_once('.')?;
    let ext = ext.trim().to_ascii_lowercase();
    EXTENSOES_SUPORTADAS.contains(&ext.as_str()).then_some(ext)
}

/// Decide a extensão final da cópia: nome manda (RAW costuma vir com MIME
/// genérico), MIME é o reserva (picker devolve nome sem extensão às vezes).
/// Nenhum dos dois resolve → erro acionável, nunca chute silencioso.
pub fn resolver_extensao(nome: &str, mime: Option<&str>) -> Result<String, ErroBiblioteca> {
    if let Some(ext) = extensao_do_nome(nome) {
        return Ok(ext);
    }
    if let Some(ext) = mime.and_then(extensao_de_mime) {
        return Ok(ext.to_string());
    }
    let descrito = match mime {
        Some(m) if !m.trim().is_empty() => format!("{nome} ({m})"),
        _ => nome.to_string(),
    };
    Err(ErroBiblioteca::FormatoNaoSuportado(descrito))
}

/// URI de entrada já analisada: esquema aceito e nome sugerido (se houver).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UriAnalisada {
    pub esquema: String,
    pub nome_sugerido: Option<String>,
}

fn decodificar_percentual(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(a), Some(b)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(a * 16 + b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Analisa uma URI vinda de intent/picker. Só `content://` e `file://` são
/// foto de verdade; link http, texto solto e esquema estranho viram erro
/// acionável (equivalente Android do drop de URL do navegador).
pub fn analisar_uri(uri: &str) -> Result<UriAnalisada, ErroBiblioteca> {
    let uri = uri.trim();
    let Some((esquema, resto)) = uri.split_once("://") else {
        return Err(ErroBiblioteca::UriInvalida(uri.to_string()));
    };
    let esquema = esquema.to_ascii_lowercase();
    if esquema != "content" && esquema != "file" {
        return Err(ErroBiblioteca::UriInvalida(uri.to_string()));
    }
    let caminho = resto.split(['?', '#']).next().unwrap_or("");
    let ultimo = caminho.rsplit('/').next().unwrap_or("");
    let nome = decodificar_percentual(ultimo);
    // Document provider devolve "image:IMG_1.jpg": o nome e depois dos dois-pontos.
    let nome = match nome.rsplit_once(':') {
        Some((_, depois)) if depois.contains('.') => depois.to_string(),
        _ => nome,
    };
    // Segmento final numérico (content://media/.../12345) não é nome de foto.
    let nome_sugerido = (!nome.is_empty()
        && !nome.bytes().all(|b| b.is_ascii_digit())
        && nome.contains('.'))
    .then_some(nome);
    Ok(UriAnalisada { esquema, nome_sugerido })
}

/// Classifica o que chegou por intent (share / Abrir com). Lista vazia,
/// texto compartilhado e tipo não-foto são erro acionável — nunca silêncio.
pub fn classificar_intent(
    acao: &str,
    tipo: Option<&str>,
    uris: &[String],
) -> Result<Vec<String>, ErroBiblioteca> {
    let completa = classificar_intent_completo(acao, tipo, uris)?;
    if completa.boas.is_empty() {
        return Err(completa.falhas.into_iter().next().unwrap_or(ErroBiblioteca::SemFoto));
    }
    Ok(completa.boas)
}

/// Classificação completa: boas **e todas** as falhas (nenhuma silenciada).
#[derive(Debug, Default)]
pub struct ClassificacaoIntent {
    pub boas: Vec<String>,
    pub falhas: Vec<ErroBiblioteca>,
}

pub fn classificar_intent_completo(
    acao: &str,
    tipo: Option<&str>,
    uris: &[String],
) -> Result<ClassificacaoIntent, ErroBiblioteca> {
    let acao = acao.trim();
    let conhecida = matches!(
        acao,
        "android.intent.action.SEND"
            | "android.intent.action.SEND_MULTIPLE"
            | "android.intent.action.VIEW"
            | "android.intent.action.EDIT"
    );
    if !conhecida {
        return Err(ErroBiblioteca::UriInvalida(format!("ação {acao}")));
    }
    if uris.is_empty() {
        return Err(ErroBiblioteca::SemFoto);
    }
    if let Some(t) = tipo.map(str::trim).filter(|t| !t.is_empty()) {
        let base = t.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        let foto = base.starts_with("image/")
            || base == "application/octet-stream"
            || extensao_de_mime(&base).is_some();
        if !foto {
            return Err(ErroBiblioteca::FormatoNaoSuportado(t.to_string()));
        }
    }
    let mut saida = ClassificacaoIntent::default();
    for uri in uris {
        match analisar_uri(uri) {
            Ok(_) => saida.boas.push(uri.clone()),
            Err(e) => saida.falhas.push(e),
        }
    }
    Ok(saida)
}

/// Foto já dentro do sandbox (ou já estava lá).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FotoImportada {
    /// Caminho da cópia no sandbox: `originais/<2 hex>/<sha256>.<ext>`.
    pub caminho: PathBuf,
    pub hash: String,
    pub bytes: u64,
    /// `true` quando a mesma foto já estava na biblioteca (nada foi copiado de novo).
    pub duplicada: bool,
    pub nome_original: String,
}

fn caminho_por_hash(dir_biblioteca: &Path, hash: &str, ext: &str) -> PathBuf {
    dir_biblioteca.join("originais").join(&hash[..2]).join(format!("{hash}.{ext}"))
}

/// Todos os originais já copiados para o sandbox (`originais/<2 hex>/<hash>.<ext>`),
/// ordenados pelo caminho. É a reconciliação da abertura: foto copiada antes
/// de o catálogo existir (ou com o processo morto entre a cópia e o registro)
/// entra na grade na próxima abertura, sem reimportar da galeria. Arquivo com
/// extensão fora da lista suportada e `.part` órfão ficam de fora — quem
/// decide o que vira foto é o catálogo do engine, não esta listagem.
pub fn listar_originais(dir_biblioteca: &Path) -> Vec<PathBuf> {
    let mut saida = Vec::new();
    let Ok(subpastas) = std::fs::read_dir(dir_biblioteca.join("originais")) else {
        return saida;
    };
    for subpasta in subpastas.flatten() {
        let Ok(arquivos) = std::fs::read_dir(subpasta.path()) else {
            continue;
        };
        for arquivo in arquivos.flatten() {
            let caminho = arquivo.path();
            let suportada = caminho
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| EXTENSOES_SUPORTADAS.contains(&e.to_ascii_lowercase().as_str()));
            if suportada && caminho.is_file() {
                saida.push(caminho);
            }
        }
    }
    saida.sort();
    saida
}

fn hash_hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Formato real pelos magic bytes (extensão/MIME mentem: foto renomeada).
/// `None` = não reconhecido aqui (RAW proprietário etc.).
pub fn detectar_formato_magic(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        Some("tif")
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp"
        && matches!(&bytes[8..12], b"heic" | b"heix" | b"hevc" | b"mif1" | b"mif2")
    {
        Some("heic")
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && &bytes[8..12] == b"avif" {
        Some("avif")
    } else {
        None
    }
}

/// Extensão final: magic manda entre formatos comuns (renomeado não passa
/// como outro formato); RAW baseado em TIFF mantém a extensão declarada.
fn extensao_real(declarada: String, cabecalho: &[u8]) -> String {
    match detectar_formato_magic(cabecalho) {
        Some(real @ ("jpg" | "png" | "webp" | "gif" | "bmp")) => real.to_string(),
        Some("tif") if matches!(declarada.as_str(), "tif" | "tiff") => "tif".into(),
        Some(real @ ("heic" | "avif")) => real.to_string(),
        _ => declarada,
    }
}

/// Importa de um leitor (bytes da ponte) copiando para o sandbox por hash.
/// Streaming: RAW grande não precisa caber na RAM. Atômico e com dedup.
pub fn importar_leitor<R: Read>(
    dir_biblioteca: &Path,
    nome: &str,
    mime: Option<&str>,
    mut leitor: R,
) -> Result<FotoImportada, ErroBiblioteca> {
    let ext = resolver_extensao(nome, mime)?;
    let dir_tmp = dir_biblioteca.join("tmp");
    std::fs::create_dir_all(&dir_tmp).map_err(|e| ErroBiblioteca::de_io(&e, nome))?;
    let tmp = dir_tmp.join(nome_temporario_unico("import", "part"));
    let resultado = copiar_hasheando(&tmp, &mut leitor, nome).and_then(|(hash, bytes, cab)| {
        let ext = extensao_real(ext, &cab);
        finalizar(dir_biblioteca, &tmp, &hash, &ext, bytes, nome)
    });
    if resultado.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    resultado
}

/// Finaliza um arquivo temporário que a ponte Java já copiou para o sandbox
/// (fluxo URI → bytes → arquivo tmp → aqui): hasheia, deduplica e move.
pub fn importar_arquivo_temporario(
    dir_biblioteca: &Path,
    tmp: &Path,
    nome: &str,
    mime: Option<&str>,
) -> Result<FotoImportada, ErroBiblioteca> {
    let ext = resolver_extensao(nome, mime).inspect_err(|_| {
        let _ = std::fs::remove_file(tmp);
    })?;
    let mut arquivo = File::open(tmp).map_err(|e| ErroBiblioteca::de_io(&e, nome))?;
    let mut hasher = Sha256::new();
    let mut bytes = 0u64;
    let mut cabecalho: Vec<u8> = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = arquivo.read(&mut buf).map_err(|e| ErroBiblioteca::de_io(&e, nome))?;
        if n == 0 {
            break;
        }
        if cabecalho.len() < 16 {
            cabecalho.extend_from_slice(&buf[..n.min(16 - cabecalho.len())]);
        }
        hasher.update(&buf[..n]);
        bytes += n as u64;
    }
    let ext = extensao_real(ext, &cabecalho);
    drop(arquivo);
    if bytes == 0 {
        let _ = std::fs::remove_file(tmp);
        return Err(ErroBiblioteca::ArquivoVazio(nome.to_string()));
    }
    let hash = hash_hex(&hasher.finalize());
    let resultado = finalizar(dir_biblioteca, tmp, &hash, &ext, bytes, nome);
    if resultado.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    resultado
}

fn copiar_hasheando<R: Read>(
    tmp: &Path,
    leitor: &mut R,
    nome: &str,
) -> Result<(String, u64, Vec<u8>), ErroBiblioteca> {
    // create_new: colisão de temporário nunca trunca o import do vizinho.
    let mut arquivo = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)
        .map_err(|e| ErroBiblioteca::de_io(&e, nome))?;
    let mut hasher = Sha256::new();
    let mut bytes = 0u64;
    let mut cabecalho: Vec<u8> = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = leitor.read(&mut buf).map_err(|e| ErroBiblioteca::de_io(&e, nome))?;
        if n == 0 {
            break;
        }
        if cabecalho.len() < 16 {
            cabecalho.extend_from_slice(&buf[..n.min(16 - cabecalho.len())]);
        }
        hasher.update(&buf[..n]);
        arquivo.write_all(&buf[..n]).map_err(|e| ErroBiblioteca::de_io(&e, nome))?;
        bytes += n as u64;
    }
    if bytes == 0 {
        return Err(ErroBiblioteca::ArquivoVazio(nome.to_string()));
    }
    arquivo.sync_all().map_err(|e| ErroBiblioteca::de_io(&e, nome))?;
    Ok((hash_hex(&hasher.finalize()), bytes, cabecalho))
}

/// O arquivo no destino confere tamanho e SHA-256 esperados? (streaming)
pub fn arquivo_confere(caminho: &Path, hash_esperado: &str, bytes_esperados: u64) -> bool {
    let Ok(mut arquivo) = File::open(caminho) else { return false };
    if arquivo.metadata().map(|m| m.len()).unwrap_or(u64::MAX) != bytes_esperados {
        return false;
    }
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        match arquivo.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    hash_hex(&hasher.finalize()) == hash_esperado
}

fn finalizar(
    dir_biblioteca: &Path,
    tmp: &Path,
    hash: &str,
    ext: &str,
    bytes: u64,
    nome: &str,
) -> Result<FotoImportada, ErroBiblioteca> {
    let destino = caminho_por_hash(dir_biblioteca, hash, ext);
    if destino.is_file() && arquivo_confere(&destino, hash, bytes) {
        // Dedup validado (tamanho + hash do que já está lá): duplicada de
        // verdade. Arquivo corrompido/truncado no destino não conta como
        // duplicada — o import novo substitui e repara.
        let _ = std::fs::remove_file(tmp);
        return Ok(FotoImportada {
            caminho: destino,
            hash: hash.to_string(),
            bytes,
            duplicada: true,
            nome_original: nome.to_string(),
        });
    }
    if let Some(pai) = destino.parent() {
        std::fs::create_dir_all(pai).map_err(|e| ErroBiblioteca::de_io(&e, nome))?;
    }
    std::fs::rename(tmp, &destino).map_err(|e| ErroBiblioteca::de_io(&e, nome))?;
    if let Some(pai) = destino.parent() {
        sincronizar_diretorio(pai).map_err(|e| ErroBiblioteca::de_io(&e, nome))?;
    }
    Ok(FotoImportada {
        caminho: destino,
        hash: hash.to_string(),
        bytes,
        duplicada: false,
        nome_original: nome.to_string(),
    })
}

/// Relatório de uma leva de importação: cada item conta, falha nenhuma some.
#[derive(Debug, Default)]
pub struct RelatorioImportacao {
    pub importadas: Vec<FotoImportada>,
    pub falhas: Vec<ErroBiblioteca>,
    pub cancelado: bool,
}

impl RelatorioImportacao {
    pub fn registrar(&mut self, resultado: Result<FotoImportada, ErroBiblioteca>) {
        match resultado {
            Ok(foto) => self.importadas.push(foto),
            Err(ErroBiblioteca::Cancelado) => self.cancelado = true,
            Err(e) => self.falhas.push(e),
        }
    }

    pub fn tem_falha(&self) -> bool {
        !self.falhas.is_empty()
    }

    /// Resumo pt-BR para a tela, com a ação da primeira falha (as demais
    /// ficam listadas em [`Self::falhas`] para a UI detalhar).
    pub fn resumo(&self) -> String {
        if self.cancelado && self.importadas.is_empty() && self.falhas.is_empty() {
            return ErroBiblioteca::Cancelado.texto();
        }
        let novas = self.importadas.iter().filter(|f| !f.duplicada).count();
        let duplicadas = self.importadas.len() - novas;
        let mut partes = Vec::new();
        if novas > 0 {
            partes.push(format!(
                "{novas} {} importada{}",
                if novas == 1 { "foto" } else { "fotos" },
                if novas == 1 { "" } else { "s" }
            ));
        }
        if duplicadas > 0 {
            partes.push(format!(
                "{duplicadas} já {} na biblioteca",
                if duplicadas == 1 { "estava" } else { "estavam" }
            ));
        }
        if !self.falhas.is_empty() {
            partes.push(format!(
                "{} {}",
                self.falhas.len(),
                if self.falhas.len() == 1 { "falhou" } else { "falharam" }
            ));
        }
        if partes.is_empty() {
            return ErroBiblioteca::SemFoto.texto();
        }
        let mut texto = partes.join(", ") + ".";
        // Todas as falhas, não só a primeira: nada silenciado.
        for falha in &self.falhas {
            texto.push(' ');
            texto.push_str(&falha.texto());
        }
        texto
    }
}

/// Opções da cópia que sai do app (galeria/share). Nasce segura: sem GPS,
/// sem série/nomes — o padrão desktop de metadados completos não vaza para cá.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpcoesCompartilhamento {
    pub remover_localizacao: bool,
    /// Numero de serie da camera/lente e nome do dono: fora por padrao
    /// (decisao Anthony 2026-12-27, compartilhar seguro).
    pub remover_serie: bool,
}

impl Default for OpcoesCompartilhamento {
    fn default() -> Self {
        Self { remover_localizacao: true, remover_serie: true }
    }
}

/// Plano de exportação para a galeria: nome seguro, MIME e pasta pública.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanoExportacao {
    pub nome: String,
    pub mime: &'static str,
    pub pasta_relativa: &'static str,
    pub opcoes: OpcoesCompartilhamento,
}

pub fn planejar_exportacao(
    nome_desejado: &str,
    ext: &str,
    opcoes: OpcoesCompartilhamento,
) -> Result<PlanoExportacao, ErroBiblioteca> {
    let ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let mime = mime_de_extensao(&ext)
        .ok_or_else(|| ErroBiblioteca::FormatoNaoSuportado(ext.clone()))?;
    Ok(PlanoExportacao {
        nome: format!("{}.{}", nome_seguro(nome_desejado), ext),
        mime,
        pasta_relativa: PASTA_GALERIA,
        opcoes,
    })
}

/// Nome de arquivo seguro para MediaStore/share: sem caminho, sem caractere
/// que quebre outro app, nunca vazio.
pub fn nome_seguro(nome: &str) -> String {
    let base = nome.rsplit(['/', '\\']).next().unwrap_or(nome);
    let sem_ext = base.rsplit_once('.').map_or(base, |(antes, _)| antes);
    let limpo: String = sem_ext
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '-' })
        .collect();
    let limpo = limpo.trim().trim_matches('-').trim().to_string();
    if limpo.is_empty() { "foto-lightforge".to_string() } else { limpo }
}

/// Segunda linha de defesa, **fail-closed**: magic bytes têm de bater com a
/// extensão, o contêiner tem de parsear inteiro (truncado = recusado, nunca
/// "não achei GPS então passa") e metadado comprimido/ilegível (zTXt/iTXt
/// comprimido, EXIF quebrado) é recusado. A cópia que sai de verdade é a de
/// [`sanitizar_copia_compartilhamento`] / re-encodada pelo engine na ponte —
/// nunca o original byte a byte.
pub fn verificar_sem_localizacao(bytes: &[u8], ext: &str) -> Result<(), ErroBiblioteca> {
    let (gps, _) = analisar_metadados(bytes, ext)?;
    if gps { Err(ErroBiblioteca::LocalizacaoPresente) } else { Ok(()) }
}

/// Compartilhar seguro completo: GPS e número de série conforme as opções
/// (ambos fora por padrão), sempre fail-closed.
pub fn verificar_compartilhamento_seguro(
    bytes: &[u8],
    ext: &str,
    opcoes: OpcoesCompartilhamento,
) -> Result<(), ErroBiblioteca> {
    let (gps, serie) = analisar_metadados(bytes, ext)?;
    if opcoes.remover_localizacao && gps {
        return Err(ErroBiblioteca::LocalizacaoPresente);
    }
    if opcoes.remover_serie && serie {
        return Err(ErroBiblioteca::SeriePresente);
    }
    Ok(())
}

fn nao_verificavel(ext: &str) -> ErroBiblioteca {
    ErroBiblioteca::LocalizacaoNaoVerificavel(ext.to_string())
}

/// (tem GPS, tem série/dono) com parse estrito do contêiner inteiro.
/// Erro = não dá para confirmar (truncado, renomeado, comprimido, quebrado).
fn analisar_metadados(bytes: &[u8], ext: &str) -> Result<(bool, bool), ErroBiblioteca> {
    let ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let familia = match ext.as_str() {
        "jpg" | "jpeg" => "jpg",
        "tif" | "tiff" => "tif",
        outra => outra,
    };
    // Renomeado não passa: PNG chamado .jpg (ou vice-versa) é recusado aqui
    // e corrigido na importação/sanitização pela magic.
    match detectar_formato_magic(bytes) {
        Some(real) if real == familia => {}
        _ => return Err(nao_verificavel(&ext)),
    }
    match familia {
        "jpg" => analisar_jpeg(bytes),
        "png" => analisar_png(bytes),
        "webp" => analisar_webp(bytes),
        "tif" => tags_tiff(bytes).ok_or_else(|| nao_verificavel(&ext)),
        _ => Err(nao_verificavel(&ext)),
    }
}

fn xmp_tem_gps(bytes: &[u8]) -> bool {
    let texto = String::from_utf8_lossy(bytes);
    texto.contains("GPSLatitude") || texto.contains("GPSLongitude")
}

fn xmp_tem_serie(bytes: &[u8]) -> bool {
    let texto = String::from_utf8_lossy(bytes);
    texto.contains("SerialNumber") || texto.contains("CameraOwnerName")
}

/// TIFF/EXIF estrito: `None` = estrutura quebrada/fora dos limites.
fn tags_tiff(tiff: &[u8]) -> Option<(bool, bool)> {
    if tiff.len() < 8 {
        return None;
    }
    let le = match &tiff[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_em = |pos: usize| -> Option<u16> {
        let b = tiff.get(pos..pos.checked_add(2)?)?;
        Some(if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    };
    let u32_em = |pos: usize| -> Option<u32> {
        let b = tiff.get(pos..pos.checked_add(4)?)?;
        Some(if le {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        })
    };
    if u16_em(2)? != 42 {
        return None;
    }
    let ifd0 = u32_em(4)? as usize;
    let ler_ifd = |inicio: usize| -> Option<Vec<(u16, u32)>> {
        let entradas = usize::from(u16_em(inicio)?);
        if entradas > 512 {
            return None;
        }
        let mut saida = Vec::with_capacity(entradas);
        for i in 0..entradas {
            let pos = inicio.checked_add(2 + i * 12)?;
            saida.push((u16_em(pos)?, u32_em(pos + 8)?));
        }
        // next-IFD tem de existir dentro do bloco.
        u32_em(inicio + 2 + entradas * 12)?;
        Some(saida)
    };
    let mut gps = false;
    let mut serie = false;
    let mut sub_exif = None;
    for (tag, valor) in ler_ifd(ifd0)? {
        match tag {
            0x8825 => {
                gps = true;
                ler_ifd(valor as usize)?; // IFD de GPS apontado tem de existir
            }
            0x8769 => sub_exif = Some(valor as usize),
            0xA431 | 0xA435 | 0xA430 => serie = true,
            _ => {}
        }
    }
    if let Some(sub) = sub_exif {
        for (tag, _) in ler_ifd(sub)? {
            if matches!(tag, 0xA431 | 0xA435 | 0xA430) {
                serie = true;
            }
        }
    }
    Some((gps, serie))
}

fn analisar_jpeg(bytes: &[u8]) -> Result<(bool, bool), ErroBiblioteca> {
    let erro = || nao_verificavel("jpg");
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err(erro());
    }
    let (mut gps, mut serie, mut viu_sof, mut viu_sos) = (false, false, false, false);
    let mut pos = 2usize;
    while pos + 4 <= bytes.len() {
        if bytes[pos] != 0xFF {
            return Err(erro());
        }
        let marcador = bytes[pos + 1];
        if marcador == 0xD9 {
            break;
        }
        if marcador == 0x01 || (0xD0..=0xD7).contains(&marcador) {
            pos += 2;
            continue;
        }
        let tamanho = usize::from(u16::from_be_bytes([bytes[pos + 2], bytes[pos + 3]]));
        if tamanho < 2 || pos + 2 + tamanho > bytes.len() {
            return Err(erro()); // segmento truncado: fail-closed
        }
        let segmento = &bytes[pos + 4..pos + 2 + tamanho];
        match marcador {
            0xE1 if segmento.starts_with(b"Exif\0\0") => {
                let (g, s) = tags_tiff(&segmento[6..]).ok_or_else(erro)?;
                gps |= g;
                serie |= s;
            }
            0xE1 | 0xFE => {
                gps |= xmp_tem_gps(segmento);
                serie |= xmp_tem_serie(segmento);
            }
            0xC0..=0xCF if !matches!(marcador, 0xC4 | 0xC8 | 0xCC) => viu_sof = true,
            0xDA => {
                viu_sos = true;
                // Scan tem de terminar exatamente no EOI final.
                if !bytes.ends_with(&[0xFF, 0xD9]) {
                    return Err(erro());
                }
                pos = bytes.len();
                break;
            }
            _ => {}
        }
        pos += 2 + tamanho;
    }
    if !viu_sof || !viu_sos {
        return Err(erro());
    }
    Ok((gps, serie))
}

fn crc32_png(dados: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in dados {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Chunks PNG estritos: (tipo, dados, faixa completa) com CRC conferido.
fn chunks_png(bytes: &[u8]) -> Result<Vec<([u8; 4], usize, usize)>, ErroBiblioteca> {
    let erro = || nao_verificavel("png");
    if bytes.len() < 8 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(erro());
    }
    let mut saida = Vec::new();
    let mut pos = 8usize;
    loop {
        if pos + 8 > bytes.len() {
            return Err(erro());
        }
        let tamanho = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let tipo: [u8; 4] = bytes[pos + 4..pos + 8].try_into().map_err(|_| erro())?;
        let fim = pos.checked_add(12 + tamanho).ok_or_else(erro)?;
        if fim > bytes.len() {
            return Err(erro()); // chunk truncado
        }
        let crc_guardado = u32::from_be_bytes([
            bytes[pos + 8 + tamanho],
            bytes[pos + 9 + tamanho],
            bytes[pos + 10 + tamanho],
            bytes[pos + 11 + tamanho],
        ]);
        if crc32_png(&bytes[pos + 4..pos + 8 + tamanho]) != crc_guardado {
            return Err(erro());
        }
        saida.push((tipo, pos + 8, tamanho));
        pos = fim;
        if &tipo == b"IEND" {
            break;
        }
    }
    if pos != bytes.len() {
        return Err(erro()); // lixo depois do IEND pode esconder metadado
    }
    Ok(saida)
}

fn analisar_png(bytes: &[u8]) -> Result<(bool, bool), ErroBiblioteca> {
    let erro = || nao_verificavel("png");
    let chunks = chunks_png(bytes)?;
    if chunks.first().map(|c| &c.0) != Some(b"IHDR")
        || !chunks.iter().any(|c| &c.0 == b"IDAT")
    {
        return Err(erro());
    }
    let (mut gps, mut serie) = (false, false);
    for (tipo, inicio, tamanho) in &chunks {
        let dados = &bytes[*inicio..inicio + tamanho];
        match tipo {
            b"eXIf" => {
                let (g, s) = tags_tiff(dados).ok_or_else(erro)?;
                gps |= g;
                serie |= s;
            }
            b"tEXt" => {
                gps |= xmp_tem_gps(dados);
                serie |= xmp_tem_serie(dados);
            }
            // Texto comprimido pode esconder XMP com GPS: não verificável.
            b"zTXt" => return Err(erro()),
            b"iTXt" => {
                // keyword\0 compression_flag compression_method ...
                let Some(zero) = dados.iter().position(|&b| b == 0) else {
                    return Err(erro());
                };
                match dados.get(zero + 1) {
                    Some(0) => {
                        gps |= xmp_tem_gps(dados);
                        serie |= xmp_tem_serie(dados);
                    }
                    _ => return Err(erro()),
                }
            }
            _ => {}
        }
    }
    Ok((gps, serie))
}

/// Chunks WebP estritos: (tipo, início dos dados, tamanho).
fn chunks_webp(bytes: &[u8]) -> Result<Vec<([u8; 4], usize, usize)>, ErroBiblioteca> {
    let erro = || nao_verificavel("webp");
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return Err(erro());
    }
    let riff = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if riff.checked_add(8) != Some(bytes.len()) {
        return Err(erro()); // truncado ou lixo no fim
    }
    let mut saida = Vec::new();
    let mut pos = 12usize;
    while pos < bytes.len() {
        if pos + 8 > bytes.len() {
            return Err(erro());
        }
        let tipo: [u8; 4] = bytes[pos..pos + 4].try_into().map_err(|_| erro())?;
        let tamanho = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
        let fim = pos.checked_add(8 + tamanho + (tamanho % 2)).ok_or_else(erro)?;
        if fim > bytes.len() {
            return Err(erro());
        }
        saida.push((tipo, pos + 8, tamanho));
        pos = fim;
    }
    Ok(saida)
}

fn analisar_webp(bytes: &[u8]) -> Result<(bool, bool), ErroBiblioteca> {
    let erro = || nao_verificavel("webp");
    let chunks = chunks_webp(bytes)?;
    if !chunks.iter().any(|c| matches!(&c.0, b"VP8 " | b"VP8L" | b"ANIM")) {
        return Err(erro());
    }
    let (mut gps, mut serie) = (false, false);
    for (tipo, inicio, tamanho) in &chunks {
        let dados = &bytes[*inicio..inicio + tamanho];
        match tipo {
            b"EXIF" => {
                let (g, s) = tags_tiff(dados).ok_or_else(erro)?;
                gps |= g;
                serie |= s;
            }
            b"XMP " => {
                gps |= xmp_tem_gps(dados);
                serie |= xmp_tem_serie(dados);
            }
            _ => {}
        }
    }
    Ok((gps, serie))
}

/// Cópia sanitizada para compartilhar/exportar: **nunca o original**.
/// JPEG perde todos os APPn/COM (EXIF, XMP, ICC, thumbnail embutida), PNG
/// perde eXIf/texto (inclusive comprimido) e WebP perde EXIF/XMP/ICCP —
/// com parse estrito: truncado/renomeado/quebrado é recusado. Formatos fora
/// daqui (TIFF/RAW/HEIC...) só saem re-encodados pelo engine na ponte;
/// sem re-encode, erro acionável. Devolve (bytes, extensão real).
pub fn sanitizar_copia_compartilhamento(
    bytes: &[u8],
    ext_declarada: &str,
    opcoes: OpcoesCompartilhamento,
) -> Result<(Vec<u8>, &'static str), ErroBiblioteca> {
    let real = detectar_formato_magic(bytes)
        .ok_or_else(|| nao_verificavel(ext_declarada))?;
    if !opcoes.remover_localizacao && !opcoes.remover_serie {
        // Mesmo sem remover: só sai se parsear inteiro e conferir.
        analisar_metadados(bytes, real)?;
        return Ok((bytes.to_vec(), real));
    }
    let saida = match real {
        "jpg" => sanitizar_jpeg(bytes)?,
        "png" => sanitizar_png(bytes)?,
        "webp" => sanitizar_webp(bytes)?,
        outro => return Err(nao_verificavel(outro)),
    };
    // Cinto e suspensório: a cópia final tem de passar na guarda.
    verificar_compartilhamento_seguro(&saida, real, opcoes)?;
    Ok((saida, real))
}

fn sanitizar_jpeg(bytes: &[u8]) -> Result<Vec<u8>, ErroBiblioteca> {
    analisar_jpeg(bytes)?; // estrito antes de mexer
    let mut saida = vec![0xFF, 0xD8];
    let mut pos = 2usize;
    while pos + 4 <= bytes.len() {
        let marcador = bytes[pos + 1];
        if marcador == 0x01 || (0xD0..=0xD7).contains(&marcador) {
            saida.extend_from_slice(&bytes[pos..pos + 2]);
            pos += 2;
            continue;
        }
        let tamanho = usize::from(u16::from_be_bytes([bytes[pos + 2], bytes[pos + 3]]));
        let fim = pos + 2 + tamanho;
        if marcador == 0xDA {
            saida.extend_from_slice(&bytes[pos..]); // SOS + scan + EOI
            return Ok(saida);
        }
        // APP0–APP15 e COM fora: EXIF/XMP/ICC/thumbnail não atravessam.
        if !(0xE0..=0xEF).contains(&marcador) && marcador != 0xFE {
            saida.extend_from_slice(&bytes[pos..fim]);
        }
        pos = fim;
    }
    Err(nao_verificavel("jpg"))
}

fn sanitizar_png(bytes: &[u8]) -> Result<Vec<u8>, ErroBiblioteca> {
    // analisar_png recusa zTXt/iTXt comprimido; aqui eles seriam só
    // removidos — remoção é segura, então parseamos os chunks direto.
    let chunks = chunks_png(bytes)?;
    if chunks.first().map(|c| &c.0) != Some(b"IHDR")
        || !chunks.iter().any(|c| &c.0 == b"IDAT")
    {
        return Err(nao_verificavel("png"));
    }
    const MANTER: &[&[u8; 4]] = &[
        b"IHDR", b"PLTE", b"tRNS", b"IDAT", b"IEND", b"gAMA", b"cHRM", b"sRGB", b"sBIT",
        b"bKGD", b"hIST", b"pHYs", b"sPLT", b"acTL", b"fcTL", b"fdAT",
    ];
    let mut saida = bytes[..8].to_vec();
    for (tipo, inicio, tamanho) in &chunks {
        if MANTER.contains(&tipo) {
            saida.extend_from_slice(&bytes[inicio - 8..inicio + tamanho + 4]);
        }
    }
    Ok(saida)
}

fn sanitizar_webp(bytes: &[u8]) -> Result<Vec<u8>, ErroBiblioteca> {
    let chunks = chunks_webp(bytes)?;
    if !chunks.iter().any(|c| matches!(&c.0, b"VP8 " | b"VP8L" | b"ANIM")) {
        return Err(nao_verificavel("webp"));
    }
    let mut corpo: Vec<u8> = Vec::new();
    for (tipo, inicio, tamanho) in &chunks {
        if matches!(tipo, b"EXIF" | b"XMP " | b"ICCP") {
            continue;
        }
        let mut dados = bytes[*inicio..inicio + tamanho].to_vec();
        if tipo == b"VP8X" && !dados.is_empty() {
            dados[0] &= !(0x20 | 0x08 | 0x04); // flags ICC/EXIF/XMP fora
        }
        corpo.extend_from_slice(tipo);
        corpo.extend_from_slice(&(*tamanho as u32).to_le_bytes());
        corpo.extend_from_slice(&dados);
        if tamanho % 2 == 1 {
            corpo.push(0);
        }
    }
    let mut saida = Vec::with_capacity(corpo.len() + 12);
    saida.extend_from_slice(b"RIFF");
    saida.extend_from_slice(&((corpo.len() + 4) as u32).to_le_bytes());
    saida.extend_from_slice(b"WEBP");
    saida.extend_from_slice(&corpo);
    Ok(saida)
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn dir_teste(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("lightforge-biblio-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn mime_e_extensao_ida_e_volta() {
        assert_eq!(mime_de_extensao("JPG"), Some("image/jpeg"));
        assert_eq!(mime_de_extensao("dng"), Some("image/x-adobe-dng"));
        assert_eq!(mime_de_extensao("xyz"), None);
        assert_eq!(extensao_de_mime("image/jpeg"), Some("jpg"));
        assert_eq!(extensao_de_mime("image/heic; charset=binary"), Some("heic"));
        assert_eq!(extensao_de_mime("text/plain"), None);
        assert_eq!(extensao_de_mime("image/x-raw"), None);
    }

    #[test]
    fn resolver_extensao_nome_manda_mime_reserva() {
        // RAW com MIME genérico: o nome resolve.
        assert_eq!(resolver_extensao("IMG_1.CR3", Some("application/octet-stream")).unwrap(), "cr3");
        // Picker sem extensão no nome: o MIME resolve.
        assert_eq!(resolver_extensao("12345", Some("image/jpeg")).unwrap(), "jpg");
        // Nenhum dos dois: erro acionável, não chute.
        let erro = resolver_extensao("documento.pdf", Some("application/pdf")).unwrap_err();
        assert!(matches!(erro, ErroBiblioteca::FormatoNaoSuportado(_)));
        assert!(erro.texto().contains("Converta"));
    }

    #[test]
    fn uri_content_e_file_ok_link_e_texto_erro_acionavel() {
        let ok = analisar_uri("content://media/external/images/media/12345").unwrap();
        assert_eq!(ok.esquema, "content");
        assert_eq!(ok.nome_sugerido, None);
        let ok = analisar_uri("content://com.android.providers.media.documents/document/image%3AIMG_1.jpg").unwrap();
        assert_eq!(ok.nome_sugerido.as_deref(), Some("IMG_1.jpg"));
        assert!(analisar_uri("file:///storage/emulated/0/DCIM/foto%20boa.jpg").is_ok());
        // O drop de URL do navegador, em forma de intent: erro com ação.
        let erro = analisar_uri("https://exemplo.com/foto.jpg").unwrap_err();
        assert!(erro.texto().contains("Baixe a foto"));
        assert!(analisar_uri("texto solto").is_err());
    }

    #[test]
    fn intent_sem_foto_nunca_silencia() {
        let erro = classificar_intent("android.intent.action.SEND", Some("text/plain"), &[])
            .unwrap_err();
        assert_eq!(erro, ErroBiblioteca::SemFoto);
        assert!(erro.texto().contains("Importar da galeria"));
        let erro = classificar_intent(
            "android.intent.action.SEND",
            Some("application/pdf"),
            &["content://x/doc.pdf".into()],
        )
        .unwrap_err();
        assert!(matches!(erro, ErroBiblioteca::FormatoNaoSuportado(_)));
        let boas = classificar_intent(
            "android.intent.action.SEND_MULTIPLE",
            Some("image/*"),
            &["content://media/1".into(), "https://exemplo.com/x.jpg".into()],
        )
        .unwrap();
        assert_eq!(boas.len(), 1, "a boa entra; a ruim é reportada por quem importa");
    }

    #[test]
    fn importar_copia_por_hash_e_deduplica() {
        let dir = dir_teste("dedup");
        let foto = importar_leitor(&dir, "IMG_1.jpg", Some("image/jpeg"), Cursor::new(b"jpeg-bytes"))
            .unwrap();
        assert!(!foto.duplicada);
        assert_eq!(std::fs::read(&foto.caminho).unwrap(), b"jpeg-bytes");
        assert!(foto.caminho.ends_with(format!("{}.jpg", foto.hash)));
        // Mesma foto, outro nome: duplicada detectada, sem cópia nova.
        let de_novo =
            importar_leitor(&dir, "copia.jpg", Some("image/jpeg"), Cursor::new(b"jpeg-bytes"))
                .unwrap();
        assert!(de_novo.duplicada);
        assert_eq!(de_novo.caminho, foto.caminho);
        // Foto diferente: hash diferente, arquivo diferente.
        let outra =
            importar_leitor(&dir, "IMG_2.jpg", None, Cursor::new(b"outros-bytes")).unwrap();
        assert_ne!(outra.hash, foto.hash);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn importar_vazio_e_formato_ruim_viram_erro_sem_deixar_lixo() {
        let dir = dir_teste("erros");
        let erro = importar_leitor(&dir, "vazia.jpg", None, Cursor::new(b"")).unwrap_err();
        assert!(matches!(erro, ErroBiblioteca::ArquivoVazio(_)));
        assert!(importar_leitor(&dir, "doc.pdf", None, Cursor::new(b"%PDF")).is_err());
        let sobras: Vec<_> = std::fs::read_dir(dir.join("tmp"))
            .map(|r| r.collect::<Vec<_>>())
            .unwrap_or_default();
        assert!(sobras.is_empty(), "tmp não pode sobrar de import que falhou");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn importar_arquivo_temporario_da_ponte() {
        let dir = dir_teste("tmp-ponte");
        let tmp = dir.join("chegou.part");
        std::fs::write(&tmp, b"dng-bytes").unwrap();
        let foto = importar_arquivo_temporario(&dir, &tmp, "IMG_9.dng", Some("image/x-adobe-dng"))
            .unwrap();
        assert!(!foto.duplicada);
        assert!(!tmp.exists(), "tmp foi movido para a biblioteca");
        assert_eq!(std::fs::read(&foto.caminho).unwrap(), b"dng-bytes");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn relatorio_conta_tudo_e_resume_em_pt_br() {
        let dir = dir_teste("relatorio");
        let mut rel = RelatorioImportacao::default();
        rel.registrar(importar_leitor(&dir, "a.jpg", None, Cursor::new(b"a")));
        rel.registrar(importar_leitor(&dir, "a2.jpg", None, Cursor::new(b"a")));
        rel.registrar(Err(ErroBiblioteca::ArquivoSumiu("b.jpg".into())));
        let resumo = rel.resumo();
        assert!(resumo.contains("1 foto importada"), "{resumo}");
        assert!(resumo.contains("1 já estava na biblioteca"), "{resumo}");
        assert!(resumo.contains("1 falhou"), "{resumo}");
        assert!(resumo.contains("Baixe a foto"), "ação da falha no resumo: {resumo}");
        let mut cancelado = RelatorioImportacao::default();
        cancelado.registrar(Err(ErroBiblioteca::Cancelado));
        assert!(cancelado.resumo().contains("cancelada"));
        assert!(RelatorioImportacao::default().resumo().contains("Nenhuma foto"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exportacao_nasce_sem_gps_na_pasta_lightforge() {
        let plano =
            planejar_exportacao("pôr do sol: praia?.jpg", "jpg", OpcoesCompartilhamento::default())
                .unwrap();
        assert_eq!(plano.pasta_relativa, "Pictures/Lightforge");
        assert_eq!(plano.mime, "image/jpeg");
        assert!(plano.opcoes.remover_localizacao, "padrão seguro: sem GPS");
        assert!(!plano.nome.contains(['/', ':', '?']));
        assert!(planejar_exportacao("x", "xyz", OpcoesCompartilhamento::default()).is_err());
        assert_eq!(nome_seguro("../../etc/passwd"), "passwd");
        assert_eq!(nome_seguro("..."), "foto-lightforge");
    }

    /// JPEG mínimo com APP1/EXIF cujo IFD0 aponta para o IFD de GPS.
    fn jpeg_com_gps() -> Vec<u8> {
        // TIFF LE: header(8) + IFD0: 1 entrada (tag 0x8825) + next(4)
        let mut tiff = b"II*\0\x08\0\0\0".to_vec();
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x8825u16.to_le_bytes());
        tiff.extend_from_slice(&4u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&26u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        // IFD de GPS de verdade no offset apontado (0 entradas + next).
        tiff.extend_from_slice(&0u16.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend_from_slice(&tiff);
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        jpeg.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
        jpeg.extend_from_slice(&app1);
        jpeg.extend_from_slice(&jpeg_minimo_sem_cabecalho());
        jpeg
    }

    /// SOF0 + SOS + scan + EOI (o mínimo que o parser estrito aceita).
    fn jpeg_minimo_sem_cabecalho() -> Vec<u8> {
        let mut v = vec![0xFF, 0xC0, 0x00, 0x0B, 8, 0, 1, 0, 1, 1, 1, 0x11, 0];
        v.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 1, 1, 0, 0, 63, 0, 0x00, 0xFF, 0xD9]);
        v
    }

    fn jpeg_com_app1(payload: &[u8]) -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        jpeg.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        jpeg.extend_from_slice(payload);
        jpeg.extend_from_slice(&jpeg_minimo_sem_cabecalho());
        jpeg
    }

    #[test]
    fn guarda_de_gps_bloqueia_e_libera() {
        assert_eq!(
            verificar_sem_localizacao(&jpeg_com_gps(), "jpg"),
            Err(ErroBiblioteca::LocalizacaoPresente)
        );
        // JPEG íntegro sem EXIF passa; truncado/sem imagem é recusado.
        let mut limpo = vec![0xFF, 0xD8];
        limpo.extend_from_slice(&jpeg_minimo_sem_cabecalho());
        assert!(verificar_sem_localizacao(&limpo, "jpg").is_ok());
        assert!(verificar_sem_localizacao(&[0xFF, 0xD8, 0xFF, 0xD9], "jpg").is_err());
        let truncado = &jpeg_com_gps()[..20];
        assert!(matches!(
            verificar_sem_localizacao(truncado, "jpg"),
            Err(ErroBiblioteca::LocalizacaoNaoVerificavel(_))
        ));
        // XMP com coordenadas também bloqueia.
        let xmp = b"<x:xmpmeta><rdf:Description exif:GPSLatitude=\"-23,32.1S\"/></x:xmpmeta>";
        assert_eq!(
            verificar_sem_localizacao(&jpeg_com_app1(xmp), "jpg"),
            Err(ErroBiblioteca::LocalizacaoPresente)
        );
        // Formato não verificável: recusa acionável, não compartilhamento no escuro.
        let erro = verificar_sem_localizacao(b"bytes", "cr3").unwrap_err();
        assert!(matches!(erro, ErroBiblioteca::LocalizacaoNaoVerificavel(_)));
        assert!(erro.texto().contains("JPEG"));
    }

    #[test]
    fn guarda_de_serie_bloqueia_compartilhamento() {
        // XMP com numero de serie: bloqueia no padrao seguro.
        let xmp = b"<rdf:Description exif:BodySerialNumber=\"123456\"/>";
        let jpeg = jpeg_com_app1(xmp);
        assert_eq!(
            verificar_compartilhamento_seguro(&jpeg, "jpg", OpcoesCompartilhamento::default()),
            Err(ErroBiblioteca::SeriePresente)
        );
        assert!(OpcoesCompartilhamento::default().remover_serie);
        assert!(ErroBiblioteca::SeriePresente.texto().contains("número de série"));
    }


    fn chunk_png(tipo: &[u8; 4], dados: &[u8]) -> Vec<u8> {
        let mut v = (dados.len() as u32).to_be_bytes().to_vec();
        v.extend_from_slice(tipo);
        v.extend_from_slice(dados);
        let mut crc_dados = tipo.to_vec();
        crc_dados.extend_from_slice(dados);
        v.extend_from_slice(&crc32_png(&crc_dados).to_be_bytes());
        v
    }

    fn png_hostil() -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend(chunk_png(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]));
        // XMP comprimido (zTXt): GPS invisível para busca em texto puro.
        png.extend(chunk_png(b"zTXt", b"XML:com.adobe.xmp\0\0\x78\x9c\x63\x60"));
        png.extend(chunk_png(b"tEXt", b"Comment\0GPSLatitude -23.5"));
        png.extend(chunk_png(b"IDAT", &[0x78, 0x9c, 0x63, 0, 0, 0, 1, 0, 1]));
        png.extend(chunk_png(b"IEND", &[]));
        png
    }

    #[test]
    fn hostil_png_comprimido_recusa_e_sanitiza() {
        let png = png_hostil();
        // Verificar: comprimido não é verificável (fail-closed).
        assert!(matches!(
            verificar_sem_localizacao(&png, "png"),
            Err(ErroBiblioteca::LocalizacaoNaoVerificavel(_))
        ));
        // Sanitizar: texto/eXIf fora, imagem fica, guarda passa.
        let (limpo, ext) =
            sanitizar_copia_compartilhamento(&png, "png", OpcoesCompartilhamento::default())
                .unwrap();
        assert_eq!(ext, "png");
        assert!(!String::from_utf8_lossy(&limpo).contains("GPSLatitude"));
        assert!(verificar_compartilhamento_seguro(&limpo, "png", Default::default()).is_ok());
        // Truncado e renomeado: recusados.
        assert!(sanitizar_copia_compartilhamento(&png[..png.len() - 5], "png", Default::default()).is_err());
        assert!(verificar_sem_localizacao(&png, "jpg").is_err());
        // Renomeado na sanitização: magic corrige a extensão real.
        let (_, ext) =
            sanitizar_copia_compartilhamento(&png, "jpg", OpcoesCompartilhamento::default())
                .unwrap();
        assert_eq!(ext, "png");
    }

    #[test]
    fn hostil_webp_exif_xmp_fora_e_truncado_recusa() {
        let mut corpo = Vec::new();
        let mut chunk = |tipo: &[u8; 4], dados: &[u8]| {
            corpo.extend_from_slice(tipo);
            corpo.extend_from_slice(&(dados.len() as u32).to_le_bytes());
            corpo.extend_from_slice(dados);
            if dados.len() % 2 == 1 { corpo.push(0); }
        };
        chunk(b"VP8X", &[0x2C, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        chunk(b"VP8L", &[0x2F, 0, 0, 0, 0]);
        chunk(b"EXIF", b"II*\0\x08\0\0\0\x01\0\x25\x88\x04\0\x01\0\0\0\x1A\0\0\0\0\0\0\0\0\0\0\0\0\0");
        chunk(b"XMP ", b"<rdf:Description exif:GPSLatitude=\"-23\"/>");
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&((corpo.len() + 4) as u32).to_le_bytes());
        webp.extend_from_slice(b"WEBP");
        webp.extend_from_slice(&corpo);
        assert_eq!(
            verificar_sem_localizacao(&webp, "webp"),
            Err(ErroBiblioteca::LocalizacaoPresente)
        );
        let (limpo, ext) =
            sanitizar_copia_compartilhamento(&webp, "webp", OpcoesCompartilhamento::default())
                .unwrap();
        assert_eq!(ext, "webp");
        assert!(!String::from_utf8_lossy(&limpo).contains("GPSLatitude"));
        assert!(verificar_compartilhamento_seguro(&limpo, "webp", Default::default()).is_ok());
        assert!(verificar_sem_localizacao(&webp[..webp.len() - 3], "webp").is_err());
    }

    #[test]
    fn hostil_jpeg_sanitizado_sem_exif_nem_serie() {
        let (limpo, _) = sanitizar_copia_compartilhamento(
            &jpeg_com_gps(),
            "jpg",
            OpcoesCompartilhamento::default(),
        )
        .unwrap();
        assert!(!limpo.windows(4).any(|w| w == b"Exif"));
        assert!(verificar_compartilhamento_seguro(&limpo, "jpg", Default::default()).is_ok());
    }

    #[test]
    fn dedup_corrompido_repara_e_imports_simultaneos_nao_colidem() {
        let dir = dir_teste("simultaneo");
        let mut cab = vec![0xFF, 0xD8, 0xFF];
        cab.extend_from_slice(&jpeg_minimo_sem_cabecalho());
        let foto = importar_leitor(&dir, "a.jpg", None, Cursor::new(cab.clone())).unwrap();
        std::fs::write(&foto.caminho, b"corrompido").unwrap();
        let reparada = importar_leitor(&dir, "a.jpg", None, Cursor::new(cab.clone())).unwrap();
        assert!(!reparada.duplicada, "corrompido não conta como duplicada");
        assert_eq!(std::fs::read(&foto.caminho).unwrap(), cab);
        // 8 imports ao mesmo tempo, conteúdos distintos: nenhum tmp colide.
        let dir2 = dir.clone();
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let d = dir2.clone();
                std::thread::spawn(move || {
                    importar_leitor(&d, &format!("f{i}.jpg"), None, Cursor::new(vec![i as u8; 4096]))
                })
            })
            .collect();
        for h in handles {
            assert!(h.join().unwrap().is_ok());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn relatorio_mostra_todas_as_falhas_e_intent_completo() {
        let mut rel = RelatorioImportacao::default();
        rel.registrar(Err(ErroBiblioteca::ArquivoSumiu("a.jpg".into())));
        rel.registrar(Err(ErroBiblioteca::SemEspaco));
        let resumo = rel.resumo();
        assert!(resumo.contains("a.jpg") && resumo.contains("Apague"), "{resumo}");
        let completa = classificar_intent_completo(
            "android.intent.action.SEND_MULTIPLE",
            Some("image/*"),
            &["content://media/1".into(), "https://x/y.jpg".into(), "lixo".into()],
        )
        .unwrap();
        assert_eq!(completa.boas.len(), 1);
        assert_eq!(completa.falhas.len(), 2, "nenhuma falha silenciada");
    }

    #[test]
    fn codigos_da_ponte_java_viram_pt_br_acionavel() {
        for codigo in [
            "sem-foto",
            "cancelado",
            "leitura-negada",
            "arquivo-sumiu",
            "sem-espaco",
            "ponte-indisponivel",
            "outro-qualquer",
        ] {
            let erro = ErroBiblioteca::de_codigo_java(codigo, "IMG_1.jpg");
            assert!(!erro.mensagem().is_empty() && !erro.acao().is_empty(), "{codigo}");
        }
        assert!(ErroBiblioteca::de_codigo_java("sem-espaco", "").texto().contains("Apague"));
    }

    #[test]
    fn listar_originais_acha_copiadas_e_ignora_lixo() {
        let dir = dir_teste("listar");
        assert!(listar_originais(&dir).is_empty(), "sem originais, lista vazia (não erro)");
        let a = importar_leitor(&dir, "IMG_1.jpg", None, Cursor::new(b"jpeg-a")).unwrap();
        let b = importar_leitor(&dir, "IMG_2.png", None, Cursor::new(b"png-b")).unwrap();
        // Lixo que não pode virar foto na reconciliação.
        let sub = a.caminho.parent().unwrap().to_path_buf();
        std::fs::write(sub.join("orfa.part"), b"x").unwrap();
        std::fs::write(sub.join("nota.txt"), b"x").unwrap();
        let lista = listar_originais(&dir);
        assert_eq!(lista.len(), 2, "{lista:?}");
        assert!(lista.contains(&a.caminho) && lista.contains(&b.caminho));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
