//! "O que isso faz?" — the embedded glossary behind the `?` beside each main develop slider.
//!
//! Plain words, no jargon without a translation: what the control moves, which way, and the
//! mistake to avoid. pt-BR is the Android default language and the text Anthony asked for;
//! English is the source text other languages fall back to until they are translated.
//! The mixer and grading bands share one entry per kind (hue/saturation/luminance), resolved
//! by [`entrada`] from the control id, so every band answers too.

/// One glossary entry: the control it explains and the explanation in both languages.
pub struct Entrada {
    pub id: &'static str,
    pub pt: &'static str,
    pub en: &'static str,
}

impl Entrada {
    /// The explanation in the current UI language (pt-BR when `pt_br`, else English).
    pub fn texto(&self, pt_br: bool) -> &'static str {
        if pt_br { self.pt } else { self.en }
    }
}

/// The main controls, in panel order. Every id here is a real develop control
/// (`lightcraft_develop::controls`), except `presetAmount`, the Presets panel's Amount.
pub static PRINCIPAIS: &[Entrada] = &[
    Entrada {
        id: "presetAmount",
        pt: "Força do preset que você acabou de aplicar. 100 é o preset inteiro, 50 é metade do caminho, 200 é o dobro. Não gostou? Baixe pra 0 ou desfaça.",
        en: "How strong the preset you just applied is. 100 is the whole preset, 50 is halfway, 200 is double. Don't like it? Take it to 0 or undo.",
    },
    Entrada {
        id: "profile.amount",
        pt: "Força do visual (perfil) escolhido. 100 é o visual inteiro; abaixo disso ele mistura com a foto original. Não mexe nos outros controles.",
        en: "How strong the chosen look (profile) is. 100 is the whole look; below that it mixes with the original photo. It does not move the other controls.",
    },
    Entrada {
        id: "wb.temp",
        pt: "Temperatura da luz: pra esquerda a foto esfria (tira o amarelo de lâmpada), pra direita esquenta (tira o azul de sombra/nublado). Em RAW o número é a temperatura da luz da cena; em JPEG o controle é relativo e 6500 é o ponto neutro, como a foto foi tirada.",
        en: "Light temperature: left cools the photo (takes lamp yellow out), right warms it (takes shade/cloudy blue out). On a raw file the number is the scene light's temperature; on a JPEG the control is relative and 6500 is the neutral point, as shot.",
    },
    Entrada {
        id: "wb.tint",
        pt: "Corrige o esverdeado ou o rosado da luz. Pra esquerda tira o rosa/magenta, pra direita tira o verde de lâmpada fluorescente. Mexa pouco: pele denuncia rápido.",
        en: "Fixes a green or pink cast in the light. Left takes magenta out, right takes fluorescent green out. Move it little: skin shows it fast.",
    },
    Entrada {
        id: "light.exposure",
        pt: "Clareia ou escurece a foto inteira, igual compensar na câmera. +1 dobra a luz. Se o céu já está branco, subir aqui piora: use Altas luzes pra baixo antes.",
        en: "Brightens or darkens the whole photo, like exposure compensation in camera. +1 doubles the light. If the sky is already white, raising this makes it worse: pull Highlights down first.",
    },
    Entrada {
        id: "light.contrast",
        pt: "Distância entre claro e escuro. Pra cima a foto ganha força e os pretos fecham; pra baixo ela fica macia e lavada. Exagerar come detalhe nas sombras.",
        en: "The distance between light and dark. Up gives the photo punch and closes the blacks; down makes it soft and washed out. Too much eats shadow detail.",
    },
    Entrada {
        id: "light.highlights",
        pt: "Só as partes claras: céu, nuvem, pele no sol. Pra baixo recupera céu estourado (se ainda houver detalhe no arquivo); pra cima clareia só o que já é claro.",
        en: "Only the bright parts: sky, clouds, skin in sun. Down recovers a blown sky (if the file still holds detail); up brightens only what is already bright.",
    },
    Entrada {
        id: "light.shadows",
        pt: "Só as partes escuras: rosto na sombra, canto da sala. Pra cima abre a sombra sem clarear o céu junto. Subir demais deixa a foto cinzenta e mostra o ruído.",
        en: "Only the dark parts: a face in shade, the corner of a room. Up opens shadows without brightening the sky with them. Too much turns grey and shows noise.",
    },
    Entrada {
        id: "light.whites",
        pt: "O ponto mais branco da foto. Pra cima dá brilho em nuvem e reflexo; pra baixo segura o branco que estourou. É ajuste fino, depois de Altas luzes.",
        en: "The photo's whitest point. Up adds sparkle to clouds and reflections; down holds back white that blew out. Fine-tuning, after Highlights.",
    },
    Entrada {
        id: "light.blacks",
        pt: "O ponto mais preto da foto. Pra baixo o preto fica preto de verdade (foto lavada melhora); pra cima o preto vira cinza, efeito de filme desbotado.",
        en: "The photo's blackest point. Down makes black truly black (a washed-out photo improves); up turns black to grey, the faded-film look.",
    },
    Entrada {
        id: "color.vibrance",
        pt: "Cor com cuidado: reforça primeiro as cores fracas e poupa a pele. É o primeiro pra foto sem vida. Pra baixo acalma sem deixar preto e branco.",
        en: "Colour with care: it strengthens weak colours first and spares skin. The first stop for a lifeless photo. Down calms colour without going black and white.",
    },
    Entrada {
        id: "color.saturation",
        pt: "Todas as cores juntas, sem poupar ninguém: pele fica laranja rápido. Use depois da Vibração, e pouco. No mínimo, a foto fica preto e branco.",
        en: "All colours together, sparing nobody: skin goes orange fast. Use it after Vibrance, and little. At the bottom the photo is black and white.",
    },
    Entrada {
        id: "effects.texture",
        pt: "Detalhe fino: poros, tecido, folha, pedra. Pra cima realça; pra baixo suaviza pele. Não é nitidez de foco, é relevo da superfície.",
        en: "Fine detail: pores, fabric, leaves, stone. Up brings it out; down softens skin. It is surface relief, not focus sharpness.",
    },
    Entrada {
        id: "effects.clarity",
        pt: "Contraste só no meio-tom: dá corpo e presença, ou maciez pra baixo. Exagerar cria halo em volta de rosto e prédio contra o céu.",
        en: "Contrast in the midtones only: body and presence up, softness down. Too much makes halos around faces and buildings against the sky.",
    },
    Entrada {
        id: "effects.dehaze",
        pt: "Corta neblina, fumaça e foto lavada de contraluz. Pra baixo cria névoa de propósito. Exagerar deixa o céu sujo e as cores pesadas.",
        en: "Cuts fog, haze and the washed-out backlit look. Down adds mist on purpose. Too much makes the sky dirty and colours heavy.",
    },
    Entrada {
        id: "vignette.amount",
        pt: "Escurece (pra baixo) ou clareia (pra cima) os cantos, pra guiar o olho pro meio. É efeito seu, não defeito da lente: canto escuro de lente se corrige em Ótica.",
        en: "Darkens (down) or brightens (up) the corners to guide the eye to the middle. It is your effect, not a lens fault: lens-darkened corners are fixed under Optics.",
    },
    Entrada {
        id: "grain.amount",
        pt: "Grão de filme por cima da foto. Disfarça ruído digital e foto limpa demais. Tamanho e aspereza mudam a cara do grão, não a força.",
        en: "Film grain over the photo. It disguises digital noise and an over-clean look. Size and roughness change the grain's character, not its strength.",
    },
    Entrada {
        id: "detail.sharpenAmount",
        pt: "Nitidez das bordas: cabelo, olho, letra. Não desfaz foto tremida nem fora de foco. Exagerar cria contorno branco em volta de tudo.",
        en: "Edge sharpness: hair, eyes, lettering. It cannot undo shake or missed focus. Too much draws a white outline around everything.",
    },
    Entrada {
        id: "detail.sharpenMasking",
        pt: "Onde a nitidez pode agir. Pra cima, só nas bordas fortes (rosto e céu ficam limpos); em 0, ela age na foto inteira, inclusive no ruído.",
        en: "Where sharpening may act. Up means strong edges only (skin and sky stay clean); at 0 it acts on the whole photo, noise included.",
    },
    Entrada {
        id: "detail.nrLuminance",
        pt: "Suaviza o grão de foto escura/ISO alto. Pra cima limpa, mas apaga detalhe fino e deixa pele de plástico. Suba até o grão sumir, depois volte um pouco.",
        en: "Smooths the grain of dark/high-ISO photos. Up cleans but erases fine detail and makes plastic skin. Raise it until the grain goes, then back off a little.",
    },
    Entrada {
        id: "detail.nrColor",
        pt: "Tira as pintinhas coloridas (vermelho/verde/azul) da foto à noite, sem apagar tanto detalhe quanto o ruído de luminância.",
        en: "Removes the coloured speckles (red/green/blue) of night photos, erasing less detail than luminance noise reduction.",
    },
    Entrada {
        id: "enhance.denoise",
        pt: "Limpeza de ruído por IA, só em RAW: quanto da foto limpa entra na mistura. Demora e usa memória; em foto de dia geralmente não precisa.",
        en: "AI noise cleanup, raw files only: how much of the cleaned picture mixes in. It takes time and memory; daylight photos rarely need it.",
    },
    Entrada {
        id: "optics.vignetting",
        pt: "Corrige o canto escuro que a lente fez: pra cima clareia os cantos. Diferente da vinheta de Efeitos, que é escurecer de propósito.",
        en: "Fixes the dark corners the lens made: up brightens the corners. Different from the Effects vignette, which darkens on purpose.",
    },
    Entrada {
        id: "curve.highlights",
        pt: "Curva de tons, faixa clara: sobe ou desce só o brilho dessa faixa, com transição suave pras vizinhas. Mais cirúrgico que Altas luzes, mais fácil de exagerar.",
        en: "Tone curve, bright band: raises or lowers only that band's brightness, blending into its neighbours. More surgical than Highlights, easier to overdo.",
    },
    Entrada {
        id: "curve.shadows",
        pt: "Curva de tons, faixa escura: pra cima abre a sombra com cara de filme desbotado se passar do ponto; pra baixo fecha o preto.",
        en: "Tone curve, dark band: up opens shadows (faded-film if you push it); down closes the blacks.",
    },
    Entrada {
        id: "curve.lights",
        pt: "Curva de tons, faixa clara do meio: pele e céu claro moram aqui. Sobe/desce o brilho dessa faixa sem estourar o branco nem fechar a sombra.",
        en: "Tone curve, upper-mid band: skin and bright sky live here. Raises/lowers that band without blowing white or closing shadows.",
    },
    Entrada {
        id: "curve.darks",
        pt: "Curva de tons, faixa escura do meio: roupa escura e sombra com detalhe. Pra cima revela, pra baixo dá peso sem virar preto puro.",
        en: "Tone curve, lower-mid band: dark clothes and shadow with detail. Up reveals it, down gives weight without going pure black.",
    },
    Entrada {
        id: "grading.blending",
        pt: "Quanto as faixas do tingimento se misturam: alto espalha a cor das sombras pros meios-tons; baixo mantém cada faixa no seu canto, com transição mais marcada.",
        en: "How much the tint bands blend into each other: high spreads the shadow colour into the midtones; low keeps each band in its corner, with a harder transition.",
    },
    Entrada {
        id: "grading.balance",
        pt: "Pra onde o tingimento pende: pra esquerda manda mais nas sombras, pra direita mais nas altas luzes. Não muda a cor, muda onde ela aparece.",
        en: "Where the tint leans: left favours the shadows, right favours the highlights. It does not change the colour, it changes where it shows.",
    },
    Entrada {
        id: "grain.size",
        pt: "Tamanho do grão de filme: pequeno é fino e discreto, grande é grosso e aparece de longe. Só faz efeito com Grão acima de zero.",
        en: "Film grain size: small is fine and discreet, large is coarse and shows from afar. It only matters with Grain above zero.",
    },
    Entrada {
        id: "vignette.midpoint",
        pt: "Onde a vinheta começa: baixo escurece desde perto do meio, alto só pega os cantinhos. Ajuste depois da força da vinheta.",
        en: "Where the vignette starts: low darkens from near the middle, high only catches the very corners. Adjust it after the vignette amount.",
    },
    Entrada {
        id: "vignette.feather",
        pt: "Suavidade da borda da vinheta: alto dissolve sem linha visível; baixo cria um círculo marcado, efeito de lente antiga.",
        en: "Softness of the vignette edge: high dissolves with no visible line; low makes a marked circle, the old-lens look.",
    },
    Entrada {
        id: "detail.sharpenRadius",
        pt: "Largura da borda que a nitidez realça: raio pequeno pra detalhe fino (cabelo), maior pra contorno grosso. Raio grande com força alta cria halo.",
        en: "Width of the edge sharpening enhances: small radius for fine detail (hair), larger for coarse outlines. Large radius with high amount makes halos.",
    },
    Entrada {
        id: "detail.nrDetail",
        pt: "Quanto detalhe a redução de ruído tenta preservar: alto segura textura mas deixa mais grão; baixo limpa mais e apaga junto o detalhe fino.",
        en: "How much detail noise reduction tries to keep: high holds texture but leaves more grain; low cleans more and erases fine detail with it.",
    },
    Entrada {
        id: "optics.distortion",
        pt: "Corrige linha reta entortada pela lente: prédio barrigudo ou afundado nas bordas. Mexa olhando uma linha reta perto da borda; exagerar entorta pro outro lado.",
        en: "Fixes straight lines the lens bent: buildings bulging or pinched at the edges. Adjust watching a straight line near the edge; too much bends it the other way.",
    },
    Entrada {
        id: "optics.defringePurple",
        pt: "Tira a franja roxa em volta de galho, fio e borda contra o céu. Suba até a franja sumir; passar do ponto come cor roxa de verdade da foto.",
        en: "Removes the purple fringe around branches, wires and edges against the sky. Raise it until the fringe goes; past that it eats real purple in the photo.",
    },
    Entrada {
        id: "optics.defringeGreen",
        pt: "Tira a franja verde das bordas de alto contraste, irmã da roxa. Mesmo cuidado: só até sumir, senão apaga verde de verdade.",
        en: "Removes the green fringe on high-contrast edges, the purple one's sibling. Same care: only until it goes, or it erases real green.",
    },
    Entrada {
        id: "crop.angle",
        pt: "Endireita a foto girando: horizonte torto e prédio caindo se corrigem aqui. Girar corta um pouco das bordas, então endireite antes de enquadrar fino.",
        en: "Straightens the photo by rotating: tilted horizons and falling buildings are fixed here. Rotating trims the edges a little, so straighten before fine framing.",
    },
];

