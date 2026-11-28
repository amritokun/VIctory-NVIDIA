# Pipeline Engine

O cache de PSO existente já inclui bytecode, root signature e estado relevante
na chave da pipeline library. Não houve alteração estrutural nesta etapa.

DXC/SM6.x não estava disponível. A substituição de PSO do Replay não foi feita:
root signatures, recursos, estados e barreiras precisariam ser validados para
cada captura antes de qualquer troca.
