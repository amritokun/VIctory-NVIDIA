# Engine Core

ExecuteIndirect, clamps, command signatures, scratch buffers, budgets e
barreiras foram auditados. Os testes e benchmarks da Fase B já demonstram que
o caminho de batching possui fallbacks e não pode descartar comandos quando não
há consumidor compatível.

Nenhum merge adicional foi promovido sem uma captura com consumidores
agrupáveis e validação funcional de cena.
