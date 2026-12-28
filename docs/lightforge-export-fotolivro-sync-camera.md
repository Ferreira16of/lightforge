# Lightforge — export social, fotolivro, sync com PC, câmera e máscara IA

Rodada 2, frente 6 (2026-12-27). Decisão do Anthony: **sem Modo Guiado**.
Este documento separa o que virou **código testável** do que é **desenho**
e do que é **avaliação honesta** — nada aqui promete o que não foi provado
em aparelho.

## 1. Presets de export social — CÓDIGO

`crates/engine/src/export/social.rs` é a fonte única; os presets entram na
lista de built-ins que o diálogo/comandos já mostram
(`export::builtin_presets`). Cada preset é JSON comum de `app.export` mais
a orientação que um preset sozinho não expressa: proporção de crop esperada
e área segura.

| Preset | Caixa | Qualidade | Crop esperado | Metadado |
|---|---|---|---|---|
| Instagram Feed | 1080 × 1350 | JPEG 90, sRGB, sharpen tela | 4:5 | só copyright, sem localização |
| Instagram Feed (quadrado) | 1080 × 1080 | JPEG 90, sRGB | 1:1 | idem |
| Instagram Story / Reel | 1080 × 1920 | JPEG 90, sRGB | 9:16 + área segura | idem |
| WhatsApp (foto) | 1600 px lado maior | JPEG 85, sRGB | — | idem |
| WhatsApp (documento) | tamanho total | JPEG 95, sRGB | — | idem |
| Revelação 10 × 15 cm | 1800 × 1200 (300 ppi) | JPEG 95, sRGB, sharpen fosco | 3:2 | idem |
| Impressão A4 | 2480 × 3508 (300 ppi) | JPEG 95, sRGB, sharpen fosco | 210:297 | idem |

Regras que valem pra todos, garantidas por teste:

- **Compartilhar seguro por construção**: `metadata: copyright` (só
  criador/copyright — sem GPS, sem número de série, sem lente, sem nomes
  de pessoas, sem ajustes de captura) **e** `removeLocation: true` como
  segunda trava. Antes desta rodada, os presets de Instagram herdavam o
  padrão desktop `metadata: all` — ou seja, compartilhavam com GPS.
- **Nunca amplia** (`dontEnlarge`) e a saída sempre cabe na caixa do destino.
- **Preset não corta**: as opções de export não têm crop-por-proporção.
  Uma foto 3:2 no preset Story sai 1080 × 720, não 1080 × 1920 cortada.
  A proporção esperada vai no tipo (`crop_aspect`) pra UI oferecer o crop
  antes de exportar, com confirmação — cortar sem avisar seria pior.
- **Área segura do Story** (frações do quadro): topo 14%, baixo 20%,
  laterais 6% — onde ficam foto de perfil/botões e a barra de resposta.
  É orientação de composição, não garantia: os apps mudam a interface.
- **Marca d'água embutida**: `params_with_watermark(handle)` queima o
  @ do perfil do usuário (canto inferior direito, pequena, com sombra;
  no Story sobe acima da barra de resposta). Handle vazio = sem marca,
  sem erro. O app nunca inventa o texto.
- Nomes novos traduzidos em pt-BR (`pt-br.json`); outros idiomas caem no
  inglês até a tradução chegar, como o resto dos built-ins.

Falta (UI/fila, outras frentes): tela de compartilhar chamando estes
presets, crop guiado pela proporção, fila retomável usando o `id` estável
de cada preset.

## 2. Fotolivro — CÓDIGO (geometria + prova) + DESENHO (módulo)

`crates/engine/src/photobook.rs`:

- `BookSpec` (trim em mm, sangria, área segura, páginas, espessura da
  folha, encadernação layflat/costurado/capa dura, ppi) → `BookPlan`:
  página com sangria, caixa de corte, área segura (extra na lombada:
  +3 mm layflat, +8 mm costurado), **lombada** = folhas × espessura,
  **capa aberta** (contracapa + lombada + capa + sangria), páginas
  preenchidas pra múltiplo de 4 quando a encadernação exige — dizendo
  quantas páginas em branco o preenchimento criou, nunca em silêncio.
- `effective_ppi`: resolução efetiva da foto no tamanho colocado, com
  veredito (≥240 bom, 150–240 aceitável, <150 avisar). É o que impede um
  download de WhatsApp de 1600 px virar página dupla sem ninguém notar.
- `proof_pdf`: prova em PDF pelo pipeline de impressão existente
  (`print::output`, RGB com ICC, páginas no tamanho com sangria, ordem de
  leitura, capa como spread separado). Recusa página fora do tamanho do
  livro dizendo o tamanho certo. Teto atual: 100 páginas por prova
  (`MAX_JOB_PAGES` do módulo Print) — livro maior prova em partes ou a
  150 ppi.

O que a prova **ainda não é** (dito no código também, pra ninguém mandar
pra gráfica achando que é arquivo final):

