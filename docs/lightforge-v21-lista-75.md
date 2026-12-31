# Lightforge v21 — lista 30 + 30 + 15 (Anthony aprovou tudo em 2026-12-31 09:44)

A lista entregue a ele hoje não ficou salva em memória/workspace;
esta é a reconstrução a partir da auditoria do app nos prints dele
(folha Editar que não parava, biblioteca sem ação, topo feio, pastas
com caminho interno). Vetos mantidos: sem Modo Guiado, sem
avaliar/estrelas, sem botão Expandir. Status honesto item a item:
71/75 feitos nesta versão; 4 impossíveis nesta versão, com o motivo.

## 30 melhoráveis (melhorar o que já existe)

| # | Item | Status |
|---|---|---|
| M1 | Arrastar a folha segue o dedo 1:1 no mesmo frame | feito (mantido da v19, testado) |
| M2 | Sem snap/trava automática ao soltar | feito |
| M3 | Sem animação depois de soltar | feito |
| M4 | Toque curto na alça não alterna mais | feito |
| M5 | Altura intermediária fica onde soltou | feito |
| M6 | Só limites mínimo/máximo seguram a folha | feito |
| M7 | Cancelamento do sistema mantém a altura | feito |
| M8 | Lote único (press+moves+release num frame) para onde soltou | feito |
| M9 | Arremesso rápido para onde soltou, velocidade não manda | feito |
| M10 | Arrasto lento/diagonal para onde soltou | feito |
| M11 | Topo da biblioteca em pílulas da mesma altura | feito |
| M12 | Menu sem caixa quadrada, com linhas + nome | feito |
| M13 | Filtros pílula sem borda | feito |
| M14 | Busca na mesma altura das pílulas | feito |
| M15 | Título da biblioteca maior (22dp) e humano | feito |
| M16 | Contagem com dica do toque longo | feito |
| M17 | Grade sem legenda sobre a miniatura | feito |
| M18 | Grade sem selo de formato (JPEG) sobre a miniatura | feito |
| M19 | Topo do editor com nome humano ("Foto", não hash) | feito |
| M20 | Título da fonte humano ("Minhas fotos", não "0c") | feito |
| M21 | Sem breadcrumb do caminho interno na grade | feito |
| M22 | Painel sem árvore Este computador/data/user/0/… | feito |
| M23 | Painel sem seção Local (caminho interno) no celular | feito |
| M24 | Painel sem detalhe interno "catalogo" | feito |
| M25 | Ações da biblioteca visíveis e nomeadas | feito |
| M26 | Excluir nomeado, ícone + palavra, em vermelho | feito |
| M27 | Compartilhar ícone + palavra | feito |
| M28 | Selecionar ícone + palavra | feito |
| M29 | Conteúdo da folha volta no frame de soltar (sem espera do snap) | feito |
| M30 | Ocioso sem repaint imediato | feito (teste v19) |

## 30 adicionáveis (coisa nova útil)

| # | Item | Status |
|---|---|---|
| A1 | Botão Selecionar na biblioteca | feito |
| A2 | Botão Compartilhar na grade | feito |
| A3 | Botão Excluir na grade | feito |
| A4 | Botão Cancelar no modo selecionar | feito |
| A5 | Botão Todas no modo selecionar | feito |
| A6 | Modo selecionar várias tocando nas fotos | feito |
| A7 | Toque longo numa foto entra no modo selecionar | feito |
| A8 | Marca ✓ nas fotos selecionadas | feito |
| A9 | Círculo vazio nas não selecionadas (modo selecionar) | feito |
| A10 | Contagem nos botões Compartilhar (n) / Excluir (n) | feito |
| A11 | Confirmação de excluir sempre no celular | feito |
| A12 | Compartilhar abre já na aba Compartilhar | feito |
| A13 | Botão Restaurar quando a seleção é de Excluídos | feito |
| A14 | Tocar de novo na foto já selecionada abre ela | feito |
| A15 | Menu com "Selecionar fotos" | feito |
| A16 | Menu com "Excluir foto" (com confirmação) | feito |
| A17 | Nome humano "Foto" pra arquivo hash | feito |
| A18 | Título humano "Minhas fotos" pra pasta interna | feito |
| A19 | Hambúrguer desenhado no botão Menu | feito |
| A20 | Dica "toque longo seleciona várias" na contagem | feito |
| A21 | Alça da folha mais larga (88dp) | feito |
| A22 | Título da biblioteca em 22dp | feito |
| A23 | Ações em pílulas de 48dp (alvo de dedo) | feito |
| A24 | Excluir várias de uma vez (confirmação conta) | feito |
| A25 | Compartilhar/exportar a seleção inteira | feito |
| A26 | Sair do modo selecionar ao excluir/restaurar | feito |
| A27 | Lixeira que apaga sozinha depois de 30 dias | NÃO — engine não tem expiração de Excluídos; apagar arquivo sozinho sem essa base é risco de perder foto. Fica pra versão com regra + aviso. |
| A28 | Compartilhar várias fotos num share só do Android | NÃO — a ponte Android compartilha 1 arquivo por vez; várias saem pelo exportar (galeria), share múltiplo nativo exige ponte nova. |
| A29 | Arrastar foto da grade direto pra um álbum no celular | NÃO — gesto conflita com rolar a grade e com o modo selecionar; precisa desenho de gesto próprio, não coube com prova nesta versão. Álbum continua pelo menu Novo álbum + seleção. |
| A30 | Busca por rosto/objeto com IA na biblioteca | NÃO — sem modelo leve licenciado/medição no aparelho fraco; busca por texto/palavra-chave continua. |

## 15 inúteis (tirar ou tornar útil no celular)

| # | Item | Status |
|---|---|---|
| I1 | Botão Expandir/Recolher | fora (confirmado nos testes, nenhuma tela) |
| I2 | Snap/trava automática da folha | fora |
| I3 | Toque na alça alternando expandida/metade | fora |
| I4 | Legenda com nome hash sobre a miniatura | fora |
| I5 | Selo JPEG sobre a miniatura | fora |
| I6 | Árvore Este computador/data/user/0/br.ferreira…/originais/0c | fora |
| I7 | Seção Local no celular | fora |
| I8 | Seção Palavras-chave no celular | fora |
| I9 | Detalhe "catalogo" sob Minhas fotos | fora |
| I10 | Breadcrumb do caminho interno na grade | fora |
| I11 | Menu de contexto escondido atrás do toque longo | substituído pelas ações nomeadas + toque longo seleciona |
| I12 | Caixa quadrada do botão Menu | virou pílula |
| I13 | Borda da caixa Filtros | virou pílula sem borda |
| I14 | Nome hash no topo do editor | virou "Foto" |
| I15 | Avaliar/estrelas e Escolhidas no celular | fora (veto dele, confirmado) |

Total: 71/75 feitos; 4 não feitos (A27–A30) com motivo acima.
Progresso geral segue 8/10 até o Anthony aprovar no Galaxy A32.
