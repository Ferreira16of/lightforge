# LightCraft no Android — análise máxima

Data: 2026-12-27. Alvo: `storytold/lightcraft`, commit curto observado `d7516bd`.
Método: leitura estática de código e docs, em 7 frentes (produto, port Android,
build/qualidade, UX/toque, performance RAW, biblioteca/dados, riscos/erros).
**Nada foi compilado, instalado ou executado** — Anthony autorizou só análise.
Números marcados como estimativa são estimativa fundamentada; performance real,
tamanho real de APK e compatibilidade só build + aparelho provam.

## Veredito em um parágrafo

O LightCraft já é revelador RAW de verdade, não editor de filtro: luz, cor,
curva, máscaras, presets, biblioteca, pessoas, lote, impressão com cor
gerenciada e até MCP pra agente operar o app. Ele é candidato forte a Android
porque a arquitetura separa o motor da janela e a versão web já prova outro
host funcionando. Mas ele nasceu Lightroom Classic de desktop — teclado,
painéis, catálogo em pasta, importação por caminho — e se declara **alpha**
(~83% de largura de funções, ~62% pronto pra trabalho real, ~51% pra fotógrafo
comum, segundo o próprio ROADMAP). O caminho certo não é encolher a janela do
PC: é **shell mobile própria sobre o mesmo motor**, biblioteca dentro do app,
galeria do Android → edição guiada em pt-BR → antes/depois com o dedo →
exportar/compartilhar, sem perder o catálogo profissional por baixo. Rota
recomendada: nativo Rust. WASM em WebView só como prova rápida.

## Coisas boas (não quebrar)

- **Motor separado da janela**: camadas L0–L6 com regra verificada em CI;
  nada abaixo da UI depende de egui/eframe/winit. RAW, codecs, pipeline,
  catálogo e engine reaproveitam sem arrastar a tela desktop.
- **Revelação completa**: Exposure/Contrast/Highlights/Shadows/Whites/Blacks,
  white balance em Kelvin, Color Mixer 8 bandas, Color Grading, Point Color,
  P&B, curva paramétrica e de ponto, Texture/Clarity/Dehaze, pipeline linear
  Rec.2020 float em OkLCh.
- **Máscaras e remoção**: pincel, gradientes, luminância/cor, Sky/Subject/
  Background, Object/Describe via SAM 3 opcional, somar/subtrair/intersectar,
  Heal/Clone/Remove, olho vermelho/pet.
- **Biblioteca profissional**: álbuns, smart albums, stacks, cópias virtuais,
  nota/flag/label, busca por campo, Compare/Survey, culling, pessoas local.
- **Dados bem defendidos**: catálogo journal append-only com fsync, CRC,
  recuperação de cauda rasgada, cópias byte a byte antes de upgrade, recusa
  de formato novo desconhecido; XMP sidecar com merge que preserva dado de
  outro app byte a byte; edição não destrutiva com process versions que
  congelam o visual antigo.
- **Smart previews**: editar e exportar em tamanho de proxy sem o original —
  exatamente o modo offline que o celular precisa.
- **Privacidade**: sem conta, sem nuvem, sem telemetria, sem assinatura;
  modelos de IA são download opt-in com licença antes, tamanho e SHA-256
  pinados, retomável; máscara salva não precisa do modelo pra exportar.
- **Qualidade de engenharia**: CI de verdade em todo PR (lint, testes em
  shards, doctests, acessibilidade), perfil de otimização medido, assets
  auditados por máquina com licença de cada um, docs honestos sobre gaps.
- **pt-BR já existe** (~85% das mensagens) e acessibilidade incomum pra egui:
  nomes pra leitor de tela, foco, anúncios de valor, redução de movimento.

## Coisas ruins (sem suavizar)

- **Alpha declarado**; beta ainda longe na avaliação deles.
- **Cor de câmera estimada, não medida** — gap nº 1: ajuste ao JPEG da
  câmera, poucos perfis embutidos, ΔE ~2,9–10; um modelo calibrado em chart
  contra ~1.500 perfis da Adobe. Pra trabalho de cliente/fotolivro, é o
  maior risco de qualidade: a foto sai "quase lá" sem avisar.
- **Preview-only**: variantes CR3, Nikon HE/HE★, ORF comprimido e outros
  abrem pelo JPEG embutido, sem dado de sensor. Só ~39% dos modelos Adobe
  verificados. Pra iniciante parece defeito; precisa selo impossível de
  ignorar com motivo em pt-BR.
- **Lente sem base própria**: correção via lensfun baixado sob demanda, sem
  seletor de perfil nem calibração própria.
- **IA atrás do Lightroom**: SAM 3 é download de ~3,4 GB, licença não-OSI,
  gated, sem mirror embutido; AI Denoise só Bayer; sem preenchimento
  generativo, Raw Details ou Super Resolution.
