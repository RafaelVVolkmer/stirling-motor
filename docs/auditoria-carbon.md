# Auditoria da interface do simulador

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
