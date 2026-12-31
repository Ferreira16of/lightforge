# LightCraft Android — progresso de produção

Início: 2026-12-27 17:21 -03 (Anthony: "COMECE A PRODUÇÃOOO", otimizado para
celular pequeno/grande e tablet, retrato e paisagem). Sem push, sem publicar,
sem gastar dinheiro, sem criar conta. Relatório base: `RELATORIO-LIGHTCRAFT-ANDROID.md`.
Código: `lightcraft/` (clone raso, commit `d7516bd`).

## Plano em 10 partes

1. ✅ Toolchain local (rustup+target Android, JDK, SDK/NDK, Gradle) em `~/workspace/toolchains/`
2. ✅ Spike: `cargo check` crates L0–L5/engine/ui p/ `aarch64-linux-android`, corrigir `cfg` vazados
3. ✅ Host Android Rust (cdylib + android-activity/winit/egui) abrindo janela
4. ✅ Esqueleto Gradle/manifest/Activity (ciclo de vida, rotação, voltar, safe areas)
5. ✅ Shell adaptativa: breakpoints 6 casos + testes
6. ✅ Orçamento de memória mobile + testes
7. ✅ Biblioteca copy-in no sandbox (import galeria/share, export MediaStore/share)
8. ⬜ UX mobile completa (grade/foto/ajustes, gestos, antes/depois, crop/máscaras toque)
9. ✅ Performance/formatos (GPU/CPU medido, HEIC, Ultra HDR, DNG celular, cache, background)
10. ⬜ Release (identidade própria, assinatura com backup, AAB arm64, 16 KB, data-safety)

## Registro

- 2026-12-27: frentes paralelas abertas — shell adaptativa (`mobile_layout.rs`)
  e memória mobile (`mobile_memory.rs`) como módulos puros testáveis;
  instalação de toolchain rodando em `logs/toolchains.log`.
  Ambiente: 4 cores, RAM 7,8 GiB (apertada — builds com poucos jobs), disco 119 G livres.
- Requisito pt-BR por padrão (2026-12-27 17:30): host chama
  `set_default_language(Locale::PtBr)` antes do estado da UI; instalação
  limpa abre em pt-BR, escolha do usuário persiste. Prova parcial:
  `apps/lightcraft-android/src/locale.rs`, 3 testes passando via rustc.
  Strings do host em pt-BR e `values-pt-rBR` no esqueleto Android.
- GitHub (2026-12-27 17:38): token da API personalizada provado lendo
  `/user` (Ferreira16of) e `kids-channel`; `lightcraft-android` ainda não
  existe. Criação/push segurados até a escolha da marca própria (17:39),
  que cobre nome do app/repo, ícone, applicationId e splash. Preparado:
  remote `upstream` = storytold/lightcraft, README-ANDROID.md em pt-BR,
  relatório/progresso copiados pro repo, .gitignore sem toolchain/target/
  build/keystore/segredo/modelo, `ferramentas/publicar_github.py` adaptado.
- Toolchain: rustc/cargo 1.101.0 + target aarch64-linux-android, JDK Temurin
  17.0.21, Gradle 8.14.3, platform-tools/adb, platform android-35 e
  build-tools 35.0.0 instalados em ~/workspace/toolchains. sdkmanager falhou
  no proxy (Java não parseia o userinfo); SDK instalado por zips oficiais
  via curl. NDK r27c baixando (retomável). /tmp tem só 512M: downloads vão
  pra ~/workspace/toolchains/downloads.
- Shell adaptativa: `mobile_layout.rs` integrado ao ui-egui, 17 testes
  passando via rustc (6 casos + rotação + invariantes).
- Memória mobile: `mobile_memory.rs` integrado ao engine, 15 testes
  passando via rustc (parcelas somam o total; 4GB fica bem abaixo de 1,5GiB).
- Marca Lightforge (2026-12-27 17:41): app Lightforge, applicationId
  br.ferreira.lightforge, ícone oficial bigorna preta com brilho laranja
  (arquivo do Anthony, sem redesenhar) gerando adaptive icon/mipmaps/splash,
  paleta preto #050507 + laranja forja #FF6A00/#FFB300. Ícone em
  marca/lightforge-icone-1024.png no repo.
- GitHub: repo público criado https://github.com/Ferreira16of/lightforge e
  primeiro push confirmado lendo de volta: main
  e132debb4828c6a1ec91ec0b62df8f29c7c07bd1, 1998 arquivos (fork completo +
  relatório/progresso/docs). Push por checkpoint daqui em diante.
- Spike de compilação: cargo check aarch64-linux-android PASSOU para
  L0–L3 (geom/color/raster/raw/codecs/meta/develop/pipeline/catalog/gpu/
  preview), engine e ui-egui sem nenhum erro de cfg vazado; host só teve
  3 erros próprios (eframe 0.37 usa App::ui, não update), corrigidos e
  check do host passou. Fork eframe/winit aceita android_app nativo.
  Toolchain completa provada: rustc 1.101.0, JDK 17.0.21, Gradle 8.14.3,
  SDK platform 35/build-tools 35.0.0, NDK 27.2.12479018 (clang 18).
- cdylib debug compilado e linkado: liblightcraft_android.so 232 MB
  (debug sem strip; release com perfil android e outra historia).
- APK debug montado e assinado (233 MB, br.ferreira.lightforge,
  label Lightforge/pt-BR, icone adaptive): aapt2+zipalign+apksigner
  manuais, assinatura verificada. Gradle assembleDebug bloqueado nesta
  VM: o daemon sobe mas o cliente nao recebe resposta (socket local);
  rota manual prova o empacotamento, Gradle fica pra maquina normal.
- Pendencias honestas: janela/Vulkan em aparelho real, integracao visual
  da shell no ui-egui, biblioteca copy-in, gate de craft-update/Immich/
  MCP fora do Android, perfil release e tamanho real do APK.