/// The shared entries for the colour-mixer bands (`mixer.<cor>.hue|sat|lum`) and the
/// colour-grading wheels (`grading.<faixa>.hue|sat|lum`): one text per kind, every band answers.
static MIXER: &[Entrada] = &[
    Entrada {
        id: "mixer.hue",
        pt: "Muda o tom só dessa cor: verde pode puxar pra amarelo ou pra azul-esverdeado, sem mexer nas outras cores. Pele mora no laranja: mexa nele com cuidado.",
        en: "Shifts only this colour's hue: green can lean yellow or teal without touching the other colours. Skin lives in orange: move that one carefully.",
    },
    Entrada {
        id: "mixer.sat",
        pt: "Força só dessa cor. Tirar o laranja acalma pele avermelhada; subir o azul firma o céu. No mínimo, essa cor vira cinza.",
        en: "Strength of this colour only. Taking orange down calms red skin; raising blue firms up the sky. At the bottom this colour turns grey.",
    },
    Entrada {
        id: "mixer.lum",
        pt: "Claro/escuro só dessa cor: escurecer o azul aprofunda o céu sem escurecer a foto; clarear o laranja clareia a pele.",
        en: "Light/dark of this colour only: darkening blue deepens the sky without darkening the photo; brightening orange brightens skin.",
    },
    Entrada {
        id: "grading.hue",
        pt: "A cor do tingimento dessa faixa de luz (sombras, meios-tons ou altas luzes). Sozinha não faz nada: quem manda é a Saturação ao lado.",
        en: "The tint colour for this band of light (shadows, midtones or highlights). Alone it does nothing: the Saturation beside it is what counts.",
    },
    Entrada {
        id: "grading.sat",
        pt: "Força do tingimento dessa faixa: sombra azulada e luz quente é o visual de cinema. Pouco já aparece; exagerar tinge a pele junto.",
        en: "How strong this band's tint is: blue shadows and warm highlights is the cinema look. A little already shows; too much tints skin with it.",
    },
    Entrada {
        id: "grading.lum",
        pt: "Clareia ou escurece só essa faixa de luz, junto com o tingimento dela.",
        en: "Brightens or darkens only this band of light, along with its tint.",
    },
];

