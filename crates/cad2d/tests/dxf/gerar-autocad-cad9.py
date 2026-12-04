# Gera autocad-2020-cad9-entrada.dxf: um DXF R2000 do programa (bin\exemplos\cad1-exemplo.dxf, gravado pelos testes)
# com os estilos de cota Standard e VAZIO SEM nenhuma variável, para medir no AutoCAD 2020 o padrão de cada uma.
# Uso: python gerar-autocad-cad9.py  (grava autocad-2020-cad9-entrada.dxf ao lado)
# Depois: accoreconsole.exe /i testes\dxf\autocad-2020-cad9-entrada.dxf /s testes\dxf\gerar-autocad-cad9.scr /l en-US
import os
AQUI = os.path.dirname(os.path.abspath(__file__))
ORIGEM = os.path.join(AQUI, '..', '..', 'bin', 'exemplos', 'cad1-exemplo.dxf')
t = open(ORIGEM, encoding='latin1', newline='').read()
nl = '\r\n' if '\r\n' in t else '\n'
L = t.split(nl)
tab = [k for k, x in enumerate(L) if x == 'DIMSTYLE' and L[k - 1].strip() == '2'][0]
ini = [k for k in range(tab, len(L) - 1) if L[k].strip() == '0' and L[k + 1] == 'DIMSTYLE'][0]
fim = [k for k in range(ini, len(L) - 1) if L[k].strip() == '0' and L[k + 1] == 'ENDTAB'][0]
est = L[fim - 2:fim]               # 340 e o handle do estilo de texto
assert est[0] == '340', est
def registro(nome, handle):
    return ['  0', 'DIMSTYLE', '105', handle, '330', '8', '100', 'AcDbSymbolTableRecord',
            '100', 'AcDbDimStyleTableRecord', '  2', nome, ' 70', '0'] + est
novo = registro('Standard', '1E') + registro('VAZIO', 'F00')
L[ini:fim] = novo
assert L[tab + 7].strip() == '70'
L[tab + 8] = '2'                    # contagem da tabela: 2 estilos
open(os.path.join(AQUI, 'autocad-2020-cad9-entrada.dxf'), 'w', encoding='latin1', newline='').write(nl.join(L))

# ---- gerar-autocad-cad9.scr: o que o AutoCAD faz (padrões das variáveis, arredondamento de números grandes, DIMLFAC) ----
SAIDA2000 = os.path.normpath(os.path.join(AQUI, 'autocad-2020-cad9-r2000.dxf'))
SAIDA2018 = os.path.normpath(os.path.join(AQUI, 'autocad-2020-cad9-r2018.dxf'))
out = ['FILEDIA 0', 'CMDDIA 0', 'OSMODE 0', 'INSUNITS 4']
y = [0]
def cota(x2, ant=()):
    """Uma cota linear de 0 a x2, com o estilo atual (voltando a ele antes) e as variáveis em 'ant'."""
    out.extend(ant)
    y[0] -= 60
    out.append('DIMLINEAR 0,%d %s,%d 0,%d' % (y[0], x2, y[0], y[0] - 10))
def estilo(nome, *ant):
    out.append('-DIMSTYLE R ' + nome)
    out.extend(ant)
# A. Padrão de cada variável quando o estilo não grava nada (estilos VAZIO e Standard da entrada).
out.append('-DIMSTYLE R VAZIO'); out.append('-DIMSTYLE ST')   # lista as variáveis no log
cota('100')
out.append('-DIMSTYLE R Standard'); cota('100')
out.append('-DIMSTYLE R VAZIO'); cota('1000')
# B. DIMDEC 2: números grandes e folga do arredondamento (meio para cima, com folga de quanto?)
for v in ['123456789.125', '123456789.135', '123456789.145', '123456789.155', '123456789.165', '123456789.175',
          '123456789.185', '123456789.195', '123456789.134999', '123456789.1349999', '123456789.13499999',
          '12345.675', '99999.995', '1234567.885', '2.675', '1.005',
          '1.00499999', '1.004999999', '1.0049999999', '1.00499999999', '1.004999999999', '1.0049999999999',
          '1000000.00499999', '1000000.004999999', '1000000.0049999999']:
    estilo('VAZIO', 'DIMDEC 2'); cota(v)
# C. DIMDEC 0
for v in ['123456789.5', '123456788.5', '2.5', '2.4999999999', '2.49999999999999']:
    estilo('VAZIO', 'DIMDEC 0'); cota(v)
# D. DIMRND 0.1 (meio para o par), números grandes e pequenos
for v in ['123456789.15', '123456789.05', '123456789.25', '123456789.35', '123456789.45', '0.15', '0.25', '0.35', '1.45']:
    estilo('VAZIO', 'DIMRND 0.1'); cota(v)
# E. DIMLFAC no estilo, no ajuste da cota e os dois
estilo('VAZIO', 'DIMLFAC 2'); out.append('-DIMSTYLE S LFAC2')
estilo('LFAC2'); cota('10')                     # fator só no estilo: grupo 42 = 20?
estilo('LFAC2', 'DIMLFAC 3'); cota('10')        # ajuste da cota vence: 30?
estilo('VAZIO', 'DIMLFAC 0.5'); cota('10')      # fator menor que 1 só no ajuste
estilo('VAZIO', 'DIMLFAC -2'); out.append('-DIMSTYLE S LFACN')
estilo('LFACN'); cota('10')                     # fator negativo só no estilo
estilo('LFACN', 'DIMLFAC 4'); cota('10')        # ajuste vence o estilo negativo
estilo('LFAC2', 'DIMDEC 2'); cota('123456789.135')   # fator 2 e número grande
out.append('SAVEAS DXF V 2018 16 "%s"' % SAIDA2018)
out.append('SAVEAS DXF V 2000 16 "%s"' % SAIDA2000)
out.append('QUIT Y')
open(os.path.join(AQUI, 'gerar-autocad-cad9.scr'), 'w', encoding='ascii', newline='\r\n').write('\n'.join(out) + '\n')