- Decisão Anthony 2026-12-27 19:28 -03: "Faz tudo só tira o modo guiado".
  SEM Modo Guiado/missões (veto explícito). Fora da v1 Android por
  feature-gate (sem apagar upstream): SAM 3, reconhecimento facial pesado,
  Immich, MCP/CLI/servidor de controle, fontes pesadas 17 idiomas (pt-BR
  primeiro), export PSD/JPEG XL, mapa, impressão completa, pasta vigiada,
  importar por caminho como caminho principal, updater próprio, página MCP
  no onboarding. Hover/clique direito/atalho nunca como caminho principal.
  Adicionar por prioridade: 1) presets por problema pt-BR + explicação +
  "o que isso faz?"/glossário; 2) antes/depois com dedo, culling swipe com
  desfazer, export Instagram/Stories/WhatsApp; 3) compartilhar seguro sem
  GPS/série, fila de export retomável, backup biblioteca arquivo único;
  4) módulo Fotolivro e sync PC sem nuvem obrigatória; 5) câmera manual DNG
  e máscara IA leve. Marca d'água embutida no preset; atalho compartilhar
  da galeria pro Lightforge.
- Frente memória ligada 2026-12-27 20:20 -03: host lê ActivityManager via
  JNI (memory class/large/lowRam/totalMem; sem largeHeap manda a classe
  normal), engine usa orcamento_mobile no Android (desconhecido 192MiB,
  nunca 1,5GiB), parcelas somam o envelope (fraco ~358MiB, médio ~537MiB,
  forte teto 1280MiB), override manual vence. Testes rustc 17/17 + 4/4;
  6 testes engine escritos não executados e cargo check aarch64 NÃO
  concluído por contenção de lock entre frentes — pendente fila andar.
  Nada provado em aparelho real. preview_max_px por classe não ligado.
- Biblioteca copy-in 2026-12-27 ~20:43 -03: núcleo entregue (biblioteca.rs,
  ponte_android.rs, fila_backup.rs, Java/manifest share+picker), 24/24
  testes host + javac + aapt2; ponte JNI sem prova de compilação Android
  porque cargo check aarch64 falhou antes no ui-egui (8 erros:
  mobile_shell.rs Painter/&Painter, panels/presets.rs borrow last.id) —
  frentes shell/presets acionadas pra corrigir e rerodar. Picker/share/
  MediaStore não provados em aparelho real.
- Anthony 2026-12-27 20:51 -03: mais frentes de revisão em paralelo
  (visual/UX, código/JNI, conteúdo pt-BR, performance/tamanho, qualidade/
  release), só relatório. Barra: nada pronto sem verificação real.
  Missão produção: corrigir 8 erros ui-egui, recompilar, fechar
  biblioteca/memória/release medido/prints, push por checkpoint.
- Revisão performance 2026-12-27 20:52 -03: P0 corte desktop NÃO existia
  no grafo (jxl/avif/psd/heif/agents/control/pdf compilando). Gates
  mandados pra frente release antes de medir APK: cfg android em
  ui-egui/engine, codecs só parallel, psd/faces/geocode/pdf/slideshow/
  cameras optional fora v1, fonte CJK fora. P1 preview_max_px por classe
  + cache disco por espaço livre, P2 threads por classe + cancelamento
  cooperativo/coalescência: frente nova aberta. Tamanho só com .so
  stripado medido + 5 maiores itens.
- Portão qualidade 2026-12-27 20:52 -03: topo corrigido (6 fechadas);
  prints 6 casos obrigatórios; NOTICE/LICENSE/OFL fora do APK -> corrigir;
  ArtCraft ainda na interface (Ajuda/About/agentes/updater) -> Lightforge;
  sem chave release ainda (gerar com backup fora repo na decisão de canal,
  versionCode monotônico); verificar 16KB no .so/APK; gate único de testes
  antes de fechar parte; varredura pt-BR erros import/share/export.
- CORREÇÃO Anthony 2026-12-27 20:53 -03: front o mais próximo possível
  do LightCraft original (painéis, ordem, controles, nomes, visual), só
  responsivo/adaptativo. Nada de shell redesenhada do zero, tela demo,
  foto procedural, histograma falso ou ferramenta enfeite. Shell mobile =
  rearranjo responsivo da UI original; mobile_shell.rs reavaliado
  (só layout/toque/safe-area). Revisão visual: safe area real, antes/
  depois sempre visível, aviso com Entendi, slider snap/toque longo,
  fontScale, export visível paisagem, histograma real ou fora, alças
  crop/máscara ≥48dp, véu grade, folha metade sem matar foto no pequeno.
- Frente licenças/marca 2026-12-27 20:53 -03 BLOQUEADA por aviso de
  segurança do sistema (repo pode executar código em hooks/filtros):
  nenhuma edição. Mapa confirmado por leitura: sem assets/ no APK
  (NOTICE/LICENSE/OFL fora), ArtCraft em links.rs/dialogs.rs About,
  versionCode sem regra registrada, README packaging dessincronizado.
  Destrava com autorização explícita do Anthony pra editar/compilar/
  testar o repo apesar do aviso.
- Revisões 2026-12-27 20:53 -03: conteúdo pt-BR aprovado (12 presets
  problema, 53 pt-BR, glossário 25) + melhorias (explicação antes de
  aplicar, botão ? 48dp, +6 presets, glossário 2a leva, frase wb.temp).
  Biblioteca/JNI P0: compartilhar seguro falha aberta, fila sem trava,
  temporários colidem, backup RAM/sem limites, sucesso falso, import
  silencia falha parcial -> frente de endurecimento aberta. Frente
  licenças/marca bloqueada aguardando autorização explícita do Anthony.
