# Formato de captura proposto

Contêiner local com manifesto, stream binário de registros e índice de blobs. Usar magic própria, versão major/minor, little-endian, esquema de operações explícito e bits de capacidades obrigatórias. Versão major muda se a semântica ficar incompatível. Mudanças minor permitem pular somente chunks declarados opcionais e sem efeito na execução. Separar identidade da build gravadora de compatibilidade de schema e perfil de console. A build candidata negocia o subconjunto suportado antes de executar.

| Seção | Campos mínimos |
|---|---|
| Manifesto | versão, capacidades, plataforma/console, identidade de build, resolução, configuração efetiva, janela, relógio monotônico e unidade, totais, integridade, estado de conclusão |
| Objetos e checkpoint | IDs tipados, gerações, receitas de device/queue/heap/recurso, root signatures, PSOs e command signatures, shader original referenciado por blob, estados iniciais e autoridade por faixa/sub-recurso, slots, listas fechadas, fences |
| Stream | tipo e versão do registro, comprimento, sequência, produtor, frame, tempo relativo quando relevante, predecessores explícitos, payload |
| Blobs | codec, tamanhos comprimido e expandido, digest BLAKE3, conteúdo chunked. Dedup de conteúdo não representa identidade nem alias |
| Índice | offset validado de checkpoints e frames, dependências de blobs, tamanho e digest por segmento, seção final de completude |

Usar referências como `(tipo, id, geração)`, `(alocação, geração, offset, len)` e `(heap, geração, slot)`. Um intervalo lógico original pode explicar o mapeamento, sem ser convertido diretamente em ponteiro. Resolver referências numa tabela por sessão, depois da validação de tipo, lifetime e limites. Eventos transitórios Win32 são representados pelo efeito semântico na sincronização. Root constants, registros guest e argumentos indirect usam marcações de relocação nas posições provadas, com unidade, largura e transformação tipadas. Blobs opacos só entram quando se conhece seu contrato de endereçamento. Nunca serializar structs Rust/COM por layout ou persistir handles, ponteiros CPU ou GPUVA para reaplicação direta.

O decoder valida comprimento e overflow antes de alocar, limites de contagem e bytes descomprimidos, checksums, fechamento de dependências, gerações, intervalos e ordem por fila. Referência impossível, opcode obrigatório desconhecido, evento perdido ou captura truncada interrompem antes de enviar trabalho. Publicar arquivos temporários e manifesto final somente após fechamento e verificação. Aplicar `ensure_outside_repo` nas raízes e caminhos finais, inclusive export e validação visual, evitando redirecionamento por links. Nenhum blob, caminho privado, dump, shader traduzido ou imagem do título vira fixture ou conteúdo no GitHub. [Política](../asset-policy.md)
