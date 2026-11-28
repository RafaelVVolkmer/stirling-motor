# Auditoria da interface do simulador

## Revisão das equações e da seleção dos gases

O detector do Impeccable encontrou dois avisos no HTML e no CSS distribuídos. Um aponta o uso de uma única família tipográfica e o outro, a proximidade entre os tamanhos de texto. Mantivemos a IBM Plex Sans do Carbon. Nos cartões de pressão rasterizados em 320 e 660 px, o peso distingue os valores dos rótulos e o azul identifica as variáveis na coluna do glossário.

| Interação | Verificação |
|---|---|
| Selecionar o gás e mover o motor | Em quatro ângulos, um teste deslocou a palha mantendo o eixo parado e comparou as bordas das duas regiões com os vértices das superfícies pintadas. As bordas internas acompanharam a palha e as extremidades opostas mantiveram sua posição. No WASM, o caminho da seleção coincidiu com a área clicável nas cinco etapas verificadas. |
| Abrir as equações | O teste de interação percorreu as 63 fórmulas dos componentes e as nove relações angulares em português, inglês e espanhol. Em 320, 660 e 930 px, a expansão apresentou a explicação e o glossário. O resultado do primeiro indicador coincidiu com a amostra atual da curva e os outros dois indicadores conservaram pressão e volume. |
| Ler a equação de pressão | A descrição quebra na coluna da esquerda. A equação ocupa a coluna da direita, com numerador e denominador em linhas separadas no celular. A medição dos textos com a fonte distribuída respeitou os limites das colunas nas larguras verificadas de 320, 570 e 930 px. |
| Ler a orientação das rodas | A legenda inteira ocupa uma linha. Em telas estreitas a própria legenda permite rolagem horizontal e recebe foco por teclado. |

O WASM compilado foi exercitado em DOM simulado. O ambiente bloqueou a abertura do servidor local do `browser-smoke` com `EPERM`. A rolagem tátil e a renderização no Chromium continuam pendentes de verificação em navegador.

## Revisão do inspetor a partir de 1.png, 2.png e 3.png

A imagem 2 orientou a leitura da fórmula recolhida. Na imagem 3, a mesma seta abre uma explicação acima dos indicadores. A imagem 1 mostra o painel após a rolagem, com a consulta de uma amostra no gráfico e a referência das fases do ciclo. A implementação usa as amostras do ensaio selecionado. Por isso, os números e o traçado variam com o estado do simulador.

| Critério do Impeccable | Avaliação técnica | Verificação |
|---|---:|---|
| Acessibilidade | 3/4 | Enter e Espaço acionam a fórmula. O foco permanece na seta durante a expansão e retorna à equação ao voltar à lista. O gráfico permite consultar amostras com as setas, Home e End. A verificação com leitor de tela continua pendente. |
| Desempenho | 3/4 | Mover o ponteiro atualiza a linha-guia, o ponto e o rótulo da amostra. O motor e as curvas conservam seu estado. Falta uma medição de latência em aparelho físico. |
| Responsividade | 3/4 | O WASM foi exercitado com o leitor em 320, 390, 660 e 930 px. Abaixo de 560 px, os gráficos passam para uma coluna. Os SVGs produzidos pelo aplicativo foram rasterizados para inspeção visual. |
| Tema | 3/4 | A bancada usa IBM Plex Sans e as superfícies Gray 100 do projeto. O texto principal e o secundário têm contraste de 13,76∶1 e 8,86∶1 sobre o inspetor. A equação em azul tem contraste de 7,68∶1 sobre o cartão. |
| Padrões visuais | 4/4 | A hierarquia segue a ordem das referências. A fórmula antecede as três leituras, os gráficos compartilham o alinhamento e cada fase combina número, nome e cor. |

**Avaliação manual de 16/20.** O detector estático do Impeccable produziu dois alertas no HTML distribuído, sobre família tipográfica única e escala de tamanhos próxima. Mantivemos IBM Plex Sans conforme a referência Carbon. Nos painéis rasterizados, os indicadores numéricos têm maior corpo e peso que rótulos e unidades.

A verificação incluiu fórmulas em português, inglês e espanhol, retorno à lista, seleção das fases e consulta por teclado e ponteiro. Os testes comparam as grandezas do painel com o CSV. A execução do Chromium ficou bloqueada pela restrição de loopback do ambiente. As verificações de interação desta revisão usaram o WASM de distribuição em DOM simulado.

## Revisão anterior da bancada

A referência visual foi a imagem fornecida de 1344 × 748 px. No desktop, a cena ocupa 51% da largura e o inspetor ocupa o restante. O cabeçalho e a reprodução ficam com o motor. As abas, o leitor e as três temperaturas ficam com o inspetor. Em celulares em retrato, a grade passa para uma coluna. Em cada tamanho de tela, trocar o conteúdo conserva os limites dessas áreas.