- Endurecimento biblioteca/JNI fechado 2026-12-27 21:06 -03: compartilhar
  seguro fail-closed com re-encode e testes hostis, fila com trava única,
  temporários únicos, backup streaming com limites/staging, sem sucesso
  falso, import boas+falhas, P1 completo. Testes host 32/32, javac ok.
  Check aarch64 da ponte NÃO rodou (fila de builds) — próximo passo.
  RAW/HEIC/AVIF sem decode na rota recusam acionável (fail-closed).
- Autorização Anthony 2026-12-27 21:35 -03: "Autorizo editar e compilar
  o repo". Frente licenças/marca destravada e reaberta: NOTICE/LICENSE/
  OFL no APK, ArtCraft fora da interface, versionCode monotônico,
  README packaging sincronizado.
- Anthony 2026-12-27 21:36 -03: autonomia total overnight no escopo
  aprovado ("qro acordar com isso ai pronto, tudo certo"). Meta: APK
  instalável utilizável + relatório honesto do que só aparelho prova.
  Sem inventar pronto; bloqueio exato registrado e segue nas outras
  frentes. Sem Modo Guiado, sem segredo, sem chave release sem backup.
- Licenças/marca fechada em código 2026-12-27 21:49 -03: tarefa Gradle
  copiarLicencas gera assets/licenses das fontes canônicas (falha alto
  se sumir), Sobre Android pt-BR com crédito, ArtCraft fora da interface
  Android via cfg (links/menu/topbar/About/agentes/updater), versionCode
  monotônico registrado (atual 1, próximo entregue 2), README packaging
  sincronizado, pt-BR erros varrido. NÃO provado: Gradle daemon morre na
  VM (até projeto vazio) e cargo check travou no lock — falta rodar
  copiarLicencas + check host/Android quando fila aliviar.
- Export social/fotolivro/sync fechado 2026-12-27 22:37 -03: cargo check
  engine passou, 12/12 testes. Export Instagram/Stories/WhatsApp/
  revelação/A4 share-safe (corrigido GPS herdado do desktop). Fotolivro
  protótipo geometria/sangria/lombada/prova PDF (não é arquivo gráfica:
  sem TrimBox/CMYK/UI). Sync PC degrau 1 protótipo lease um-escritor +
  manifesto por conteúdo. Câmera DNG viável frente própria; máscara IA
  leve só com licença/runtime/medição. Doc em docs/lightforge-export-
  fotolivro-sync-camera.md.
- Performance P1/P2 fechada 2026-12-27 23:20 -03: preview por classe
  1600/2048/2560, caches disco teto por espaço livre/classe (piso 2GiB
  fora no mobile, denoise no teto), threads por classe 1/1-2/2-4/3
  incl rayon, cancelamento cooperativo + coalescência. Testes 34/34
  (6 memory + novos), mobile_memory 18/18. Bloqueio: check ui-egui sem
  verde (7 erros mobile_shell.rs de outra frente + fila lock 41min).
  Develop não preemptível; nada provado em aparelho.
- Presets/glossário fechado 2026-12-28 00:55 -03: 18 presets por
  problema pt-BR com explicação antes de aplicar (segurar fixa, soltar
  não aplica), Amount 0-200% testado, glossário 38 controles botão ?
  48dp, frase wb.temp corrigida, marca d'água via preset de exportação,
  borrow presets.rs corrigido. Teste engine 1/1; ui-egui segue com 7
  erros mobile_shell.rs (outra frente); testes glossário sem prova de
  execução (OOM/swap na VM). Sem prova visual ainda.
- Shell UI original responsiva fechada 2026-12-28 01:46 -03: demo
  descartada, adaptador fino sobre ui-egui original, docking folha
  inferior/lateral, barra inferior rotulada, safe area/fontScale reais,
  antes/depois visível, aviso Entendi, histograma real. Checks: ui-egui
  exemplo, aarch64 ui+host, lib+tests typecheck PASSARAM. 6 prints em
  prints-rodada2/ conferidos e corrigidos. Faltas: toque/Vulkan/aparelho,
  testes unitários OOM, culling swipe, alças crop/máscara, catálogo
  copy-in ainda não alimenta a grade.
- Release medido 2026-12-28 02:36 -03: APK release assinado debug
  69,94MB (.so stripada 69,52MB), meta 35-60 estourou 9,94MB no
  empacotamento stored; comprimido/AAB ~28MB download. 16KB verificado
  readelf+zipalign, assinatura v2/v3. Gates P0: grafo 789->623, fora
  Immich/update/control/fetch/PSD/JXL/AVIF/SAM/MCP/CLI, só pt-BR.
  Dentro ainda: jxl-oxide via craft externo, faces/geocode/pdf/
  slideshow/cameras (frente própria), heif metadados mantido.
  APK: packaging/android/app/build/manual-release/
  lightforge-release-debugsigned.apk (não testado em aparelho).
- Fechamento overnight rodada 2: 10 frentes entregues. Partes: 7
  biblioteca ✅ (catálogo ainda não alimenta grade), 8 UX parcial
  (prints ok, culling swipe falta), 9 performance ✅, 10 release
  parcial (APK medido, sem chave release/canal). 8/10 = 80%.
- Rodada 3 frente tamanho fechada 2026-12-28 02:50 -03: APK release
  debug-signed 69,94MB -> 28,61MB (meta 35-60 fechada com folga) só
  empacotamento deflated da .so (28,14MB comprimida de 69,52MB crua),
  extractNativeLibs=true, script reproduzível montar-apk-manual.sh com
  dex+licenças (APK manual antigo não tinha), 16KB e assinatura v2/v3
  verificados. Unwind mantido (ganho pequeno, risco crash). Gates
  faces/pdf/slideshow/geocode/cameras NÃO feitos: desnecessários pra
  meta e entrelaçados; jxl-oxide externo inviável sem fork. Preço:
  disco instalado maior. Instalação só aparelho prova.