- **Sem sync PC↔celular**: tem Synchronize Folder, XMP e Immich só como
  importação. Editar a mesma biblioteca nos dois lados por pasta sincronizada
  pode apagar edição em silêncio — IDs são locais, não há merge.
- **Faltas que parecem bug**: sem módulo Book de fotolivro, Print sem
  imprimir direto, sem tethering, vídeo só catalogado, mapa parcial, sem
  plug-ins, sem exibição HDR na tela.
- **Inglês vazando** justamente nos erros técnicos e notas.
- **UX desktop pressupõe** janela larga, hover, clique direito, Shift/Ctrl,
  tooltip como explicação e teclado pra culling/antes-depois. Em retrato,
  sidebar + foto mínima + painel + rail passa de 900 pt: não aperta, quebra.

## O bug do JPG arrastado (achado no código)

Arrastar imagem do navegador muitas vezes não entrega caminho de arquivo:
entrega URL, HTML, bitmap ou arquivo virtual. O LightCraft extrai só
caminhos, descarta os vazios e, se não sobrar nenhum, **retorna sem mensagem**
(`crates/ui-egui/src/app/input.rs`). Por isso o cursor bloqueado e o silêncio
que o Anthony viu em 2026-12-16. Correção P0: nunca silenciar drop; aceitar
colar imagem, URL/HTML com confirmação e arquivo virtual; se não der, erro
acionável em pt-BR com botões Colar imagem / Importar arquivo. No Android o
equivalente é share intent, photo picker, câmera e "Abrir com".

## Tudo que pode dar erro

Severidade: P0 perda de trabalho/app inutilizável; P1 resultado errado
silencioso; P2 função degradada/bateria/permissão; P3 licença/loja/falta.

### P0

1. **Catálogo em pasta sincronizada (Drive/Dropbox/Syncthing) editado nos
   dois lados** → edições somem, cópias de conflito, biblioteca "vazia". O
   lock é de um escritor local; não trava entre dispositivos. Nunca
   recomendar pasta sincronizada como sync.
2. **SAF/SD removível/exFAT/foto só na nuvem** → biblioteca não abre,
   sidecar não grava, import trava baixando. Catálogo/cache/modelos só em
   armazenamento privado do app; galeria via MediaStore/Photo Picker; SAF
   com permissão persistida e revogação tratada.
3. **OOM no pipeline float**: imagem RGB f32 = 12 B/px; 24 MP = 288 MB numa
   imagem, export ~1,2 GB de pico; HDR segura ~0,86 GB por quadro de 67 MP.
   No PC de 4 GB já é swap/OOM em 45 MP+; no celular o sistema mata o
   processo sem mensagem. Orçamento de memória hoje não mede Windows nem
   Android: cai em teto fixo de 1,5 GiB, e as parcelas podem somar mais que
   o orçamento; export em lote pode segurar 2× o orçamento.
4. **Armazenamento cheio** no meio de import/compactação/download/export →
   import pela metade, log sem compactar (pode passar de 256 MB), cópias de
   upgrade nunca apagadas comendo o tamanho da biblioteca. Preflight de
   espaço e limpeza guiada são obrigatórios.
5. **Processo morto pelo Android** em import/export/scan/download longo →
   tarefa some sem concluir nem avisar. Precisa trabalho retomável com
   checkpoint por foto e relatório exato do que faltou, sem duplicar.
6. **Atualização quebra catálogo ou muda a foto**: defesas fortes existem,
   mas mudança de decoder/cor não é coberta por process version e muda foto
   salva em silêncio; prefs ficam fora das cópias automáticas.

### P1

7. **Cor estimada** (acima): pele e saturadas diferentes da câmera/Lightroom.
8. **Preview-only** (acima): slider sem dado de sensor, export limitado.
9. **Lente sem perfil ou perfil errado**: distorção/vinheta não corrigidas
   ou corrigidas errado; escolha manual não vai pro XMP.
10. **XMP diverge do Lightroom em silêncio**: grava `lc:settings` exato mas
    não grava develop `crs:` da Adobe; cópia virtual vive só no catálogo —
    perdeu o catálogo, perdeu a edição mesmo com sidecar. No Android,
    sidecar ao lado do original muitas vezes é impossível via MediaStore.
11. **Export vazando GPS/série/nomes ou cor errada**: padrão desktop é
    metadados completos e não remover localização. Compartilhar assim vaza
    GPS, número de série e nomes de pessoas. Preset de compartilhamento
    mobile tem que nascer seguro. Doc de formatos está defasado em pelo
    menos um ponto (PSD) — não prometer formato sem testar no build.