/// The glossary entry for a control id, when it has one: a main control, a mixer band
/// (`mixer.blue.sat`), a grading wheel (`grading.shadows.hue`), or the relative white-balance
/// rows rendered files show (`wb.tempRel` explains as `wb.temp`).
pub fn entrada(id: &str) -> Option<&'static Entrada> {
    let id = match id {
        "wb.tempRel" => "wb.temp",
        "wb.tintRel" => "wb.tint",
        other => other,
    };
    if let Some(e) = PRINCIPAIS.iter().find(|e| e.id == id) {
        return Some(e);
    }
    let mut parts = id.split('.');
    let (family, _band, kind) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let shared = match (family, kind) {
        ("mixer", "hue") => "mixer.hue",
        ("mixer", "sat") => "mixer.sat",
        ("mixer", "lum") => "mixer.lum",
        ("grading", "hue") => "grading.hue",
        ("grading", "sat") => "grading.sat",
        ("grading", "lum") => "grading.lum",
        _ => return None,
    };
    MIXER.iter().find(|e| e.id == shared)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every main entry names a real control (or the preset Amount), ids do not repeat, and
    /// both texts say something short enough to read beside a slider on a phone.
    #[test]
    fn principais_sao_controles_reais_com_texto_curto() {
        let mut seen = std::collections::HashSet::new();
        for e in PRINCIPAIS.iter().chain(MIXER) {
            assert!(seen.insert(e.id), "duplicate {}", e.id);
            assert!(!e.pt.is_empty() && !e.en.is_empty() && e.pt != e.en, "{}", e.id);
            assert!(e.pt.chars().count() <= 320 && e.en.chars().count() <= 320, "{} is a wall of text", e.id);
        }
        for e in PRINCIPAIS {
            assert!(
                e.id == "presetAmount" || lightcraft_develop::controls::find(e.id).is_some(),
                "{} is not a develop control",
                e.id
            );
        }
    }

    #[test]
    fn bandas_e_branco_relativo_resolvem() {
        assert_eq!(entrada("mixer.blue.sat").map(|e| e.id), Some("mixer.sat"));
        assert_eq!(entrada("mixer.orange.lum").map(|e| e.id), Some("mixer.lum"));
        assert_eq!(entrada("grading.shadows.hue").map(|e| e.id), Some("grading.hue"));
        assert_eq!(entrada("wb.tempRel").map(|e| e.id), Some("wb.temp"));
        assert_eq!(entrada("light.exposure").map(|e| e.id), Some("light.exposure"));
        assert!(entrada("geometry.rotate").is_none());
        assert!(entrada("mixer.blue").is_none());
        assert!(entrada("nope.nope.nope").is_none());
    }
}