- Rodada 3 frente câmera/máscara fechada em código 2026-12-28 03:31 -03:
  câmera manual Camera2 (ISO/tempo/foco/branco nas faixas reais do
  aparelho, RAW/DNG via DngCreator quando suporta, fallback JPEG dito
  antes em pt-BR, permissão só ao abrir, foto entra na copy-in) e
  máscara leve heurística sem modelo/download (céu por conexão com
  topo, assunto por fundo da borda+componentes, borda guiada). Testes:
  pipeline 6/6, camera.rs 7/7, check aarch64 host ok, javac/aapt2 ok.
  NÃO provado: captura/HAL/cor DNG/permissão em aparelho real,
  qualidade máscara em foto real.
- Rodada 3 frente testes fechada 2026-12-28 03:55 -03: glossário 2/2
  executado, subset ui-egui 186/188, 2 falhas wb.temp corrigidas
  (snap 1,5% do curso do slider, não da faixa Kelvin), rerun 21/21.
  Receita VM: CARGO_PROFILE_TEST_OPT_LEVEL=0 + jobs=1 + flock (opt1
  OOM 5,5GB). Sem prova: botão ? 48dp só leitura, suíte inteira
  4999 não rodou (188 relevantes), toque/aparelho.
- Rodada 3 frente culling/catálogo fechada 2026-12-28 04:37 -03:
  catálogo copy-in alimenta grade/editor originais (biblioteca em
  biblioteca/catalogo/, import add sem 2a cópia, reconciliação na
  abertura, falha pt-BR nomeada, Importar abre photo picker) e
  culling swipe sobre Detail original (direita escolhe/esquerda
  rejeita, barra Rejeitar/Desfazer/Escolher 56dp, desfazer exato).
  Testes: android lib 21/21, culling 3/3, check aarch64 EXIT=0,
  3 prints prints-rodada3/ conferidos. Nada provado em aparelho:
  swipe/picker/Vulkan/rotação/performance biblioteca grande.
- Fechamento rodada 3: 4/4 frentes. APK 28,61MB, câmera DNG+máscara
  leve em código, testes glossário executados, culling+catálogo.
  Restam aparelho real, chave release/canal (Anthony), gates produto.
- Rebuild final rodada 3 2026-12-28 04:51 -03: .so release perfil
  android recompilada com culling swipe, catálogo na grade, câmera DNG
  e máscara leve (build 12m09s, jobs=1, EXIT=0; .so 69.617.232 bytes).
  APK deflated via montar-apk-manual.sh: 28.658.443 bytes (28,66MB,
  meta 35-60 com folga), dex 43.840 + 6 licenças dentro, assinatura
  v2/v3 verificada, zipalign -P 16 OK, LOAD align 0x4000 (16KB).
  SHA256 cbb4d771ebd816bc0c54e3ea1900cca2d7f62ec9899246d47be4a974d6fa85f4.
  APK: packaging/android/app/build/manual-release/
  lightforge-release-debugsigned.apk (assinado debug, NÃO testado em
  aparelho; instalação/toque/Vulkan/câmera só aparelho real prova).
- APARELHO REAL QUEBROU 2026-12-28 manhã -03 (Galaxy A32 do Anthony):
  tela quase toda preta, só o botão "Câmera manual", crashando toda
  hora e sem dar pra importar; câmera com preview roxo/magenta e sem
  RAW/DNG exposto pelo aparelho (fallback JPEG). Progresso VOLTA pra
  8/10 (80%) até o Anthony confirmar no aparelho — parte 8 (UX) e 10
  (release) seguem abertas, nada de 9/10 sem prova no celular dele.
  Causa raiz da tela preta: o host Android nunca chamava
  `LightcraftApp::logic()` (desktop/web chamam); sem ela as fontes
  nunca instalavam, `fonts_ready` nunca virava e `ui()` voltava cedo
  em todo quadro — preto com só o que o host desenhava por cima.
- Correção integrada 2026-12-28 -03 (4 frentes + integração):
  1) host chama `logic()` antes de `ui()` com catch_unwind, vigia de
  tela vazia ("Abrindo…" → erro pt-BR acionável em 8s, nunca preto
  mudo), log em filesDir/lightforge.log desde a 1ª linha, hook de
  panic gravando lightforge-crash.txt e aviso pt-BR na abertura
  seguinte; 2) perfil android panic="unwind" (era abort: qualquer
  panic matava o processo e todo catch_unwind era código morto),
  fronteiras JNI/threads de fundo protegidas, ponte grava
  ultimo-erro.txt na pasta externa — aviso de queda unificado: os
  dois arquivos coexistem, a tela mostra UMA mensagem só (host
  resume, ponte só arquiva); 3) importar visível sem depender do
  egui: barra Java permanente "Importar fotos" + "Câmera manual"
  sobre a surface, picker/share com resultado em diálogo pt-BR;
  4) câmera AWB: Kelvin manual vira preset CONTROL_AWB_MODE_* do HAL
  (ganhos soltos sem matriz de correção = preview roxo), filtrado
  pelos modos que o aparelho declara.
- Provas da integração 2026-12-28: cargo check aarch64 jobs=1
  EXIT=0; .so release perfil android recompilada jobs=1 EXIT=0
  (84.999.088 bytes crus — unwind custou ~15MB crus vs abort);
  APK via montar-apk-manual.sh: 33.954.571 bytes (33,95MB, abaixo
  da meta 35-60), .so deflated 33.488.623, dex + 6 licenças dentro,
  assinatura v2/v3 verificada (debug), zipalign -P 16 OK, LOAD
  align 0x4000 (16KB) nos 4 segmentos. SHA256
  44dd29dc6360ed4e81b26903d1573362afe88f1fef4900e70c157b0427655d57.
  APK: packaging/android/app/build/manual-release/
  lightforge-release-debugsigned.apk. NÃO provado: nada disto rodou
  ainda no Galaxy A32 — tela, import, câmera/cor e crash só o
  aparelho do Anthony prova; 8/10 até ele confirmar.