## Achados e correções

| Prioridade | O que o usuário encontrava | Correção e evidência |
|---|---|---|
| P0 | Uma página anterior em cache podia terminar em “Não foi possível carregar a simulação”. | Reproduzido com o WASM de `d3cc5da` e um HTML anterior. A montagem parava em `Elemento ausente: draw-layer`. O build passou a identificar CSS, JavaScript e WASM pelo conteúdo. O aplicativo reconstrói o painel quando encontra uma estrutura antiga. O mesmo HTML passou a abrir o motor corrigido. |
| P1 | Ao abrir uma equação, o leitor podia mudar a escala, centralizar o gráfico de novo e animar uma cópia do conteúdo anterior. | O leitor mantém largura e origem. Conteúdo alto tem rolagem própria. Título, abas, ferramentas e temperaturas têm espaço reservado. Os números das temperaturas têm largura tabular. |
| P2 | Upload e download mostravam a bandeja sem a seta. | Os dois botões voltaram a usar a geometria completa dos SVGs Carbon. O lápis permanece à direita e a caixa “Exibir corte” fica acima das ferramentas. |
| P2 | O cabeçalho do inspetor e o começo do leitor recebiam alertas de espaçamento. | O título ganhou recuo e a divisória redundante saiu do leitor. Ambos os alertas desapareceram na segunda análise. |

## Resultado do Impeccable

O detector estático do Impeccable `cli-v3.0.0` analisou o HTML e a folha de estilo efetivamente distribuídos. Uma compilação limpa de `d3cc5da` produziu quatro alertas. O build corrigido produziu dois, ambos tipográficos. Mantivemos IBM Plex Sans e a escala compacta de produto. Pesos, alinhamento e níveis de cinza distinguem títulos, comandos e leituras. Essa escolha acompanha a referência do simulador e a orientação da IBM para interfaces de trabalho. [Tipografia Carbon](https://www.carbondesignsystem.com/building-blocks/foundations/typography/overview) · [Critérios de auditoria do Impeccable](https://github.com/pbakaus/impeccable/blob/cli-v3.0.0/.agents/skills/impeccable/reference/audit.md)

| Dimensão | Avaliação técnica | Evidência e limites |
|---|---:|---|
| Acessibilidade | 3/4 | Texto principal sobre o inspetor tem contraste de 13,76∶1. Texto secundário tem 8,86∶1. Branco no botão azul tem 5,00∶1. As abas expõem a seleção e a caixa de corte tem rótulo nativo. Falta inspeção desta versão com leitor de tela. |
| Desempenho | 3/4 | A página apresenta a cena e as leituras antes de iniciar o WASM. A seleção de equações deixou de duplicar o SVG. Os tempos de interação em dispositivos físicos seguem sem medição nesta auditoria. |
| Responsividade | 2/4 | A grade reserva áreas por tamanho da tela e o leitor rola internamente. Em 320 px alguns alvos da barra medem 36 × 44 px. A verificação em pixels depende da execução do Chromium. |
| Tema | 3/4 | O HTML e o CSS locais aplicam as cores por função do Gray 100 à bancada. Os controles usam Plex e os ícones da IBM. A cena e as séries científicas têm sua própria codificação de cor. |
| Padrões visuais | 3/4 | A bancada acompanha a distribuição da referência. A comparação visual do resultado rasterizado em navegador permanece pendente. |

**Avaliação técnica de 14/20.** Os contrastes foram calculados pela luminância relativa das cores especificadas. A definição das cores de interface segue os papéis de fundo, superfície, texto e interação do Carbon. [Temas Carbon](https://www.carbondesignsystem.com/building-blocks/foundations/themes/overview)

## Verificação da estabilidade

Depois do build, `lua scripts/stirling.lua browser-smoke` abre o simulador no Chromium com o mesmo prefixo de URL do GitHub Pages. O teste mede posição e tamanho antes de iniciar o WASM e compara cada área após abertura, avanço de etapa, troca de corte, aba, componente, equação e idioma, reprodução, pausa e abertura dos menus ou do desenho. O limite de deslocamento ou redimensionamento é 0,5 pixel CSS por coordenada ou dimensão, em 1344 × 748, 390 × 667 e 320 × 667 px.

O workflow de publicação exige a aprovação do teste e guarda capturas e medições no artefato `browser-smoke`. O ambiente local desta revisão bloqueou a abertura do servidor de teste em loopback. A inicialização do WASM, a recuperação do HTML antigo e as interações de desenho e arquivo foram exercitadas separadamente em DOM simulado.