- Sem TrimBox/BleedBox/marcas de corte: o escritor PDF compartilhado só
  grava MediaBox. A sangria vai incluída no tamanho da página (a prova
  mostra o que será cortado), mas o preflight da gráfica pede as caixas.
- Sem CMYK/PDF-X com perfil da gráfica: páginas RGB com ICC, como o Print.
  Converter pra CMYK errado é pior que não converter; entra quando houver
  perfil de gráfica real pra testar.
- Sem UI de composição/texto/templates: composição reaproveita
  `print::compose` quando as páginas virarem layouts de impressão.

Desenho do módulo (quando for a vez): grade de páginas com arrastar foto,
modelos de página (1 foto, 2, 4, texto), aviso de resolução efetiva por
foto colocada, área segura/sangria desenhadas, capa com lombada calculada,
exportação em dois arquivos (miolo + capa) no padrão que laboratório
brasileiro pede (páginas simples em ordem; imposição é da gráfica).

## 3. Sync com PC sem nuvem obrigatória — DESENHO em degraus + CÓDIGO do degrau 1

O catálogo hoje não tem ID global, relógio lógico nem merge; o lock é
local. Editar a mesma biblioteca nos dois lados por pasta sincronizada
perde edição em silêncio. Por isso, degraus — sem fingir o degrau 3:

1. **Um escritor por vez (código: `crates/engine/src/pc_sync.rs`)**.
   `WriterLease`: quem pode escrever, com época que sobe a cada passagem
   (replay de arquivo antigo é recusado), heartbeat e liberação limpa.
   O outro aparelho abre **somente leitura dizendo quem está com a
   biblioteca**. Lease vencido (12 h sem heartbeat) ou relógio impossível
   → **só o usuário decide** assumir, sabendo do risco; nunca rouba em
   silêncio. `HandoffManifest`: pacote de passagem chaveado por conteúdo
   (nunca ID local), com hash do XMP e nome do smart preview;
   `plan()` diz o que copiar/aplicar e é retomável (replanejar depois de
   interromper só lista o que falta). Tudo puro, sem I/O: o transporte
   (USB, Wi-Fi local, arquivo carregado) é de quem chama — é isso que faz
   "sem nuvem obrigatória" ser verdade e não slogan.
2. **Smart previews no celular** (desenho): celular carrega catálogo +
   proxies de ~1 MB (`crate::smart` já existe e já é endereçado por
   conteúdo), edita offline, exporta em tamanho de proxy; originais
   descem sob demanda por Wi-Fi local/USB quando for exportar grande ou
   imprimir. Continua um escritor só; o lease viaja com o pacote.
   Falta: transporte local (descoberta + pareamento com código, TLS com
   certificado pinado no pareamento), fila de originais pendentes, e a
   biblioteca copy-in do Android aceitar catálogo vindo do PC.
3. **Merge de verdade** (futuro, trabalho de catálogo): UUID global por
   foto/álbum, relógio lógico por campo, tombstones pra exclusão,
   resolução de conflito por campo com a edição perdedora preservada como
   cópia virtual. Sem isso, "sincronizar o JSON" é perda de dados
   esperando acontecer — não foi fingido aqui.

Nunca recomendar pasta sincronizada (Drive/Dropbox/Syncthing) como sync
enquanto o degrau 3 não existir.

## 4. Câmera manual DNG — CÓDIGO (rodada 3) + o que só aparelho prova

Viável, e o Lightforge já tem metade do caminho: o motor **lê** DNG e
**escreve** DNG (`crates/raw/src/dngwrite.rs`, export DNG já existe).
O que falta é captura, que no Android é código de plataforma, não do motor:

- **Rota**: Camera2 (`android.hardware.camera2`) via ponte Java/Kotlin do
  host Android — o mesmo padrão da ponte de biblioteca. RAW exige
  `REQUEST_AVAILABLE_CAPABILITIES_RAW` + stream `RAW_SENSOR`; o DNG sai
  do `DngCreator` da plataforma (ele monta o DNG com as matrizes de cor,
  nível de preto/branco e lente que o aparelho declara) ou montamos o
  nosso com o `dngwrite` a partir do buffer cru + metadados do
  `CaptureResult`. `DngCreator` é menos código e acerta os metadados do
  fabricante; o nosso dá controle (compressão lossless JPEG, XMP embutido).
- **Manual de verdade**: ISO, tempo, foco e balanço de branco manuais só
  existem onde o aparelho declara (`CONTROL_AE_MODE_OFF` +
  `SENSOR_SENSITIVITY`/`SENSOR_EXPOSURE_TIME` dentro das faixas
  anunciadas, `LENS_FOCUS_DISTANCE`). Aparelho barato pode não ter RAW
  nem manual — a UI tem que detectar e dizer, não mostrar controle morto.
- **Permissão**: `CAMERA` em tempo de execução, só quando abrir a câmera.
  Hoje o manifest não pede câmera (correto pra v1).
- **Tamanho/custo**: DNG de 12 MP ≈ 15–25 MB sem compressão, ~8–15 MB
  lossless. Captura RAW + JPEG de referência é o padrão sensato.