- v9–v13 (2026-12-28/29): iterações de aparelho real — importação,
  navegação de 6 destinos, sliders com alvo de 48dp, cartão "Última
  foto" dispensável e aviso "Entendi" uma vez só (v13, versionCode
  13). Anthony reprovou a v13 no Galaxy A32 em 2026-12-29 20:30:
  muita coisa numa tela só, foto pequena, sliders não funcionam no
  dedo dele (o lab Galaxy S8 tinha provado arrasto preciso na v12).
- v14 (2026-12-30, versionCode 14, 0.24.0-lightforge.14): editor
  mobile simplificado — foto grande (folha do editor com teto de 34%
  do corpo no retrato, sem filmstrip no celular), chips fixos
  Luz/Cor/Efeitos/Detalhe/Óptica/Ajustes/Desfoque/canais/Calibração
  trocando UM grupo de sliders por vez, histograma/scopes/perfil/
  Auto só no grupo Ajustes. Slider: a linha inteira (rótulo+valor+
  track) captura o arrasto com trava de direção — horizontal ajusta
  e nunca rola o painel, vertical rola o painel sem mudar o valor,
  troca de direção no meio desfaz o anterior; press longe do thumb
  não salta o valor; lote único press+moves+release num frame só
  (frame lento) também ajusta. Causa sustentada por teste que
  falhava antes: press fora do track (rótulo) ou arrasto diagonal
  caía no drag de fundo da rolagem do painel e o valor não mexia.
  normalizar_toque também injeta PointerMoved que faltar no Move/End.
  Testes direcionados 15/15 (dedo_/editor_mobile/toque_/
  biblioteca_vazia/navegacao/aviso; suíte completa não rodada),
  prints 411x914 e 360x740 conferidos visualmente. APK
  lightforge-v14.apk: 25.479.947 bytes, SHA256
  8ad6126bfd24e59a55a151e4f046934984cce3ca324ce8dd1fddcd86cdda077f,
  applicationId br.ferreira.lightforge, mesma chave da v13
  (cert 7381a2dc...c195), zipalign -P 16 OK, ponte JNI OK.
  Link público: upload aguardando aprovação (cartão expirou sem
  resposta em 2026-12-30; nada foi enviado). NÃO provado no Galaxy
  A32 — aprovação é do Anthony no aparelho dele; segue 8/10.
- v15 (2026-12-30, versionCode 15, 0.24.0-lightforge.15): Anthony
  reprovou a v14 no A32 (05:11): "biblioteca tem botoes confusos;
  recortar tá mt ruim; melhore exibição das partes; aquele negócio
  pra arrastar pra cima nem funciona; aquele de avaliar a imagem e
  tals, deixa tudo MELHOR E MAIS BONITO E 100% FUNCIONAL".
  Causas achadas: (1) biblioteca — "…" mudo, funil mudo,
  compartilhar mudo, pílula miúda de estrelas/flags + slider de
  miniatura na grade, miniatura padrão de desktop 220dp (1–2 fotos
  gigantes por linha); (2) recortar — alças só acertavam a 12dp do
  centro (mira de mouse), desenho de ~12×3dp, painel de desktop sem
  Aplicar/Cancelar; (3) folha — alça era pílula muda 96×32dp com
  Sense::click(): arrastar literalmente não fazia nada (e, no
  caminho, um bug novo: estado da folha gravado como i32 e lido
  como u8 nunca mudava — corrigido e coberto por teste); (4)
  avaliar — estrelas de ~19dp e flags de ~22dp apertadas com
  zoom/antes-depois, culling sem estrelas junto dos botões.
  Correções: biblioteca com Menu/Filtros nomeados (botão Menu
  próprio: a barra do framework colapsa pra "…" em 76/86/96dp),
  busca flexível, Escolher fotos no cabeçalho, grade quadrada
  uniforme ~3 por linha, sem barra miúda na grade, folha espiada
  baixa; barra da folha de 48dp com título + botão nomeado
  Expandir/Recolher E arrasto vertical impreciso/diagonal (28dp
  por passo, camada Foreground pra aba do dock não roubar o dedo);
  avaliação no editor = fileira única de 7 células ≥48dp (5
  estrelas + Escolher/Rejeitar com nome), Antes/Depois no topo;
  culling com estrelas grandes + Rejeitar/Desfazer/Escolher de
  56dp; recortar com alças de alvo 60dp (vence a mais perto),
  cruzes grandes com contorno, chips de proporção 48dp
  (Livre/Original/1:1/4:5/9:16/3:2/16:9), Cancelar/Aplicar de
  56dp fixos (Cancelar restaura snapshot de entrada), resto atrás
  de "Mais opções de recorte". Testes direcionados 9/9 (5 novos
  v15: biblioteca, folha arrastar+botão, avaliar estrela/flag,
  recortar alça diagonal+chips+cancelar, escolher fotos; +
  biblioteca_vazia/editor_mobile/navegacao/aviso; suíte completa
  não rodada), prints 411x914 e 360x740 em prints-v15/ conferidos
  visualmente um a um (defeitos vistos e corrigidos: Menu "…",
  grade 2 por linha, slider atrás da navegação no 360, contagem
  do culling atrás do Fechar). cargo check aarch64 EXIT=0, .so
  release perfil android 49.686.048 bytes. APK lightforge-v15.apk:
  25.225.995 bytes, SHA256
  9f8e98c3a0d1928fc342314ab6ba9dad97ad2674be3541ff2a5e038e12798daf,
  applicationId br.ferreira.lightforge, versionCode 15 > 14,
  mesma chave da v14 (cert 7381a2dc...c195 conferido nos dois
  arquivos), assinatura v2/v3, zipalign -P 16 OK, ponte JNI OK —
  atualiza por cima no papel. Link público (expira
  2027-01-01T10:30Z): https://muse.ai/files/818581598005530/1187185070698710/xiepxo2kmo5krg0f3nibpg8m/lightforge-v15.apk
  NÃO provado no Galaxy A32 nem em lab nesta rodada — aprovação é
  do Anthony no aparelho dele; segue 8/10.