12. **HEIC/DNG do celular perdendo o que importa**: HEIC é feature desligada
    por patente HEVC (decisão do distribuidor, e os docs divergem sobre
    releases incluírem); AVIF reconhece mas não decodifica; DNG de
    fabricante Android sem cadeia documentada; gain map HDR/depth podem se
    perder. Foto de celular é o caso principal: precisa corpus real dos
    aparelhos populares no Brasil.
13. **GPU Vulkan de celular diverge ou quebra**: pipeline GPU é wgpu só
    Metal/Vulkan/DX12, **sem backend GLES**; driver Adreno/Mali/PowerVR
    varia muito e a cobertura de teste deles é estreita. Sem autoteste por
    aparelho + fallback CPU visível, preview pode diferir do export ou
    crashar. Em iGPU o orçamento de GPU é a mesma RAM contada duas vezes;
    há caso documentado de export GPU 15 s contra 3 s de CPU.

### P2

14. **Máscara IA sem modelo** cai pra heurística pior sem ficar claro, ou
    download de 3,4 GB esquenta e mata o app. SAM fora da v1 Android.
15. **Rosto**: sugestão errada; embeddings são dado biométrico na pasta da
    biblioteca — fora de backup/sync por padrão, exclusão num toque.
    AuraFace 261 MB é inviável pra maioria dos celulares.
16. **Denoise IA ausente** (X-Trans, DNG mesclado) ou preso a modelo que não
    está no celular → export bloqueado. BM3D clássico embutido salva.
17. **Bateria/térmica**: importar lê e hasheia cada RAW inteiro (~1 s por
    25 MB vindo de NAS); threads demais em big.LITTLE geram throttling;
    render em andamento **não cancela**, então slider espera render obsoleto.
18. **Permissões e Play**: acesso amplo a fotos é quase indefensável; caminho
    é Photo Picker e permissão mínima por função, com data-safety honesta
    (rosto, localização, embeddings, download de modelo).

### P3

19. **Marca e licenças**: código MIT/Apache-2.0, mas marca ArtCraft não é
    open source. Fork distribuído precisa nome/identidade próprios; pode
    dizer "baseado no LightCraft". SAM 3, Lensfun CC BY-SA, GeoNames e
    RawNIND CC BY, fontes OFL: tela de licenças no app.
20. **Faltas lidas como bug**: Book, tethering, vídeo, mapa, plug-ins,
    pt-BR incompleto nos erros.

## O que otimizar, em ordem de impacto

1. **Medir limite real de memória** no Windows e Android (limite por app e
   pressão, não RAM total), parcelas somando ≤ orçamento, modo fraco.
   Esforço baixo, maior impacto: para o estouro no PC de 4 GB e no celular.
2. **Cancelamento cooperativo de render** + coalescência de slider (só o
   último valor importa) + draft adaptativo pelo tempo de frame medido.
3. **Cortar cópias float**: clone integral no caminho quente (3× 12 B/px),
   clone de plano a cada guided filter (−96 MB/cópia a 24 MP), clones de
   thumbnail/view, denoise com +24 B/px.
4. **Proxy/smart preview como padrão em aparelho fraco** e preview na
   resolução da tela (1600 px em vez de 2560), não do sensor.
5. **Half-float** pra fonte de preview e planos espaciais (export continua
   f32): metade da memória dessas estruturas, validando banding/highlights.
6. **Autoteste CPU×GPU por aparelho** na primeira abertura, decisão
   persistida, fallback CPU visível, denylist de driver Vulkan.
7. **Decode reduzido**: JPEG 8-bit hoje decodifica inteiro sempre; no
   Android, decoder de plataforma (ImageDecoder/MediaCodec) pra
   JPEG/HEIC/AVIF com decode reduzido nativo ganha memória e bateria.
8. **Import incremental**: hash preguiçoso (tamanho+data+ID do MediaStore;
   hash só pra duplicado/relink), thumbnail do sistema, retomada por foto.
9. **Escalonador global de threads** com prioridade (loupe > thumbnail >
   background) e teto térmico; pool pros núcleos grandes.
10. **Caches com teto proporcional ao espaço livre**: hoje preview mínimo
    2 GiB e cache de denoise até 20 GB são dimensionados pra desktop.
11. **Tamanho do APK**: split arm64/AAB obrigatório; perfil Android copiando
    o perfil web já medido (LTO fat, strip, panic abort, opt "s" + opt 3
    nas crates por-pixel); SAM/candle, MCP, Immich e CLI fora da v1; fontes
    por idioma sob demanda (face chinesa sozinha tem 16 MB); um
    renderizador só. Estimativa: **35–60 MB** enxuto; 70–120 MB com
    paridade desktop; universal 250 MB+ inaceitável.