- **Risco real**: cor de celular. As matrizes que o aparelho declara
  variam em qualidade; sem perfil medido por aparelho, o DNG abre mas a
  cor pode sair "quase lá" — o mesmo gap de cor estimada do relatório.
  Testar em 2–3 aparelhos populares no Brasil antes de anunciar.
- **Esforço estimado**: ponte Camera2 + preview + controles manuais +
  salvar na biblioteca copy-in = frente própria de dias, não um ajuste.
  Não entra sem aparelho pra testar.

### Rodada 3 — o que entrou

- `CameraManualActivity` (Java/Camera2, sem dependência nova): preview
  TextureView, ISO/tempo (escala log)/foco/branco (Kelvin→ganhos
  aproximados, declarado na tela) só dentro das faixas declaradas —
  controle que o aparelho não tem aparece como "não neste aparelho", não
  como slider morto. Toque ≥56dp, captura 72dp, trocar câmera, Automático.
- RAW: capacidade declarada + stream `RAW_SENSOR` + `DngCreator` da
  plataforma (matrizes/níveis do fabricante) **e** JPEG de referência.
  Sem RAW: JPEG só, dito na tela antes de fotografar e no resultado
  (`ok-so-jpeg-sem-raw`); RAW que falha idem (`ok-so-jpeg-raw-falhou`).
- Permissão `CAMERA` só ao abrir a câmera; negada volta com código e
  próximo passo pt-BR (`camera.rs`), sem crash. Arquivos em
  `biblioteca/tmp/` entram na biblioteca copy-in pelo import de sempre
  (hash/dedup), com trava de caminho no Rust.
- **Não provado**: captura real, faixas/cor do HAL, DNG abrindo com cor
  certa, preview/rotação — tudo aparelho-dependente, prova no aparelho do
  Anthony (ideal: 2–3 modelos populares no Brasil antes de anunciar).

## 5. Máscara IA leve — AVALIAÇÃO (sem promessa)

Estado atual: máscaras de assunto/céu/fundo usam mattes embutidos da foto
(ex.: ProRAW) ou **heurística clássica** (saliência por contraste local,
céu por brilho/cor) — funciona sem modelo nenhum e continua sendo o
padrão. O SAM 3 opcional é download de **3,44 GB**, licença SAM (não-OSI),
gated — fora do Android por decisão já tomada; máscara salva não precisa
do modelo pra exportar, o que está certo.

Opções leves, em ordem de honestidade:

1. **Melhorar a heurística + pincel de refinamento** (sem modelo, sem
   licença, sem download): céu/assunto clássicos com refinamento de borda
   guiado (guided filter já existe no pipeline). Ganho limitado, custo
   baixo, zero risco de loja.
2. **Modelo pequeno de segmentação de pessoa/céu** (ex.: família
   MobileNet/DeepLab ou U²-Net reduzido, dezenas de MB): exige escolher
   modelo com licença compatível com distribuição (Apache/MIT de verdade,
   pesos incluídos — vários "abertos" têm pesos restritos), um runtime de
   inferência no aparelho (hoje não há ONNX/TFLite no projeto; candle já
   roda o SAM no desktop, mas um modelo novo é porte + validação), e
   medição em aparelho fraco (tempo, calor, memória). Download opt-in com
   tamanho e licença antes, como os modelos atuais. **Não prometer
   qualidade** sem rodar o modelo em fotos reais brasileiras (pele, cabelo,
   céu nublado) e comparar com a heurística.
3. **ML Kit / APIs da plataforma**: segmentação de selfie do ML Kit é
   leve e mantida pelo Google, mas é dependência de serviço Google
   (aparelho sem Play Services fica sem), licença proprietária e máscara
   só de pessoa — quebra o "sem conta/sem nuvem" como caminho único;
   no máximo, acelerador opcional detectado, nunca requisito.

Recomendação: (1) agora, (2) como frente própria com protótipo medido em
aparelho antes de qualquer anúncio. Nada de baixar modelo de GB no celular.

### Rodada 3 — opção (1) implementada

`crates/pipeline/src/masks/leve.rs` (sem modelo, sem download, **sem
licença nova**): céu = pontuação por pixel (brilho, azul ou pálido de
nublado, suavidade local) + conexão com o topo em grade grossa ≤160
(lago/parede da mesma cor, separados por telhado/árvore, são atenuados);
assunto = diferença pra cor mediana da borda + contraste local + prior
fraco de centro, componentes conexos mínimos (foto chapada seleciona
nada, não meia elipse no centro). Borda final pelo filtro guiado que já
existia. Em janela/zoom só a pontuação por pixel roda (conectividade é
do quadro inteiro). Mattes embutidos (ProRAW) continuam vencendo; a UI
continua dizendo estimativa (`legacySky`/`legacySubject`). Qualidade em
foto real (pele, cabelo, céu nublado brasileiro) **não medida** — os
testes são sintéticos e provam a estrutura, não o gosto.