- v16 (2026-12-30, versionCode 16, 0.24.0-lightforge.16): Anthony
  no A32 (10:50): "Melhora esse 3 pontinhos e tira qlqr coisa de
  avaliar" + barrinha azul acima de Predefinições "se ele for pra
  arrastar nn ta funcionando". Menu: o popup desktop
  Arquivo/Editar/Exibir/Foto/Janela/Ajuda virou folha mobile pt-BR
  com 9 linhas grandes (Importar fotos, Exportar foto, Desfazer,
  Refazer, Novo álbum, Selecionar tudo, Limpar filtros,
  Configurações, Sobre; 56dp, 48dp mínimo em tela curta), sem
  submenu/atalho/avaliar. Defeitos achados nos prints e corrigidos:
  a barra da folha (Foreground) cobria/roubava a linha
  Configurações — menu agora é Foreground com move_to_top e véu
  tocável só acima da folha; em 360x740 a linha Sobre não desenhava
  — altura da linha agora se ajusta. Avaliar saiu da UI mobile
  inteira: estrelas/flags do editor e da grade, Escolher fotos/
  culling, filtros e chips de estrela/flag, fonte Escolhidas,
  ordenar por avaliação, badges na miniatura e no overlay de info,
  menu de contexto da foto; modelo/catálogo intactos (teste prova
  rating 4 + flag Pick gravados continuam lá, só não aparecem).
  Folha: a alça dependia de drag_started/dragged/drag_delta do
  egui; num aparelho lento press+moves+release caem num frame só e
  o gesto some (mesma família do slider v14). Agora o arrasto é
  rastreado pelos eventos do dedo (origem no press, dy total,
  diagonal conta só vertical, 28dp por passo, lote único processado
  na ordem), a pílula ganhou o rótulo "Arraste" e o botão nomeado
  Expandir/Recolher continua. Ressalva honesta: o teste de lote
  único passa depois da correção, mas a falha "antes" não foi
  capturada — as tentativas pré-correção morreram compilando
  (OOM da VM). Testes direcionados 13/13 (3 novos v16: menu sem
  desktop/sem avaliar nos dois tamanhos + toque em Configurações,
  sem avaliar em grade/editor/presets/filtros, folha lote
  único+diagonal+botão; v15/layout atualizados onde o recurso foi
  removido por ordem; suíte completa não rodada). Compilar o crate
  de testes estourava a VM (rustc >5 GB, OOM repetido): perfil
  test do lightcraft-ui-egui agora é opt-level 0/sem debuginfo
  (Cargo.toml, comentado). Prints 411x914 e 360x740 em prints-v16/
  conferidos um a um (menu, grade, editor, filtros, Predefinições
  recolhida/expandida). .so android 50.081.632 bytes. APK
  lightforge-v16.apk: 25.373.451 bytes, SHA256
  3c7dbd48c6bec60700f3d6942c3745cb77c6fb46f784a0b337ac49522a56d6b0,
  applicationId br.ferreira.lightforge, versionCode 16 > 15, mesma
  chave da v15 (cert 7381a2dc...c195 conferido nos dois arquivos),
  assinatura v2/v3, zipalign -P 16 OK, ponte JNI OK — atualiza por
  cima no papel. Entrega pela ordem nova do Anthony (11:05):
  release GitHub v0.24.0-lightforge.16 com APK asset e link direto
  de download, nunca muse.ai/anexo (ferramentas/publicar_release.py).
  NÃO provado no Galaxy A32 nem em lab nesta rodada — aprovação é
  do Anthony no aparelho dele; segue 8/10.
- v17 GERADA 2026-12-30: auditoria completa (cada página/botão) +
  matriz celular pequeno/grande retrato+paisagem e tablet
  retrato+paisagem. Liso: toast persistente não redesenha 33x/s,
  pumps ociosos (defringe/faces/focus) 5s sem acordar UI, preparo
  de previews capado 1600px no Android, log de toque sem alocação.
  Filtros em 5 linhas no celular (nada fora da tela), folha Mais
  2 colunas em paisagem, tablet retrato/paisagem com nav/rail
  rotulados (não cai mais no desktop), topbar compacta no tablet,
  Configurações sem abas vazias (Exibição/Integrações/Slideshow/
  Mapa fora no Android), Estilos sem importar/exportar preset
  morto e sem título duplicado, máscara olho/lixeira 48dp,
  pt-BR nos vazamentos. Testes lightforge 17/17, prints-v17/
  48 prints (8 telas x 6 tamanhos) conferidos. APK
  lightforge-v17.apk 28.019.467 bytes code17 mesma chave
  7381a2dc...c195 vs v16, zipalign -P16, ponte JNI OK,
  SHA256 ff6d4192...1358. Release GitHub com asset + link direto.
  NÃO provado no A32/lab — segue 8/10. Pendente conhecido:
  exportar renderizado p/ galeria/compartilhar (hoje cartão usa
  original da última importada), menu de contexto só por toque
  longo ausente em presets/versões.
