#!/usr/bin/env python3
"""Conferência independente: manifesto x ZIP (licença, sha256, bytes, membros, imagens legíveis)."""
import hashlib, io, json, sys, zipfile, collections
man = json.load(open(sys.argv[1], encoding="utf-8")); z = zipfile.ZipFile(sys.argv[2])
membros = {i.filename: i for i in z.infolist()}
def licenca_aceita(versao, licenca):
    """CC0 vale em qualquer pacote; CC-BY 4.0 só no pacote extra (acervo-extra-), que traz o crédito."""
    if licenca == "CC0-1.0": return True
    return licenca == "CC-BY-4.0" and str(versao).startswith("acervo-extra-")
esperados = {}; erros = []; lic = collections.Counter(); fontes = collections.Counter(); cats = collections.Counter()
for it in man["itens"]:
    lic[it["licenca"]] += 1; fontes[it["fonte"]] += 1; cats[it["categoria"]] += 1
    if not licenca_aceita(man.get("versao"), it["licenca"]): erros.append(f"{it['id']}: licença {it['licenca']}")
    for a in it["arquivos"]: esperados[a["caminho"]] = a
for c, a in esperados.items():
    if c not in membros: erros.append(f"falta no ZIP: {c}"); continue
    d = z.read(c)
    if len(d) != a["bytes"]: erros.append(f"{c}: bytes")
    if hashlib.sha256(d).hexdigest() != a["sha256"]: erros.append(f"{c}: sha256")
    if c.endswith(".jpg"):
        from PIL import Image  # só as miniaturas precisam da Pillow; o resto é da biblioteca padrão
        try: Image.open(io.BytesIO(d)).verify()
        except Exception as e: erros.append(f"{c}: imagem ilegível {e}")
    if c.endswith(".glb") and (d[:4] != b"glTF" or len(d) > 3*1024*1024): erros.append(f"{c}: glb")
for c in membros:
    if c not in esperados: erros.append(f"sobra no ZIP: {c}")
print("itens", len(man["itens"]), "arquivos", len(esperados), "licenças", dict(lic)); print("fontes", dict(fontes)); print("categorias", dict(cats))
print("total bytes", sum(a["bytes"] for a in esperados.values()))
print("ERROS", len(erros)); [print(" ", e) for e in erros[:30]]
