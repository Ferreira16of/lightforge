# Presets por problema, glossário e marca d'água (Lightforge, rodada 2)

Decisão do Anthony (2026-12-27): sem Modo Guiado/missões. Em vez de ensinar por
missão, o app responde na hora: preset nomeado pelo problema, explicação do que
mudou e "o que isso faz?" em cada controle principal.

## Presets por problema

Grupo **Corrigir um problema** (`Fix a Problem`), primeiro da lista de presets
embutidos (`crates/engine/src/presets.rs::builtin`), 18 presets: Céu estourado,
Rosto escuro, Foto amarelada, Foto azulada, Foto sem vida, Ruído à noite,
Contraluz, Foto escura, Pele avermelhada, Foto lavada (neblina), Cantos
escuros, Falta nitidez, Grama verde neon, Céu cinza sem cor, Brilho no rosto,
Foto estourada, Sombra dura no rosto, Comida sem apetite.

- São presets normais do sistema existente: `settings` parcial, só os campos que
  nomeiam mudam, **Quantidade (Amount) 0–200 %** escala exatamente esses campos
  (50 % = metade do caminho, provado em teste). Nenhum corta, mascara ou mexe em
  geometria.
- Cada um tem explicação curta em pt-BR e inglês
  (`PROBLEM_EXPLANATIONS`/`preset_explanation`), mostrada no painel de Presets
  junto do slider de Quantidade logo depois de aplicar, e exposta em
  `presets.list` como `description`/`descriptionPtBr`. A explicação diz o que
  mudou e o cuidado ("se a pele ficar de plástico, diminua a Quantidade").
- Nome em inglês é a chave de tradução (regra da casa); em pt-BR aparece o nome
  pelo problema. Outros idiomas caem no inglês até traduzirem.

## Glossário "o que isso faz?"

`crates/ui-egui/src/widgets/glossario.rs`: texto simples pt-BR (+ inglês) pros
controles principais — Quantidade do preset/perfil, balanço de branco, luz (6),
vibração/saturação, textura/clareza/névoa, vinheta, grão, nitidez/máscara,
ruído luminância/cor, denoise IA, vinheta de lente, curva (claras/escuras) — e
entradas compartilhadas pras bandas do misturador de cores e rodas de
color grading (toda banda responde).

Na UI, cada slider com entrada ganha um botão **?** tocável (48×48 dp, hover não
existe no celular) que abre a explicação embaixo do controle
(`widgets/slider.rs::field_on`). Controle sem entrada mantém a linha exata de
antes. O ? nunca some em painel estreito: o slider fica com a largura que sobra.

## Marca d'água embutida no preset

O formato atual **não** permite embutir marca d'água num preset de revelação
sem mentir: `Preset.settings` é um parcial de `DevelopSettings` (revelação);
marca d'água é opção de **exportação** (`ExportOptions.watermark`,
`crates/engine/src/export/watermark.rs`). Nomear `watermark` dentro de
`settings` seria ignorado na aplicação — o preset prometeria e não entregaria.

Rota compatível, já implementada: preset de exportação embutido **JPEG com
marca d'água** (`export::builtin_presets`), cujos params já carregam o objeto
`watermark` que o formato de exportação entende. O texto é `{copyright}` com
photo tags: usa o copyright dos metadados da foto; foto sem copyright exporta
sem letreiro, nunca com nome inventado. Preencher Copyright (metadados ou
preset de metadados) é o passo do usuário.

Desenho pra embutir de verdade num preset de revelação, se um dia valer:

1. Campo opcional novo no `Preset` (develop): `watermark: Option<Value>` com
   `#[serde(default, skip_serializing_if = "Option::is_none")]` — arquivo
   `.lcpreset` antigo lê igual; arquivo novo lido por versão antiga ignora o
   campo desconhecido (serde já ignora), só perde a marca.
2. O valor é o mesmo objeto JSON do `Watermark` de exportação (validado pelo
   `ExportOptions::validate_watermark` do engine na importação/aplicação; o
   crate develop não conhece o tipo, guarda o JSON).
3. Aplicar o preset guarda a marca como padrão de exportação da foto/sessão
   (não como ajuste de revelação: Amount não escala marca d'água, desfazer a
   revelação não deve apagar a marca, e a prévia de hover não desenha letreiro).
4. UI mostra a marca no diálogo de exportar, editável e desligável por foto —
   preset sugere, exportação decide.

Não implementado nesta rodada: exige decisão de onde a marca mora por foto
(catálogo/prefs) e tela de edição; o preset de exportação cobre o uso real
hoje sem quebrar compatibilidade.