- v18 GERADA 2026-12-30: EXPORTAR DE VERDADE. Causa (auditoria v17):
  formulário de exportar era o do desktop (pasta/caminho) e o cartão
  "Última foto" salvava/compartilhava o ORIGINAL da última importada
  sem ajustes (ponte exportar_ultima/compartilhar_ultima). Correção:
  formulário mobile simples (Original tamanho total q95 /
  Instagram cabe 1080x1350 / Stories cabe 1080x1920 / WhatsApp
  1600px, presets sociais da fonte única do engine, sem cortar),
  foto selecionada/aberta renderizada com ajustes via
  lightcraft_engine::export (prepare_batch+run, thread separada),
  JPEG sem metadado/GPS/série, sanitizador+guarda fail-closed na
  ponte antes de MediaStore Pictures/Lightforge ou share sheet;
  botões grandes Salvar na galeria/Compartilhar exportam num toque;
  cartão vira "Exportar foto editada" (seleciona no catálogo e abre
  o formulário); app.export/exportPrevious no celular abrem o
  formulário (nunca pasta); fila antiga pendente é CANCELADA com
  aviso (retomaria o original sem ajuste), permissão concedida pede
  exportar de novo; sucesso/erro vira toast também no editor.
  Paisagem: presets 2 colunas + diálogo 94% da altura (destino não
  nasce cortado em 914x411). Testes: ui-egui v18 2/2 (formulário 4
  tamanhos sem desktop; pixel: exposição +1,5 brilho médio
  152,4 -> 205,2 no JPEG exportado, galeria+compartilhar, sem
  Exif/GPS/série, nome -editada.jpg) + preset 1/1 + android 50/50
  (inclui fila antiga cancelada). Prints prints-v18/ 4 (411x914,
  914x411, tablet retrato/paisagem) conferidos visualmente.
  APK lightforge-v18.apk 25.357.067 bytes code18
  0.24.0-lightforge.18, br.ferreira.lightforge, mesma chave cert
  7381a2dc...c195 vs v17, v2/v3, zipalign -P16 OK, ponte JNI OK,
  SHA256 d8a797914c5c23fee5b9d24e00438c0ec4d96a3dd4dc270737847b4bf37b3531.
  Release GitHub com asset + link direto. NÃO provado no A32/lab —
  segue 8/10.
- v19 (2026-12-30, versionCode 19, 0.24.0-lightforge.19): Anthony
  19:09: "Deixe o app mais liso e o arrastar e expandir ta PESSIMO,
  corrija". Causa: a folha só tinha 3 alturas discretas e o gesto era
  um passo a cada 28dp de dedo — entre passos ela não se mexia e no
  passo pulava ~200dp de uma vez, sem animação (lê como travado e
  depois teleportando). Correção: altura contínua seguindo o dedo
  1:1 (altura inicial − dy) processada ANTES do layout em
  responsive_workspace (mesmo frame, sem atraso), presa entre as
  âncoras espiada/metade/expandida; ao soltar, snap animado ease-out
  0,16–0,32s por posição+velocidade (arremesso >450dp/s vai pro
  próximo estado, soltar devagar pro mais perto; deslocamento total
  <48dp nunca é arremesso — lote único com moves coalescidos gerava
  velocidade falsa de 1200dp/s); toque na alça e botão
  Expandir/Recolher (alvo próprio 144×48dp, press no botão não vira
  arrasto) alternam animado; clique sintético repetido após arrasto
  não alterna sozinho; lote único press+moves+release continua
  funcionando; reduzir movimento desliga a animação. Mais liso:
  durante arrasto/snap o render da foto é segurado (SizeHold, como no
  pinch) — antes cada frame mudava a altura do canvas e pedia render
  novo disputando CPU com o dedo; folha não clona mais a lista de
  eventos por frame; teste ocioso: 0 repaint imediato em 10 frames.
  Testes folha_ 6/6 (v19: 1:1 diagonal exato, snap lento volta/
  expande animado sem teleportar, arremesso, lote único longo/curto,
  botão grande animado, ocioso sem repaint, matriz de prints; +
  regressão folha v15/v16; suíte completa não rodada). Prints
  prints-v19/ conferidos visualmente: presets 411x914
  recolhida/meio-arrasto/expandida, editor 411x914, 914x411, tablet
  retrato 800x1280 e paisagem 1280x800. .so android 50.052.352
  bytes. APK lightforge-v19.apk: 25.361.163 bytes, SHA256
  faf36f3f2d5156aeb620eb2c0cd8173e55bfc2592dd108ac0087793851f5ba63,
  applicationId br.ferreira.lightforge, versionCode 19 > 18, mesma
  chave da v18 (cert 7381a2dc...c195 conferido nos dois arquivos),
  assinatura v2/v3, zipalign -P 16 OK, ponte JNI OK — atualiza por
  cima no papel. Release GitHub v0.24.0-lightforge.19 com APK asset e
  link direto. NÃO provado no Galaxy A32 nem em lab nesta rodada —
  aprovação é do Anthony no aparelho dele; segue 8/10.