12. **UX/toque**: shell retrato com foto dominante, navegação inferior com
    rótulo, bottom sheet de ajustes, sliders com −/+, modo Fino e valor
    flutuante, antes/depois por segurar, crop com área de toque ~48 dp e
    modos nomeados, culling tocável com undo, importação em etapas simples
    com opções profissionais recolhidas, export salvar/compartilhar com
    presets Instagram 4:5, Story 9:16 com crop e área segura, WhatsApp e
    impressão/fotolivro — todos sem GPS por padrão.
13. **Aprendizado**: Modo Guiado em pt-BR com foto de treino e missões
    curtas, "O que isso faz?" em cada controle, glossário embutido, presets
    nomeados pelo problema ("retrato escuro e frio", "céu estourado") com
    explicação do que mudou. Botão Mostrar tudo revela o painel completo.
14. **Sync em degraus, sem nuvem obrigatória**: (1) um dispositivo escreve
    por vez, XMP como intercâmbio; (2) smart previews + catálogo enxuto no
    celular, originais sob demanda por Wi-Fi local/USB; (3) UUID global,
    relógio lógico, merge por campo e tombstones. Sem o degrau 3,
    "sincronizar o JSON" é perda de dados esperando acontecer.

## Rotas Android

- **A. Nativo Rust (recomendada)**: host Android novo sobre engine + UI,
  wgpu Vulkan com fallback CPU, biblioteca copy-in no sandbox. Mesmo app de
  verdade, offline, caminho pra APK/Play. Maior esforço; incógnita é o fork
  egui/winit manter o backend Android íntegro.
- **B. WASM em WebView**: prova em dias reusando a versão web; sem GPU
  compute, teto de memória do wasm, storage que pode ser limpo. Plano B.
- **C. PWA**: hoje nem manifest/service worker há; sem share intent de
  verdade. Não é "o app no celular".
- **D. Engine + UI nativa nova (Compose)**: melhor UX no longo prazo, meses
  de trabalho, duplica a UI.

Permissões recomendadas: nenhuma pra photo picker e câmera do sistema;
INTERNET só pra modelos/mapas/Immich; notificação/foreground service só pra
export longo; nada de acesso amplo a arquivos na v1.

## Plano em fases (1 dev, estimativa)

1. **Spike de compilação** (2–5 dias, risco alto): compilar crates pra
   `aarch64-linux-android`, janela egui mínima abrindo no aparelho, wgpu
   enumerando Vulkan e renderizando foto demo. Responde fork, `cfg`
   vazados e driver. **Exige autorização do Anthony pra compilar** — build
   executa scripts/código de terceiros.
2. **Esqueleto Android** (1–2 semanas): Activity, rotação/pause-resume,
   pastas do app, orçamento de memória mobile, import pela galeria copiando
   originais, export pra galeria/compartilhar, pt-BR padrão.
3. **UX mobile de verdade** (2–4 semanas): layout grade/foto/ajustes,
   gestos, antes/depois, crop e máscaras por toque, voltar do Android,
   teclado virtual, acessibilidade.
4. **Performance e formatos** (1–3 semanas): política GPU/CPU medida,
   preview em resolução de tela, decisão HEIC, Ultra HDR ponta a ponta, DNG
   de celular testado, cache com teto, export em background retomável.
5. **Release** (1 semana): nome/identidade próprios, chave de assinatura com
   backup sério (trocar a chave obriga desinstalar e perder a biblioteca
   local), AAB arm64, página 16 KB, data-safety, canal APK direto e/ou Play.

Depois: câmera DNG manual no app, módulo Book de fotolivro com sangria e
prova PDF, tethering, cor de câmera medida, base de lentes própria, IA leve
no aparelho, sync completo. Talvez: vídeo, remoção generativa, marketplace
de presets, nuvem opcional criptografada.

## Matriz mínima de testes que provaria segurança

Aparelho fraco e forte; armazenamento quase cheio; matar processo em
import/export/compactação; revogar permissão SAF; remover SD; foto só na
nuvem; edição simultânea PC/celular; log e sidecar corrompidos; CR3
variante, NEF HE, ORF comprimido, AVIF, HEIC e DNG de fabricante; auditoria
de GPS/metadado em todos os formatos lendo o arquivo gerado; perda de device
GPU; throttling em import de 1.000 RAW; download de modelo interrompido e
corrompido; negar cada permissão; migrar e voltar versão de catálogo
comparando render pixel a pixel.

## Decisões que são do Anthony

1. Autorizar ou não o **spike de compilação** (fase 1). Sem ele, tudo acima
   é análise estática bem fundamentada, não prova.
2. **Uso pessoal ou publicação**: publicação exige nome/marca próprios e
   licenças resolvidas antes de qualquer APK público.
3. **HEIC ligado ou não**: decisão de patente/distribuição, não técnica.
4. Canal: APK direto primeiro (sem review, combina com download de modelo)
   ou Play Store desde o início.