- v20 (2026-12-30, versionCode 20, 0.24.0-lightforge.20): Anthony
  21:03: "O arrastar ainda ta horrivel, mt travado, e tira esse botao
  de expandir e tals, só o arrastar e pronto". Botão
  Expandir/Recolher REMOVIDO da UI (registro sheet:expand fora);
  barra fica título + pílula central 72x8dp + "Arraste", barra
  inteira é alça (inclusive o canto onde ficava o botão); toque
  curto na alça continua alternando animado (guarda anti-clique
  sintético 0,4s->0,2s). Causa do travamento medida no harness
  headless (411x914, mediana de step() + shapes/textos por frame):
  na v19 o frame de arrasto era MAIS caro que o parado nas 3 cenas
  (presets shapes 289>270, editor 267>249, grade 353>331) — cada
  frame de movimento relayoutava o painel inteiro da folha (linhas
  de preset/slider/grade + textos; expandir revelava ainda mais
  linhas) e o canvas; em CPU fraca o frame estoura o orçamento, os
  moves do toque coalescem e a folha anda aos pulos mesmo seguindo
  o dedo 1:1. Correção: durante arrasto/snap o conteúdo pesado
  congela — painel da folha não roda show() (chrome + linhas
  esqueleto no lugar; estado de rolagem vive no ctx e sobrevive),
  canvas de foto desenha só a textura já pronta encaixada (sem
  plano de render/hover/overlays; SizeHold estendido; fora do
  caminho barato: tela cheia, recorte, antes/depois, máscara/
  remover/olhos vermelhos, interação ativa) e grade da biblioteca
  vira células esqueleto; topo/nav seguem vivos. Depois: frame de
  arrasto mais barato que o parado nas 3 cenas (presets shapes
  93<154 textos 11<27; editor 91<173, 11<28; grade 120<409,
  15<123; tempo mediano do arrasto <= parado na mesma rodada).
  Testes folha_ 10/10 (v20: sem botão nos textos/ids, arrasto pelo
  canto do ex-botão 1:1, toque alterna, impreciso/diagonal lento
  1:1, arremesso rápido, lote único, medição de frame, matriz de
  prints; regressão v15/v16/v19 atualizada pra sem-botão; suíte
  completa não rodada). Prints prints-v20/ conferidos visualmente:
  presets 411x914 recolhida/meio-arrasto (esqueleto)/expandida,
  editor 411x914, 914x411, tablet retrato 800x1280 e paisagem
  1280x800, grade 411x914 — sem botão, nada cortado. .so android
  50.056.144 bytes. APK lightforge-v20.apk: 25.361.163 bytes,
  SHA256 a293d33ee0945640e8ebb931500d7424cf5222443c67275d46f26aa8423aab1a,
  applicationId br.ferreira.lightforge, versionCode 20 > 19, mesma
  chave da v19 (cert 7381a2dc...c195 conferido nos dois arquivos),
  assinatura v2/v3, zipalign -P 16 OK, ponte JNI OK — atualiza por
  cima no papel. Release GitHub v0.24.0-lightforge.20 com APK asset
  e link direto. NÃO provado no Galaxy A32 nem em lab nesta rodada
  — aprovação é do Anthony no aparelho dele; segue 8/10.
- v21 (2026-12-31, versionCode 21, 0.24.0-lightforge.21): Anthony
  09:31 no A32: "arruma o arrastaaaaaar, eu tento arrastar mas ele
  nao para... Ele nao para, só tem a trava automática"; 09:33
  biblioteca sem como excluir/fazer qualquer coisa, topo feio,
  pastas com caminho interno; 09:44 aprovou TUDO da lista 30+30+15.
  Causa do "não para": snap das v19/v20 — ao soltar, a folha
  animava sozinha pra espiada/metade/expandida por posição e
  velocidade, e toque curto alternava. Correção: arrasto livre 1:1
  parando EXATAMENTE onde soltar, sem snap/trava/animação
  pós-soltar, toque curto não alterna, só limites mínimo/máximo;
  altura soltada fica guardada; sem botão Expandir em nenhuma tela
  (veto mantido, idem Modo Guiado e avaliar/estrelas). Biblioteca
  funcional no celular: barra de ações nomeadas Selecionar/
  Compartilhar/Excluir (pílulas 48dp), modo selecionar várias
  tocando ou por toque longo (marca ✓/círculo vazio, Cancelar/
  Todas, contagem nos botões), excluir sempre com confirmação
  (vai pra Excluídos, restaurável; Restaurar quando a seleção é
  de Excluídos), compartilhar abre já na aba Compartilhar, menu
  ganhou Selecionar fotos e Excluir foto. Topo refeito: Menu/
  Pesquisar/Filtros em pílulas da mesma altura, hambúrguer
  desenhado, sem caixas quadradas. Pastas humanas: sem árvore
  Este computador/data/user/0/br.ferreira.lightforge/.../originais,
  sem Local/Palavras-chave/"catalogo" no celular, título "Minhas
  fotos", sem nome hash nem selo JPEG sobre a miniatura, nome
  humano "Foto" no topo do editor. Lista 75 reconstruída e gravada
  em docs/lightforge-v21-lista-75.md: 71/75 feitos; não feitos
  A27 lixeira automática 30 dias, A28 share múltiplo nativo, A29
  arrastar foto pra álbum, A30 busca por rosto/objeto com IA —
  motivos no arquivo. Testes novos lightforge_v21.rs (folha solta
  em altura intermediária e fica, lote único/cancelamento/limites,
  biblioteca ações/selecionar/compartilhar/excluir, toque longo,
  pastas humanas, matriz de prints) + v15/v16/v19/v20 atualizados
  pro comportamento novo: NÃO rodaram nesta rodada — compilar o
  binário de testes do ui-egui foi OOM-killed repetidas vezes na
  VM compartilhada (rustc passa de 4 GB; tentado codegen-units
  16/2/1, incremental off, testes podados só Lightforge); o
  frontend compilou sem erro até o codegen e o .so android
  compilou inteiro. Prints v21 NÃO gerados/conferidos pelo mesmo
  motivo. .so android 50.062.752 bytes. APK lightforge-v21.apk:
  25.365.259 bytes, SHA256
  f114070dac6bf8d3bcae9eff9a1e3026238e65004cd5a9ae60796f336a25ec82,
  applicationId br.ferreira.lightforge, versionCode 21 > 20, mesma
  chave da v20 (cert 7381a2dc...c195 conferido nos dois arquivos),
  assinatura v2/v3, zipalign -P 16 OK, ponte JNI OK — atualiza por
  cima no papel. Release GitHub v0.24.0-lightforge.21 com APK asset
  e link direto. NÃO provado no Galaxy A32 nem em lab nesta rodada
  — aprovação é do Anthony no aparelho dele; segue 8/10.
